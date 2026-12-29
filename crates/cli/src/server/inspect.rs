use super::{
    State,
    auth::{Grant, Provider},
    catalog::{Catalog, Lifecycle, Modality},
    discovery,
    routes::{Reply, json_reply},
};
use hyper::http::request::Parts;
use mock_core::{
    Format, decode,
    input::{Issue, Mode, Profile, Turn},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

const WINDOW: usize = 64;
const RECORD_BYTES: usize = 8192;

/// Only serialized allowlisted projections enter the ring. Drop the oldest
/// entry before admitting a new one, even when the new sample is oversized.
#[derive(Default)]
pub(super) struct Inspector {
    next: u64,
    pub(super) cursor: u64,
    finished: Option<Value>,
    removed_through: u64,
    versions: BTreeMap<u64, u64>,
    extras: BTreeMap<u64, Value>,
    capture_until: Option<Instant>,
    captures: BTreeMap<u64, Value>,
    items: VecDeque<(u64, Vec<u8>)>,
}
impl Inspector {
    pub(super) fn start_at(&mut self, id: u64) {
        self.next = id;
    }
    pub(super) fn remember(&mut self, mut view: Value) -> u64 {
        self.next += 1;
        let id = self.next;
        view["id"] = id.into();
        if self.items.len() >= WINDOW
            && let Some((old, _)) = self.items.pop_front()
        {
            self.removed_through = self
                .removed_through
                .max(self.versions.remove(&old).unwrap_or_default());
            self.extras.remove(&old);
            self.captures.remove(&old);
        }
        self.changed(id);
        let mut bytes = view.to_string().into_bytes();
        if bytes.len() > RECORD_BYTES - 128 {
            bytes = json!({"id":id,"omitted":"record_limit"})
                .to_string()
                .into_bytes()
        }
        self.items.push_back((id, bytes));
        id
    }
    pub(super) fn progress(&mut self, id: u64, summary: Value) {
        if let Some((_, bytes)) = self.items.iter_mut().find(|(i, _)| *i == id) {
            let mut data: Value = serde_json::from_slice(bytes).expect("stored projection");
            data["progress"] = summary;
            let changed = data.to_string().into_bytes();
            if changed.len() <= RECORD_BYTES - 128 {
                *bytes = changed;
                self.changed(id);
            }
        }
    }
    pub(super) fn status(&mut self, id: u64, status: u16) {
        if let Some((_, bytes)) = self.items.iter_mut().find(|(i, _)| *i == id) {
            let mut data: Value = serde_json::from_slice(bytes).expect("stored projection");
            data["status"] = status.into();
            *bytes = data.to_string().into_bytes();
            self.changed(id);
        }
    }
    pub(super) fn delivery(&mut self, id: u64, outcome: &str, frames: u64, ms: u64) {
        let Some((_, bytes)) = self.items.iter_mut().find(|(i, _)| *i == id) else {
            return;
        };
        let mut data: Value = serde_json::from_slice(bytes).expect("stored projection");
        data["delivery"] = json!(outcome);
        data["frames"] = json!(frames);
        data["elapsed_ms"] = json!(ms);
        let changed = data.to_string().into_bytes();
        if changed.len() <= RECORD_BYTES {
            *bytes = changed;
            self.changed(id);
        }
    }
    fn changed(&mut self, id: u64) {
        self.cursor += 1;
        self.versions.insert(id, self.cursor);
    }
    pub fn note(&mut self, id: u64, key: &str, value: Value) {
        if !self.versions.contains_key(&id) {
            return;
        }
        let extra = self.extras.entry(id).or_insert_with(|| json!({}));
        extra[key] = value;
        if extra.to_string().len() > RECORD_BYTES {
            extra[key] = json!({"omitted":"detail_limit"})
        }
        self.changed(id);
    }
    pub fn prune(&mut self) {
        if self.capture_until.is_some_and(|end| end <= Instant::now()) {
            self.captures.clear();
            self.capture_until = None;
        }
    }
    pub fn capture_status(&mut self) -> Value {
        self.prune();
        json!({"enabled":self.capture_until.is_some(),"count":self.captures.len(),
            "remaining_ms":self.capture_until.map(|d|d.saturating_duration_since(Instant::now()).as_millis())})
    }
    pub fn capture_command(&mut self, bytes: &[u8]) -> Reply {
        #[derive(Deserialize)]
        #[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
        enum Action {
            Start { seconds: u32 },
            Clear,
            Read { id: u64 },
            Search { text: String },
        }
        self.prune();
        match mock_core::parse::<Action>(bytes, Format::Json) {
            Ok(Action::Start { seconds }) if (1..=900).contains(&seconds) => {
                self.capture_until = Some(Instant::now() + Duration::from_secs(seconds.into()));
            }
            Ok(Action::Clear) => {
                self.capture_until = None;
                self.captures.clear();
            }
            Ok(Action::Read { id }) => {
                return self.captures.get(&id).map_or_else(
                    || super::routes::error(404, "capture_missing"),
                    |rows| json_reply(200, json!({"messages":rows,"remaining_ms":self.capture_until.map(|v|v.saturating_duration_since(Instant::now()).as_millis())})),
                );
            }
            Ok(Action::Search { text }) if !text.is_empty() && text.len() <= 128 => {
                let q = text.to_lowercase();
                let ids: Vec<_> = self
                    .captures
                    .iter()
                    .filter_map(|(id, rows)| {
                        rows.as_array()?
                            .iter()
                            .any(|m| {
                                m["text"]
                                    .as_str()
                                    .is_some_and(|s| s.to_lowercase().contains(&q))
                            })
                            .then_some(*id)
                    })
                    .collect();
                return json_reply(200, json!({"ids":ids}));
            }
            _ => return super::routes::error(400, "invalid_capture"),
        }
        json_reply(200, self.capture_status())
    }
    pub fn annotate(&mut self, id: u64, parts: &Parts, raw: &[u8], grant: &Grant) {
        if !self.versions.contains_key(&id) {
            return;
        }
        let Ok(v) = decode(raw, Format::Json) else {
            return;
        };
        let mut shapes = serde_json::Map::new();
        for key in [
            "model",
            "messages",
            "temperature",
            "max_tokens",
            "max_completion_tokens",
            "max_output_tokens",
            "input",
            "tools",
            "system",
            "contents",
            "instructions",
            "generationConfig",
            "stream",
            "metadata",
            "reasoning",
            "previous_response_id",
        ] {
            if let Some(v) = v.get(key) {
                let shape = match v {
                    Value::Null => json!("null"),
                    Value::Bool(v) => json!(v),
                    Value::Number(n) => json!(n),
                    Value::String(s) => json!({"bytes":s.len()}),
                    Value::Array(a) => json!({"items":a.len()}),
                    Value::Object(m) => json!({"fields":m.len()}),
                };
                shapes.insert(key.into(), shape);
            }
        }
        let headers = parts
            .headers
            .get_all("x-mock-synthetic")
            .iter()
            .collect::<Vec<_>>();
        self.prune();
        if self.capture_until.is_some()
            && headers.len() == 1
            && headers[0] == "true"
            && raw.len() <= 4096
            && let Some(messages) = v["messages"].as_array()
            && messages.len() <= 16
        {
            let safe = messages
                .iter()
                .map(|m| {
                    let role = m["role"].as_str()?;
                    let text = m["content"].as_str()?;
                    if !matches!(role, "user" | "assistant" | "system" | "developer")
                        || text.len() > 2048
                        || [
                            "bearer ",
                            "mock-owner-",
                            "mock-viewer-",
                            "mock-test-",
                            "sk-",
                            "api_key",
                            "private_key",
                            "password",
                            "private_marker",
                        ]
                        .iter()
                        .any(|p| text.to_ascii_lowercase().contains(p))
                    {
                        return None;
                    }
                    Some(json!({"role":role,"text":text}))
                })
                .collect::<Option<Vec<_>>>();
            if let Some(entries) = safe {
                self.captures.insert(id, Value::Array(entries));
            }
        }
        self.note(id,"request",json!({"shape":shapes,"usage":grant.receipt.configured(),
          "work":match parts.headers.get("x-mock-work").and_then(|v|v.to_str().ok()){
            Some("child")=>"child",Some("background")=>"background",_ if grant.hints.attempt>1=>"retry",_=>"request"
          },"attempt":grant.hints.attempt,"fault":grant.incident.as_ref().map(|v|v.marker())}));
    }
    pub fn detail(&mut self, id: u64, owner: bool) -> Option<Value> {
        self.prune();
        let mut row = self.record(id)?;
        row["details"] = self.extras.get(&id).cloned().unwrap_or_else(|| json!({}));
        row["captured"] = json!(owner && self.captures.contains_key(&id));
        Some(row)
    }
    pub fn end_observation(&mut self, report: &Value) {
        self.cursor += 1;
        self.finished = Some(
            json!({"turns":report["completed"],"stop":report["stop"],"ms":report["virtual_ms"]}),
        );
    }
    pub fn updates(&self, from: Option<u64>) -> Value {
        let gap = from.is_some_and(|n| n < self.removed_through || n > self.cursor);
        let reset = from.is_none() || gap;
        let records=self.items.iter().filter_map(|(id,data)|{
            let stamp=self.versions[id];
            if !reset&&stamp<=from.unwrap_or(0){return None}
            let v:Value=serde_json::from_slice(data).ok()?;
            let mut row=json!({"id":id,"stamp":stamp});
            for k in ["route","status","key_id","delivery","frames","elapsed_ms","normalize_us","request_bytes","omitted"]{
                if let Some(value)=v.get(k){row[k]=value.clone()}
            }
            row["fields"]=json!({"stream":v["fields"]["stream"],"message_count":v["fields"]["message_count"]});
            row["decision"]=json!({"winner":v["decision"]["winner"],"reason":v["decision"]["reason"]});
            Some(row)
        }).collect::<Vec<_>>();
        json!({"cursor":self.cursor,"finished":self.finished,"gap":gap,"reset":reset,"capacity":WINDOW,"evicted":self.next-self.items.len() as u64,
               "oldest":self.items.front().map(|(id,_)|id),"total":self.next,"records":records})
    }
    pub fn record(&self, id: u64) -> Option<Value> {
        let (_, s) = self.items.iter().rev().find(|(i, _)| *i == id)?;
        serde_json::from_slice(s).ok()
    }
    pub fn list(&self) -> Value {
        let records: Vec<Value> = self
            .items
            .iter()
            .map(|(_, v)| serde_json::from_slice(v).expect("internal JSON"))
            .collect();
        json!({"records":records,"capacity":WINDOW,"evicted":self.next-self.items.len() as u64})
    }
    pub fn diff(&self, left: u64, right: u64) -> Option<Value> {
        let (a, b) = (self.record(left)?, self.record(right)?);
        let mut diff = serde_json::Map::new();
        for k in [
            "method", "route", "origin", "accept", "policy", "revision", "status", "fields",
            "issue",
        ] {
            if a[k] != b[k] {
                diff.insert(k.into(), json!([a[k], b[k]]));
            }
        }
        Some(json!({"left":left,"right":right,"changed":diff}))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diff {
    pub left: u64,
    pub right: u64,
}

pub fn normalize(
    bytes: &[u8],
    catalog: &Catalog,
    grant: Option<&Grant>,
    mode: Mode,
) -> Result<Turn, (u16, Issue)> {
    let issue = |code, path: &str| {
        (
            400,
            Issue {
                code,
                path: path.into(),
            },
        )
    };
    let value = decode(bytes, Format::Json).map_err(|e| issue(e.0, ""))?;
    let name = value["model"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| issue("invalid_model", "/model"))?;
    let model = catalog
        .resolve(Provider::Openai, name)
        .filter(|m| m.lifecycle != Lifecycle::Retired && grant.is_none_or(|g| g.allows(&m.id)))
        .ok_or_else(|| {
            (
                404,
                Issue {
                    code: "model_not_found",
                    path: "/model".into(),
                },
            )
        })?;
    let profile = Profile {
        images: model.modalities.contains(&Modality::Image),
        tools: model.tools,
        reasoning: model.thinking,
        stream: model.stream,
        max_output: model.output,
        temperature_milli: model.temperature_milli,
    };
    Turn::chat(value, profile, mode).map_err(|e| (400, e))
}

pub(super) fn invalid(status: u16, issue: &Issue) -> Reply {
    let mut body = discovery::problem(Provider::Openai, status, issue.code);
    body["error"]["param"] = json!(issue.path);
    json_reply(status, body)
}

fn policy(parts: &Parts) -> Option<Mode> {
    match parts.uri.query() {
        None | Some("policy=strict") => Some(Mode::Strict),
        Some("policy=explore") => Some(Mode::Explore),
        _ => None,
    }
}

/// The caller explicitly supplies a synthetic body. No request key or HTTP
/// headers go through this path and no record is created.
pub fn synthetic(bytes: &[u8], state: &State) -> Reply {
    let catalog = state.registry.lock().unwrap().current.clone();
    match normalize(bytes, &catalog, None, Mode::Explore) {
        Ok(turn) => {
            let structure = turn
                .messages
                .iter()
                .map(|m| {
                    m.parts
                        .iter()
                        .map(|p| match p {
                            mock_core::input::Part::Text(t) => json!({"text_bytes":t.len()}),
                            mock_core::input::Part::Image => json!({"type":"image"}),
                            mock_core::input::Part::Function => json!({"type":"function"}),
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            json_reply(200, json!({"fields":turn.metadata(),"structure":structure}))
        }
        Err((s, e)) => invalid(s, &e),
    }
}

pub fn inspect(parts: &Parts, body: &[u8], grant: &Grant, state: &State) -> Reply {
    let start = Instant::now();
    let Some(mode) = policy(parts) else {
        return invalid(
            400,
            &Issue {
                code: "invalid_query",
                path: "/query".into(),
            },
        );
    };
    let catalog = grant
        .pinned
        .clone()
        .unwrap_or_else(|| state.registry.lock().unwrap().current.clone());
    let accept = match parts.headers.get("accept").and_then(|v| v.to_str().ok()) {
        Some("application/json") => "json",
        Some("text/event-stream") => "sse",
        None => "absent",
        _ => "other",
    };
    let mut view = json!({"method":"POST","route":"openai.inspect","origin":if parts.headers.contains_key("origin"){"same"}else{"absent"},
        "revision":catalog.revision,"key_id":grant.id,"accept":accept,"request_bytes":body.len(),
        "policy":if mode==Mode::Explore{"explore"}else{"strict"}});
    let result = normalize(body, &catalog, Some(grant), mode);
    let mut reply = match result {
        Ok(turn) => {
            let fields = turn.metadata();
            view["fields"] = fields.clone();
            json_reply(200, fields)
        }
        Err((status, e)) => {
            view["issue"] = json!(e);
            invalid(status, &e)
        }
    };
    view["status"] = reply.status().as_u16().into();
    view["normalize_us"] = (start.elapsed().as_micros() as u64).into();
    let id = state.inspector.lock().unwrap().remember(view);
    reply.headers_mut().insert("x-mock-request-id", id.into());
    reply
}
