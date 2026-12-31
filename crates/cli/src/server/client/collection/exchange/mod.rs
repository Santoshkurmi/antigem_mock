//! Inert import transactions. A stage never changes the active server, the
//! collection being edited, or a project on disk. Accept returns a new draft.
use super::*;
mod curl;
mod openapi;
mod postman;
use serde_json::Map;

const INVALID_FORMAT: Diagnostic = Diagnostic("exchange_invalid");
const UNSUPPORTED: Diagnostic = Diagnostic("exchange_unsupported");
const SECRET: Diagnostic = Diagnostic("exchange_credential");
const FILE: Diagnostic = Diagnostic("exchange_file_denied");
const SHELL: Diagnostic = Diagnostic("exchange_shell_denied");
const FORMAT: &str = "antigem.exchange/v1";
const POSTMAN: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const PIN: &str = "90a81dbfd6aae2b1605f5d987d08a2bdab51a68c2a027ecffc52b11656ef7d8b";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    format: String,
    text: String,
    id: String,
    service: String,
    environment: Option<String>,
    environment_id: Option<String>,
    binding: Option<String>,
    stdin_base64: Option<String>,
    #[serde(default)]
    values: Variables,
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "client_exchange_formats")]
    Formats {},
    #[serde(rename = "client_exchange_begin")]
    Begin {
        input: Box<Input>,
        current: Option<Value>,
    },
    #[serde(rename = "client_exchange_step")]
    Step { id: u64, count: usize },
    #[serde(rename = "client_exchange_status")]
    Status { id: u64 },
    #[serde(rename = "client_exchange_cancel")]
    Cancel { id: u64 },
    #[serde(rename = "client_exchange_accept")]
    Accept {
        id: u64,
        reviewed: String,
        current: Option<Value>,
    },
    #[serde(rename = "client_exchange_source")]
    Original { id: u64 },
    #[serde(rename = "client_exchange_rollback")]
    Rollback { id: u64, current: Option<Value> },
    #[serde(rename = "client_exchange_export")]
    Export {
        format: String,
        collection: Value,
        environment: String,
        request_id: Option<String>,
    },
}
#[derive(Default)]
pub(super) struct Imports {
    next: u64,
    items: BTreeMap<u64, Stage>,
}
impl Imports {
    pub fn clear(&mut self) {
        self.items.clear()
    }
}
struct Stage {
    input: Box<Input>,
    current: Value,
    source_hash: String,
    state: &'static str,
    rows: Vec<Row>,
    offset: usize,
    draft: Value,
    issues: Report,
    diff: Vec<Value>,
    review: Option<String>,
}
struct Row {
    path: String,
    raw: Value,
    partial: Value,
}
#[derive(Default)]
struct Report {
    items: Vec<Value>,
    overflow: bool,
}
impl Report {
    fn note(&mut self, path: &str, kind: &str, message: &str) {
        if self.items.len() < 128 {
            self.items
                .push(json!({"field":path,"category":kind,"reason":message}))
        } else {
            self.overflow = true
        }
    }
    fn kept(&mut self, path: &str, message: &str) {
        self.note(path, "preserved_only", message)
    }
    fn mapped(&mut self, path: &str, message: &str) {
        self.note(path, "supported", message)
    }
    fn loss(&mut self, path: &str, message: &str) {
        self.note(path, "lossy", message)
    }
    fn json(&self) -> Value {
        json!({"schema":FORMAT,"fields":self.items,"additional_fields":self.overflow,"scripts_enabled":false,
            "postman_version":"2.1.0","schema_sha256":PIN})
    }
}
fn checked(raw: &str) -> Result<Value> {
    mock_core::decode(raw.as_bytes(), Format::Json).map_err(|_| INVALID_FORMAT)
}
fn keys(v: &Value, allowed: &[&str]) -> Result<()> {
    let map = v.as_object().ok_or(INVALID_FORMAT)?;
    if map.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(UNSUPPORTED);
    }
    Ok(())
}
fn list<'a>(v: &'a Value, key: &str) -> Result<&'a [Value]> {
    v.get(key).map_or(Ok(&[]), |raw| {
        raw.as_array().map(Vec::as_slice).ok_or(INVALID_FORMAT)
    })
}
fn text(v: &Value) -> Result<&str> {
    v.as_str().ok_or(INVALID_FORMAT)
}
fn clean(s: &str) -> Result<()> {
    let lower = s.to_ascii_lowercase();
    if credentials_in(s)
        || lower.contains("-----begin ")
        || lower.contains("file://")
        || ["sk-", "ghp_", "akia", "aiza"].iter().any(|prefix| {
            lower
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .any(|w| w.starts_with(prefix) && w.len() > 15)
        })
    {
        return Err(SECRET);
    }
    Ok(())
}
fn relative<'a>(url: &'a str, service: &str, origin: &str) -> Result<&'a str> {
    let prefix = format!("{origin}/services/v1/{service}");
    let path = if let Some(path) = url.strip_prefix(&prefix) {
        path
    } else if let Some(path) = url.strip_prefix("{{baseUrl}}") {
        path
    } else if let Some(path) = url.strip_prefix("https://shop.invalid") {
        path
    } else if url.starts_with('/') {
        url
    } else {
        return Err(UNSUPPORTED);
    };
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains(['#', '\\', '\n', '\r', ' '])
        || path.len() > 4096
    {
        return Err(INVALID_FORMAT);
    }
    if let Some((_, q)) = path.split_once('?')
        && form_urlencoded::parse(q.as_bytes())
            .any(|(k, v)| request::private_name(&k) || credentials_in(&v))
    {
        return Err(SECRET);
    }
    Ok(path)
}
fn diff(path: &str, old: Option<&Value>, new: Option<&Value>, out: &mut Vec<Value>) {
    if old == new || out.len() >= 257 {
        return;
    }
    let before = old.unwrap_or(&Value::Null);
    let after = new.unwrap_or(&Value::Null);
    if (before.is_object() || after.is_object())
        && (before.is_object() || old.is_none())
        && (after.is_object() || new.is_none())
    {
        let names = before
            .as_object()
            .into_iter()
            .chain(after.as_object())
            .flat_map(|m| m.keys())
            .collect::<BTreeSet<_>>();
        if !names.is_empty() {
            for key in names {
                diff(
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    before.get(key),
                    after.get(key),
                    out,
                )
            }
            return;
        }
    }
    if (before.is_array() || after.is_array())
        && (before.is_array() || old.is_none())
        && (after.is_array() || new.is_none())
    {
        let n = before
            .as_array()
            .map_or(0, Vec::len)
            .max(after.as_array().map_or(0, Vec::len));
        if n > 0 {
            for i in 0..n {
                diff(&format!("{path}/{i}"), before.get(i), after.get(i), out)
            }
            return;
        }
    }
    let op = if old.is_none() {
        "add"
    } else if new.is_none() {
        "remove"
    } else {
        "replace"
    };
    let visible = |v: &Value| {
        if v.is_object() || v.is_array() || v.to_string().len() > 112 {
            json!("[see source]")
        } else {
            v.clone()
        }
    };
    out.push(
        json!({"path":path,"op":op,"before":old.map(digest),"after":new.map(digest),
        "from":old.map(visible),"to":new.map(visible)}),
    );
}
impl Stage {
    fn new(input: Box<Input>, current: Option<Value>, origin: &str) -> Result<Self> {
        if !identifier(&input.id)
            || !identifier(&input.service)
            || input.binding.as_deref().is_some_and(|s| !identifier(s))
            || input.text.is_empty()
            || input.text.len() > 131072
            || input.environment.as_ref().is_some_and(|v| v.len() > 65536)
            || input.stdin_base64.as_ref().is_some_and(|v| v.len() > 65536)
            || input.values.len() > 32
        {
            return Err(INVALID_FORMAT);
        }
        if input.format != "curl" && input.stdin_base64.is_some()
            || input.format != "postman" && input.environment.is_some()
            || input.format != "openapi" && !input.values.is_empty()
        {
            return Err(UNSUPPORTED);
        }
        let env = input.environment_id.as_deref().unwrap_or("local");
        if !identifier(env) {
            return Err(INVALID_FORMAT);
        }
        if input.values.iter().any(|(k, v)| {
            !identifier(k) || request::private_name(k) || mock_core::pack::sensitive(v)
        }) {
            return Err(SECRET);
        }
        clean(&input.text)?;
        if let Some(s) = &input.environment {
            clean(s)?
        }
        if let Some(v) = &current {
            portable(v)?
        }
        let mut draft = json!({"schema":plan::VERSION,"id":input.id,"service":input.service,"environments":{env:{}},"steps":[]});
        let mut issues = Report::default();
        let rows = match input.format.as_str() {
            "postman" => postman::begin(&input, &mut draft, &mut issues, env)?,
            "curl" => vec![Row {
                path: "/command".into(),
                raw: Value::Null,
                partial: curl::parse(&input, origin, &mut issues)?,
            }],
            "openapi" => openapi::requests(&input, &mut issues)?,
            "environment" => {
                draft = current.clone().ok_or(INVALID_FORMAT)?;
                if draft["service"] != input.service || draft["id"] != input.id {
                    return Err(STALE);
                }
                draft["environments"][env] = postman::environment(&input.text, &mut issues)?;
                vec![Row {
                    path: "/values".into(),
                    raw: Value::Null,
                    partial: Value::Null,
                }]
            }
            _ => return Err(UNSUPPORTED),
        };
        if rows.is_empty() || rows.len() > 48 {
            return Err(LIMIT);
        }
        let source_hash = digest(&json!(input));
        Ok(Self {
            input,
            current: current.unwrap_or(Value::Null),
            source_hash,
            state: "staged",
            rows,
            offset: 0,
            draft,
            issues,
            diff: vec![],
            review: None,
        })
    }
    fn part(&mut self, origin: &str) -> Result<()> {
        let row = &self.rows[self.offset];
        if self.input.format != "environment" {
            let step = if self.input.format == "postman" {
                postman::step(row, &self.input, origin, &mut self.issues)?
            } else {
                row.partial.clone()
            };
            let id = text(&step["id"])?;
            if self.offset == 0 {
                self.draft["start"] = json!(id)
            } else {
                self.draft["steps"][self.offset - 1]["next"] = json!(id)
            }
            self.draft["steps"]
                .as_array_mut()
                .ok_or(INVALID_FORMAT)?
                .push(step);
        }
        self.offset += 1;
        if self.offset == self.rows.len() {
            let c = compile(&self.draft)?;
            for env in c.environments.keys() {
                c.resolved(env, &Variables::new())?;
            }
            diff(
                "",
                (!self.current.is_null()).then_some(&self.current),
                Some(&self.draft),
                &mut self.diff,
            );
            if self.diff.len() > 256 {
                self.issues.loss("/diff", "first_256_changes_only");
                self.diff.truncate(256)
            }
            if self.issues.overflow {
                return Err(LIMIT);
            }
            self.review = Some(digest(&json!([
                FORMAT,
                self.source_hash,
                self.current,
                self.draft,
                self.issues.json()
            ])));
            self.state = "review"
        }
        Ok(())
    }
    fn summary(&self, id: u64) -> Value {
        let mut out = json!({"id":id,"state":self.state,"converted":self.offset,"total":self.rows.len(),
            "source_digest":self.source_hash,"prior_digest":digest(&self.current),"report":self.issues.json(),
            "changes":self.diff,"review":self.review,"activated":false});
        if self.state == "accepted" {
            out["draft"] = self.draft.clone()
        }
        out
    }
}
pub(super) fn command(s: &State, desk: &mut Imports, op: Value) -> Result<Value> {
    let origin = s.endpoint.get().ok_or(DENIED)?;
    let command: Action = serde_json::from_value(op).map_err(|_| INVALID_FORMAT)?;
    match command {
        Action::Formats {} => Ok(
            json!({"schema":FORMAT,"postman":"2.1.0","sha256":PIN,"schema_url":POSTMAN,
            "imports":["postman","environment","curl","openapi"],"exports":["postman","environment","curl"],
            "scripts":"inert_source_only","destinations":"simulator_only","steps":48}),
        ),
        Action::Begin { input, current } => {
            let stage = Stage::new(input, current, origin)?;
            if desk.items.len() >= 8 {
                let key = desk
                    .items
                    .iter()
                    .find(|(_, v)| !matches!(v.state, "staged" | "review"))
                    .map(|(k, _)| *k)
                    .ok_or(LIMIT)?;
                desk.items.remove(&key);
            }
            desk.next += 1;
            let id = desk.next;
            let view = stage.summary(id);
            desk.items.insert(id, stage);
            Ok(view)
        }
        Action::Status { id } => Ok(desk.items.get(&id).ok_or(MISSING)?.summary(id)),
        Action::Step { id, count } => {
            let stage = desk.items.get_mut(&id).ok_or(MISSING)?;
            if stage.state != "staged" || !(1..=16).contains(&count) {
                return Err(STALE);
            }
            for _ in 0..count {
                if let Err(e) = stage.part(origin) {
                    stage.issues.note(
                        &stage.rows[stage.offset.min(stage.rows.len() - 1)].path,
                        "rejected",
                        e.0,
                    );
                    stage.state = "rejected";
                    stage.draft = Value::Null;
                    stage.diff.clear();
                    break;
                }
                if stage.state != "staged" {
                    break;
                }
            }
            Ok(stage.summary(id))
        }
        Action::Cancel { id } => {
            let stage = desk.items.get_mut(&id).ok_or(MISSING)?;
            if !matches!(stage.state, "staged" | "review") {
                return Err(STALE);
            }
            stage.state = "cancelled";
            stage.review = None;
            stage.diff.clear();
            stage.draft = Value::Null;
            Ok(stage.summary(id))
        }
        Action::Original { id } => {
            let stage = desk.items.get(&id).ok_or(MISSING)?;
            if !matches!(stage.state, "review" | "accepted" | "rolled_back") {
                return Err(DENIED);
            }
            Ok(json!({"source":stage.input,"sha256":stage.source_hash,"executable":false}))
        }
        Action::Accept {
            id,
            reviewed,
            current,
        } => {
            let stage = desk.items.get_mut(&id).ok_or(MISSING)?;
            if stage.state != "review"
                || stage.review.as_deref() != Some(&reviewed)
                || stage.current != current.unwrap_or_default()
            {
                return Err(STALE);
            }
            stage.state = "accepted";
            Ok(stage.summary(id))
        }
        Action::Rollback { id, current } => {
            let stage = desk.items.get_mut(&id).ok_or(MISSING)?;
            if stage.state != "accepted" || Some(&stage.draft) != current.as_ref() {
                return Err(STALE);
            }
            stage.state = "rolled_back";
            stage.review = None;
            Ok(json!({"id":id,"state":stage.state,"draft":stage.current,"activated":false}))
        }
        Action::Export {
            format,
            collection,
            environment,
            request_id,
        } => {
            let plan = compile(&collection)?;
            let mut issues = Report::default();
            let output = match format.as_str() {
                "postman" | "environment" if request_id.is_none() => {
                    postman::export(&collection, &plan, &environment, &format, &mut issues)?
                }
                "curl" => curl::export(
                    s,
                    &plan,
                    &environment,
                    request_id.as_deref().ok_or(INVALID_FORMAT)?,
                    &mut issues,
                )?,
                _ => return Err(UNSUPPORTED),
            };
            if output.to_string().len() > 262144 || issues.overflow {
                return Err(LIMIT);
            }
            Ok(
                json!({"format":format,"output":output,"report":issues.json(),"source_digest":digest(&collection)}),
            )
        }
    }
}
