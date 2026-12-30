//! Closed, in-memory protocol lab. Evidence comes from committed transitions,
//! never from reading, losing or closing a projection of those transitions.
mod acp;
pub use acp::stdio;
mod a2a;
mod projections;

use super::{
    State,
    auth::Grant,
    routes::{Reply, error, full, json_reply},
};
use hyper::{Response, body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, parse, session::name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_agent_request");
const CONFLICT: Diagnostic = Diagnostic("conflicting_identity");
const STALE: Diagnostic = Diagnostic("stale_task");
const CLOSED: Diagnostic = Diagnostic("task_not_active");
const UNSUPPORTED: Diagnostic = Diagnostic("unsupported_method");
const LIMIT: Diagnostic = Diagnostic("agent_capacity");
const ARTIFACT: &str = "export const sum = (a,b) => a+b;\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Peer {
    A2a,
    Acp,
    AgUi,
    Managed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Phase {
    Submitted,
    Working,
    InputRequired,
    Completed,
    Canceled,
    Rejected,
}
impl Phase {
    fn terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Canceled | Self::Rejected)
    }
}
#[derive(Clone, Serialize)]
struct Run {
    id: String,
    parent: String,
    source: Peer,
    step: String,
    tool: String,
    #[serde(skip)]
    key: u64,
    expires: u64,
    phase: Phase,
    events: Vec<Phase>,
}
impl Run {
    fn new(id: String, source: Peer, key: u64, now: u64) -> Self {
        Self {
            parent: format!("context-{id}"),
            step: format!("review-{id}"),
            tool: format!("patch-{id}"),
            id,
            source,
            key,
            expires: now.saturating_add(60_000),
            phase: Phase::Submitted,
            events: vec![Phase::Submitted],
        }
    }
    fn transition(&mut self, to: Phase) -> Result<()> {
        use Phase::*;
        if self.phase.terminal() {
            return Err(CLOSED);
        }
        if !matches!(
            (self.phase, to),
            (Submitted, Working)
                | (Working, InputRequired)
                | (InputRequired, Completed | Rejected)
                | (_, Canceled)
        ) {
            return Err(CONFLICT);
        }
        self.phase = to;
        self.events.push(to);
        Ok(())
    }
    fn review(&mut self) -> Result<()> {
        self.transition(Phase::Working)?;
        self.transition(Phase::InputRequired)
    }
    fn resolve(&mut self, text: &str) -> Result<()> {
        self.transition(match text {
            "approve" => Phase::Completed,
            "decline" => Phase::Rejected,
            _ => return Err(BAD),
        })
    }
    fn links(&self) -> Value {
        json!({"run":self.id,"parent":self.parent,"step":self.step,"tool":self.tool})
    }
}

