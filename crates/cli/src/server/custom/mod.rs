//! Routes live only under /custom/v1. A document can reference an approved
//! extension but it has no field for executable code or ambient authority.
mod extension;
mod import;
mod render;
pub mod services;
use super::{
    State,
    auth::{Grant, Scope},
    routes::{Reply, error, full, json_reply},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::{Response, body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, parse, session::name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
const BAD: Diagnostic = Diagnostic("invalid_route");
const COLLISION: Diagnostic = Diagnostic("route_collision");
const SCOPE: Diagnostic = Diagnostic("route_scope");
const LIMIT: Diagnostic = Diagnostic("route_limit");
const REVIEW: Diagnostic = Diagnostic("route_review_required");
const STALE: Diagnostic = Diagnostic("route_revision");
const MISSING: Diagnostic = Diagnostic("unmapped_field");
const MODULE: Diagnostic = Diagnostic("extension_unavailable");
const QUARANTINE: Diagnostic = Diagnostic("extension_quarantined");

fn safe(s: &str) -> bool {
    name(s) && !mock_core::pack::sensitive(s)
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn fingerprint(expected: u64, doc: &Document) -> String {
    hash(json!([expected, doc]).to_string().as_bytes())
}
fn fail(e: Diagnostic) -> Reply {
    error(
        match e {
            SCOPE => 403,
            COLLISION | STALE | REVIEW => 409,
            MODULE | QUARANTINE => 503,
            LIMIT => 413,
            Diagnostic("unknown_route") => 404,
            _ => 400,
        },
        e.0,
    )
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: String,
    routes: Vec<Route>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    id: String,
    method: String,
    path: String,
    auth: String,
    #[serde(default)]
    query: Vec<String>,
    #[serde(default)]
    extract: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rule: Option<Rule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    extension: Option<Binding>,
    response: Output,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    model: String,
    prompt: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    digest: String,
    input: String,
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Framing {
    Json,
    Array,
    Sse,
    Ndjson,
    Length,
    Binary,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    status: u16,
    framing: Framing,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    records: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event: Option<String>,
    #[serde(default = "single")]
    repeat: usize,
}
fn single() -> usize {
    1
}
fn parts(path: &str) -> Result<Vec<&str>> {
    let list: Vec<_> = path.strip_prefix('/').ok_or(BAD)?.split('/').collect();
    if list.len() > 12 || list.is_empty() || list.iter().any(|s| s.is_empty() || s.len() > 64) {
        return Err(BAD);
    }
    Ok(list)
}
fn param(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}
impl Document {
    fn validate(&self) -> Result<()> {
        if self.schema != "antigem.routes/v1"
            || self.routes.len() > 32
            || json!(self).to_string().len() > 131072
        {
            return Err(LIMIT);
        }
        let mut seen = BTreeSet::new();
        for (i, r) in self.routes.iter().enumerate() {
            if !safe(&r.id)
                || !safe(&r.auth)
                || !matches!(
                    r.method.as_str(),
                    "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
                )
            {
                return Err(BAD);
            }
            let segments = parts(&r.path)?;
            if !seen.insert(&r.id)
                || matches!(
                    segments[0],
                    "control"
                        | "custom"
                        | "health"
                        | "oauth"
                        | ".well-known"
                        | "openai"
                        | "gemini"
                        | "anthropic"
                )
            {
                return Err(COLLISION);
            }
            let mut params = BTreeSet::new();
            for part in &segments {
                if let Some(n) = param(part) {
                    if !safe(n) || !params.insert(n) {
                        return Err(BAD);
                    }
                } else if !safe(part) {
                    return Err(BAD);
                }
            }
            for prev in &self.routes[..i] {
                let prior = parts(&prev.path)?;
                if r.method == prev.method
                    && segments.len() == prior.len()
                    && segments
                        .iter()
                        .zip(prior)
                        .all(|(a, b)| *a == b || param(a).is_some() || param(b).is_some())
                {
                    return Err(COLLISION);
                }
            }
            if r.query.len() > 16
                || r.query.iter().collect::<BTreeSet<_>>().len() != r.query.len()
                || r.query.iter().any(|q| {
                    !safe(q)
                        || matches!(
                            q.as_str(),
                            "key" | "token" | "access_token" | "api_key" | "authorization"
                        )
                })
                || r.extract.len() > 24
            {
                return Err(BAD);
            }
            let mut vars = BTreeSet::new();
            for (key, path) in &r.extract {
                if !safe(key) || matches!(key.as_str(), "reply" | "result" | "index") {
                    return Err(BAD);
                }
                let (source, field) = path.split_once('.').ok_or(BAD)?;
                if !match source {
                    "body" => {
                        matches!(r.method.as_str(), "PUT" | "POST" | "PATCH")
                            && field.split('.').all(safe)
                            && field.len() <= 128
                    }
                    "path" => params.contains(field),
                    "query" => r.query.iter().any(|q| q == field),
                    _ => false,
                } {
                    return Err(BAD);
                }
                vars.insert(key.as_str());
            }
            if let Some(rule) = &r.rule {
                if !vars.contains(rule.prompt.as_str()) || !safe(&rule.model) {
                    return Err(BAD);
                }
                vars.insert("reply");
            }
            if let Some(ext) = &r.extension {
                if !vars.contains(ext.input.as_str())
                    || ext.digest.len() != 64
                    || !ext.digest.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(BAD);
                }
                vars.insert("result");
            }
            vars.insert("index");
            r.response.validate(&vars)?;
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Registry {
    revision: u64,
    active: Option<Arc<Document>>,
    previous: Option<Option<Arc<Document>>>,
    approved: BTreeMap<String, Arc<Vec<u8>>>,
    blocked: BTreeSet<String>,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Example {},
    Import {
        document: Value,
        auth: String,
    },
    Preview {
        expected: u64,
        document: Document,
    },
    Activate {
        expected: u64,
        document: Document,
        reviewed: String,
    },
    Rollback {
        expected: u64,
    },
    Inspect {
        module: extension::Module,
    },
    Approve {
        module: extension::Module,
        reviewed: String,
    },
    Quarantine {
        digest: String,
    },
}
impl Registry {
    fn view(&self) -> Value {
        json!({"revision":self.revision,"document":self.active.as_deref(),"rollback":self.previous.is_some(),
            "extensions":cfg!(feature="extensions"),"approved":self.approved.keys().collect::<Vec<_>>(),"quarantined":self.blocked})
    }
    fn available(&self, id: &str) -> Result<Arc<Vec<u8>>> {
        if self.blocked.contains(id) {
            return Err(QUARANTINE);
        }
        self.approved.get(id).cloned().ok_or(MODULE)
    }
    fn execute(&mut self, c: Command) -> Result<Value> {
        match c {
            Command::Example {} => {
                return decode(
                    include_bytes!("../../../../../examples/custom.json"),
                    Format::Json,
                );
            }
            Command::Import { document, auth } => {
                let doc = import::convert(document, auth)?;
                doc.validate()?;
                return Ok(json!(doc));
            }
            Command::Preview { document, expected } if expected == self.revision => {
                document.validate()?;
                return Ok(json!({"review":fingerprint(expected,&document),"document":document}));
            }
            Command::Activate {
                expected,
                document,
                reviewed,
            } if expected == self.revision => {
                document.validate()?;
                if fingerprint(expected, &document) != reviewed {
                    return Err(REVIEW);
                }
                for binding in document.routes.iter().filter_map(|r| r.extension.as_ref()) {
                    self.available(&binding.digest)?;
                }
                self.previous = Some(self.active.replace(Arc::new(document)));
                self.revision += 1;
            }
            Command::Rollback { expected } if expected == self.revision => {
                self.active = self.previous.take().ok_or(STALE)?;
                self.revision += 1;
            }
            Command::Inspect { module } => {
                let bytes = module.inspect()?;
                return Ok(
                    json!({"digest":hash(&bytes),"bytes":bytes.len(),"abi":"map-i32/v1","memory_bytes":65536,"fuel":10000,"deadline_ms":250}),
                );
            }
            Command::Approve { module, reviewed } => {
                let bytes = module.inspect()?;
                if hash(&bytes) != reviewed {
                    return Err(REVIEW);
                }
                if self.approved.len() >= 8 && !self.approved.contains_key(&reviewed) {
                    return Err(LIMIT);
                }
                self.blocked.remove(&reviewed);
                self.approved.insert(reviewed, Arc::new(bytes));
            }
            Command::Quarantine { digest } => {
                if !self.approved.contains_key(&digest) {
                    return Err(MODULE);
                }
                self.blocked.insert(digest);
            }
            _ => return Err(STALE),
        }
        Ok(self.view())
    }
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    let mut book = s.custom.lock().unwrap();
    if method == "GET" {
        return json_reply(200, book.view());
    }
    parse(body, Format::Json)
        .and_then(|op| book.execute(op))
        .map_or_else(fail, |v| json_reply(200, v))
}

pub(super) async fn dispatch(s: &State, g: &Grant, head: &Parts, bytes: &[u8]) -> Reply {
    if g.scopes != Some([Scope::Custom].into()) || g.provider.is_some() {
        return fail(SCOPE);
    }
    let doc = s.custom.lock().unwrap().active.clone();
    let Some(doc) = doc else {
        return error(404, "unknown_route");
    };
    let Ok(segments) = parts(head.uri.path().strip_prefix("/custom/v1").unwrap_or("")) else {
        return fail(BAD);
    };
    if !segments.iter().all(|v| safe(v)) {
        return fail(BAD);
    }
    for r in &doc.routes {
        if head.method.as_str() != r.method {
            continue;
        }
        let Ok(pattern) = parts(&r.path) else {
            continue;
        };
        if pattern.len() != segments.len() {
            continue;
        }
        let mut params = BTreeMap::new();
        let matches = pattern.iter().zip(&segments).all(|(a, b)| {
            if let Some(key) = param(a) {
                params.insert(key, *b);
                true
            } else {
                a == b
            }
        });
        if !matches {
            continue;
        }
        if g.hints.account.as_deref() != Some(&r.auth) {
            return fail(SCOPE);
        }
        let mut vars = match r.extract(s, g, head, bytes, &params) {
            Ok(vars) => vars,
            Err(e) => return fail(e),
        };
        if let Some(ext) = &r.extension {
            let Some(input) = vars
                .get(&ext.input)
                .and_then(Value::as_i64)
                .and_then(|x| i32::try_from(x).ok())
            else {
                return fail(MISSING);
            };
            let module = match s.custom.lock().unwrap().available(&ext.digest) {
                Ok(m) => m,
                Err(e) => return fail(e),
            };
            let value = match extension::run(module, input).await {
                Ok(value) => value,
                Err(Diagnostic("extension_busy")) => return error(429, "extension_busy"),
                Err(e) => {
                    s.custom.lock().unwrap().blocked.insert(ext.digest.clone());
                    return fail(e);
                }
            };
            if !s.keys.lock().unwrap().is_live(g.id) {
                return fail(SCOPE);
            }
            let book = s.custom.lock().unwrap();
            if book.available(&ext.digest).is_err() {
                return fail(QUARANTINE);
            }
            if !book.active.as_ref().is_some_and(|d| Arc::ptr_eq(d, &doc)) {
                return fail(STALE);
            }
            vars.insert("result".into(), json!(value));
        }
        return r.response.render(&mut vars).unwrap_or_else(fail);
    }
    error(404, "unknown_route")
}
