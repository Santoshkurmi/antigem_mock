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
use std::{collections::VecDeque, time::Instant};

const WINDOW: usize = 64;
const RECORD_BYTES: usize = 8192;

/// Only serialized allowlisted projections enter the ring. Drop the oldest
/// entry before admitting a new one, even when the new sample is oversized.
#[derive(Default)]
pub(super) struct Inspector {
    next: u64,
    items: VecDeque<(u64, Vec<u8>)>,
}
impl Inspector {
    pub(super) fn remember(&mut self, mut view: Value) -> u64 {
        self.next += 1;
        let id = self.next;
        view["id"] = id.into();
        if self.items.len() >= WINDOW {
            self.items.pop_front();
        }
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
            }
        }
    }
    pub(super) fn status(&mut self, id: u64, status: u16) {
        if let Some((_, bytes)) = self.items.iter_mut().find(|(i, _)| *i == id) {
            let mut data: Value = serde_json::from_slice(bytes).expect("stored projection");
            data["status"] = status.into();
            *bytes = data.to_string().into_bytes();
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
            *bytes = changed
        }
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