#[derive(Default)]
pub(super) struct Lab {
    revision: u64,
    enabled: BTreeSet<Peer>,
    next: u64,
    runs: BTreeMap<String, Run>,
    messages: BTreeMap<(u64, Peer, String), ([u8; 32], String)>,
}
impl Lab {
    fn lookup(&self, key: u64, id: &str, peer: Peer, now: u64) -> Result<&Run> {
        self.runs
            .get(id)
            .filter(|r| r.key == key && r.source == peer && r.expires > now)
            .ok_or(STALE)
    }
    fn submit(
        &mut self,
        key: u64,
        peer: Peer,
        now: u64,
        message: &str,
        target: Option<&str>,
        text: &str,
    ) -> Result<Run> {
        let k = (key, peer, message.to_owned());
        let hash: [u8; 32] = Sha256::digest(json!([target, text]).to_string()).into();
        if let Some((old, id)) = self.messages.get(&k) {
            if *old != hash {
                return Err(CONFLICT);
            }
            return self.lookup(key, id, peer, now).cloned();
        }
        let r = if let Some(id) = target {
            let mut r = self.lookup(key, id, peer, now)?.clone();
            r.resolve(text)?;
            r
        } else {
            if text != "repair" {
                return Err(BAD);
            }
            if self.runs.len() >= 128 || self.runs.values().filter(|r| r.key == key).count() >= 16 {
                return Err(LIMIT);
            }
            self.next += 1;
            let mut r = Run::new(format!("task-{}", self.next), peer, key, now);
            r.review()?;
            r
        };
        self.runs.insert(r.id.clone(), r.clone());
        self.messages.insert(k, (hash, r.id.clone()));
        Ok(r)
    }
    fn cancel(&mut self, key: u64, peer: Peer, id: &str, now: u64) -> Result<Run> {
        let mut r = self.lookup(key, id, peer, now)?.clone();
        r.transition(Phase::Canceled)?;
        self.runs.insert(id.to_owned(), r.clone());
        Ok(r)
    }
    fn status(&self) -> Value {
        json!({"revision":self.revision,"enabled":self.enabled,
            "traces":self.runs.values().collect::<Vec<_>>()})
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Configure {
        expected: u64,
        enabled: BTreeSet<Peer>,
    },
    PurgeExpired {
        expected: u64,
    },
}
pub(super) fn control(state: &State, method: &str, body: &[u8]) -> Reply {
    let mut lab = state.agents.lock().unwrap();
    if method == "POST" {
        let Ok(c) = parse::<Control>(body, Format::Json) else {
            return error(400, BAD.0);
        };
        match c {
            Control::Configure { expected, enabled } if expected == lab.revision => {
                if enabled.contains(&Peer::Acp) {
                    return error(400, "stdio_only");
                }
                lab.enabled = enabled;
            }
            Control::PurgeExpired { expected } if expected == lab.revision => {
                let now = state.clock.now();
                lab.runs.retain(|_, r| r.expires > now);
                let active: BTreeSet<_> = lab.runs.keys().cloned().collect();
                lab.messages.retain(|_, (_, id)| active.contains(id));
            }
            _ => return error(409, "agent_revision"),
        }
        lab.revision += 1;
    }
    json_reply(200, lab.status())
}
fn identifier(v: &Value) -> Result<&str> {
    v.as_str().filter(|id| name(id)).ok_or(BAD)
}
fn only(v: &Value, fields: &[&str]) -> Result<()> {
    if !v
        .as_object()
        .is_some_and(|m| m.keys().all(|k| fields.contains(&k.as_str())))
    {
        return Err(BAD);
    }
    Ok(())
}

fn sse(events: Vec<Value>, cursor: usize) -> Result<Reply> {
    if cursor > events.len() {
        return Err(BAD);
    }
    let mut data = String::new();
    for (i, event) in events.iter().enumerate().skip(cursor) {
        use std::fmt::Write;
        writeln!(data, "id: {}\ndata: {event}\n", i + 1).expect("write to String")
    }
    Ok(Response::builder()
        .status(200)
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(full(Bytes::from(data)))
        .expect("fixed headers"))
}

fn peer(path: &str) -> Option<Peer> {
    match path {
        "/.well-known/agent-card.json" | "/a2a" => Some(Peer::A2a),
        _ if path.starts_with("/ag-ui/") => Some(Peer::AgUi),
        _ if path.starts_with("/managed/v1/") => Some(Peer::Managed),
        _ => None,
    }
}
pub(super) fn matches(path: &str) -> bool {
    peer(path).is_some()
}
pub(super) fn dispatch(state: &State, g: &Grant, parts: &Parts, body: &[u8]) -> Reply {
    let path = parts.uri.path();
    let Some(adapter) = peer(path) else {
        return error(404, "unknown_peer");
    };
    let mut lab = state.agents.lock().unwrap();
    if !lab.enabled.contains(&adapter) {
        return error(404, "agent_disabled");
    }
    if parts.uri.query().is_some() || body.len() > 16384 {
        return error(400, BAD.0);
    }
    let method = parts.method.as_str();
    let now = state.clock.now();
    if path == "/.well-known/agent-card.json" && method == "GET" {
        return json_reply(
            200,
            a2a::card(state.endpoint.get().expect("bound listener")),
        );
    }
    let cursor = match parts.headers.get("last-event-id") {
        None => 0,
        Some(h) if parts.headers.get_all("last-event-id").iter().count() == 1 => {
            let Some(n) = h.to_str().ok().and_then(|s| s.parse().ok()) else {
                return error(400, "invalid_cursor");
            };
            n
        }
        _ => return error(400, "invalid_cursor"),
    };
    let v = if body.is_empty() {
        Value::Null
    } else {
        match decode(body, Format::Json) {
            Ok(v) => v,
            Err(_) => return error(400, BAD.0),
        }
    };
    if adapter == Peer::A2a && path == "/a2a" && method == "POST" {
        return a2a::handle(&mut lab, g.id, now, v, cursor);
    }
    let response = match adapter {
        Peer::AgUi if method == "GET" => projections::ui(&lab, g.id, now, path, cursor),
        Peer::Managed => projections::managed(&mut lab, g.id, now, path, method, v, cursor),
        _ => Err(UNSUPPORTED),
    };
    response.unwrap_or_else(|e| {
        error(
            match e {
                STALE | UNSUPPORTED => 404,
                CONFLICT | CLOSED => 409,
                LIMIT => 429,
                _ => 400,
            },
            e.0,
        )
    })
}
