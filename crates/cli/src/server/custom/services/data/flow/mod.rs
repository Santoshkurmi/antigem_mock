//! A typed, bounded request graph over one actor-scoped transaction. A graph
//! never names a file, network target, executable, or host credential.
use super::*;

use std::sync::Arc;
mod author;
mod compile;
mod live;
mod run;
pub(in crate::server::custom::services) use author::{debug, edit, scaffold};
pub(in crate::server::custom::services) use live::{Desk, Job, deliver};

const INVALID_FLOW: Diagnostic = Diagnostic("invalid_service_flow");
const CYCLE: Diagnostic = Diagnostic("flow_cycle");
const UNBOUND: Diagnostic = Diagnostic("flow_unbound");
const UNREACHABLE: Diagnostic = Diagnostic("flow_unreachable");
const RESOURCE: Diagnostic = Diagnostic("flow_resource_conflict");
const JOIN: Diagnostic = Diagnostic("flow_join_missing");
const TYPE: Diagnostic = Diagnostic("flow_type");
const BUDGET: Diagnostic = Diagnostic("flow_budget");
const HALT: Diagnostic = Diagnostic("flow_pause");
const CANCEL: Diagnostic = Diagnostic("flow_cancelled");
const VERSION: &str = "antigem.service-flow/v1";
const STEPS: u64 = 512;
const MAX_TIME: u64 = 30000;
type Vars = BTreeMap<String, Value>;
type Types = BTreeMap<String, Kind>;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Text,
    Integer,
    Boolean,
    Object,
    Array,
    Json,
}
impl Kind {
    fn matches(self, v: &Value) -> bool {
        match self {
            Self::Text => v.is_string(),
            Self::Integer => v.is_i64(),
            Self::Boolean => v.is_boolean(),
            Self::Object => v.is_object(),
            Self::Array => v.is_array(),
            Self::Json => true,
        }
    }
    fn check(self, other: Self) -> Result<()> {
        if self == Self::Json || self == other {
            Ok(())
        } else {
            Err(TYPE)
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Graph {
    schema: String,
    revision: u64,
    routes: Vec<Endpoint>,
    functions: BTreeMap<String, Function>,
    #[serde(default)]
    breakpoints: BTreeSet<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    collection: String,
    operation: String,
    flow: String,
    #[serde(default)]
    middleware: Vec<String>,
    status: u16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    revision: u64,
    input: Kind,
    output: Kind,
    entry: String,
    nodes: BTreeMap<String, Node>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    flow: String,
    value: Value,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Node {
    Parameter {
        source: String,
        field: Option<String>,
        value_type: Kind,
        default: Option<Value>,
        next: String,
    },
    Validate {
        value: Value,
        schema: Value,
        next: String,
    },
    Lookup {
        table: String,
        id: Value,
        next: String,
    },
    List {
        table: String,
        next: String,
    },
    Map {
        fields: Vars,
        next: String,
    },
    Calculate {
        op: String,
        left: Value,
        right: Option<Value>,
        next: String,
    },
    Branch {
        op: String,
        left: Value,
        right: Value,
        yes: String,
        no: String,
    },
    Call {
        flow: String,
        value: Value,
        next: String,
    },
    Loop {
        items: Value,
        flow: String,
        limit: usize,
        next: String,
    },
    Parallel {
        lanes: BTreeMap<String, Call>,
        join: String,
    },
    Join {
        of: String,
        next: String,
    },
    Transaction {
        table: String,
        op: String,
        id: Option<Value>,
        value: Option<Value>,
        etag: Option<Value>,
        next: String,
    },
    Wait {
        ms: u64,
        next: String,
    },
    Event {
        name: String,
        value: Value,
        next: String,
    },
    Return {
        value: Value,
    },
    Error {
        status: u16,
        code: String,
    },
}
impl Node {
    fn edges(&self) -> Vec<&str> {
        use Node::*;
        match self {
            Branch { yes, no, .. } => vec![yes, no],
            Parallel { join, .. } => vec![join],
            Return { .. } | Error { .. } => vec![],
            Parameter { next, .. }
            | Validate { next, .. }
            | Lookup { next, .. }
            | List { next, .. }
            | Map { next, .. }
            | Calculate { next, .. }
            | Call { next, .. }
            | Loop { next, .. }
            | Join { next, .. }
            | Transaction { next, .. }
            | Wait { next, .. }
            | Event { next, .. } => vec![next],
        }
    }
    fn calls(&self) -> Vec<&str> {
        match self {
            Self::Call { flow, .. } | Self::Loop { flow, .. } => vec![flow],
            Self::Parallel { lanes, .. } => lanes.values().map(|c| c.flow.as_str()).collect(),
            _ => vec![],
        }
    }
}

#[derive(Default, Clone, Serialize)]
struct Effects {
    reads: BTreeSet<String>,
    writes: BTreeSet<String>,
    events: bool,
}
impl Effects {
    fn merge(&mut self, other: &Self) {
        self.reads.extend(other.reads.iter().cloned());
        self.writes.extend(other.writes.iter().cloned());
        self.events |= other.events;
    }
    fn conflicts(&self, other: &Self) -> bool {
        !self.writes.is_disjoint(&other.writes)
            || !self.reads.is_disjoint(&other.writes)
            || !self.writes.is_disjoint(&other.reads)
    }
}
pub(in crate::server::custom::services) struct Program {
    source: Value,
    graph: Graph,
    pub(in crate::server::custom::services) hooks: scripts::Hooks,
    schemas: BTreeMap<String, Schema>,
    effects: BTreeMap<String, Effects>,
    digest: String,
}
#[cfg(feature = "realtime")]
impl Program {
    pub(in crate::server::custom::services) fn emits(&self, event: &str) -> bool {
        self.graph.functions.values().any(|f| {
            f.nodes
                .values()
                .any(|node| matches!(node,Node::Event{name,..} if name==event))
        })
    }
}
pub(in crate::server::custom::services) struct Request {
    route: usize,
    body: Value,
    id: Option<String>,
    query: String,
    headers: Vars,
    key: Option<String>,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(in crate::server::custom::services) struct Controls {
    pub steps: Option<u64>,
    pub after: u64,
    pub breakpoints: BTreeSet<String>,
    pub ignore_breakpoints: bool,
    pub cancel_at: Option<String>,
}
pub(in crate::server::custom::services) struct Outcome {
    pub answer: Option<Answer>,
    pub elapsed: u64,
    pub log: Vec<Value>,
    pub marker: Option<Value>,
    pub events: Vec<Value>,
    pub changes: Vec<Value>,
    pub replay: bool,
    pub state: &'static str,
}
impl Outcome {
    fn empty() -> Self {
        Self {
            answer: None,
            elapsed: 0,
            log: vec![],
            marker: None,
            events: vec![],
            changes: vec![],
            replay: false,
            state: "ready",
        }
    }
    fn view(&self) -> Value {
        json!({"state":self.state,"answer":self.answer,"elapsed_ms":self.elapsed,"trace":self.log,"paused":self.marker,
        "events":self.events,"changes":self.changes,"replay":self.replay,"steps":self.log.len()})
    }
}
fn protected(key: &str) -> bool {
    let name = key.to_ascii_lowercase();
    [
        "password",
        "secret",
        "token",
        "authorization",
        "credential",
        "cookie",
        "signature",
        "key",
        "private",
    ]
    .iter()
    .any(|k| name.contains(k))
}
fn mask(v: &Value, depth: u8) -> Value {
    if depth > 3 {
        return json!("[nested]");
    }
    match v {
        Value::String(s) if s.len() > 128 || mock_core::pack::sensitive(s) => json!("[masked]"),
        Value::Object(m) => Value::Object(
            m.iter()
                .take(12)
                .map(|(k, v)| {
                    (
                        k.clone(),
                        if protected(k) {
                            json!("[masked]")
                        } else {
                            mask(v, depth + 1)
                        },
                    )
                })
                .collect(),
        ),
        Value::Array(items) => {
            Value::Array(items.iter().take(6).map(|v| mask(v, depth + 1)).collect())
        }
        _ => v.clone(),
    }
}
type Reference<'a> = (&'a str, Option<&'a str>, Option<Kind>);
fn reference(value: &Value) -> Result<Option<Reference<'_>>> {
    let Some(object) = value.as_object().filter(|v| v.contains_key("ref")) else {
        return Ok(None);
    };
    if object
        .keys()
        .any(|k| !matches!(k.as_str(), "ref" | "field" | "as" | "default"))
    {
        return Err(INVALID_FLOW);
    }
    let name = value["ref"].as_str().filter(|s| safe(s)).ok_or(UNBOUND)?;
    let field = object
        .get("field")
        .map(|v| {
            v.as_str()
                .filter(|field| field.len() <= 160 && field.split('.').all(safe))
                .ok_or(TYPE)
        })
        .transpose()?;
    let kind = object
        .get("as")
        .map(|k| serde_json::from_value::<Kind>(k.clone()).map_err(|_| TYPE))
        .transpose()?;
    if field.is_some() != kind.is_some()
        || object
            .get("default")
            .is_some_and(|v| kind.is_none_or(|k| !k.matches(v)))
    {
        return Err(TYPE);
    }
    Ok(Some((name, field, kind)))
}
