//! Typed, bounded workflow graphs. Evaluation is pure. Tools and manual
//! responses refer to explicit fixture events, with no executor capability.
mod execute;
mod validate;
use crate::{Diagnostic, Result, session::name};
pub use execute::{Checkpoint, Controls, Run};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_graph");
const TYPE: Diagnostic = Diagnostic("graph_type_mismatch");
const MISSING: Diagnostic = Diagnostic("missing_target");
const TIME: Diagnostic = Diagnostic("missing_timeout");
const JOIN: Diagnostic = Diagnostic("missing_join");

type Values = BTreeMap<String, Value>;
type Types = BTreeMap<String, DataType>;
type Links = BTreeMap<String, String>;

#[derive(Deserialize, Clone, Debug, PartialEq, Copy)]
#[serde(rename_all = "snake_case")]
enum DataType {
    Text,
    Integer,
    Boolean,
    Json,
}
impl DataType {
    fn permits(self, v: &Value) -> bool {
        v.to_string().len() <= 4096
            && match self {
                Self::Text => v.is_string(),
                Self::Integer => v
                    .as_i64()
                    .is_some_and(|i| i.unsigned_abs() <= 9_007_199_254_740_991),
                Self::Boolean => v.is_boolean(),
                Self::Json => true,
            }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    schema: String,
    id: String,
    budget: Budget,
    flows: BTreeMap<String, Flow>,
    #[serde(default)]
    inputs: Values,
    #[serde(default)]
    fixtures: BTreeMap<String, Vec<Fixture>>,
    #[serde(default)]
    layout: BTreeMap<String, [u32; 2]>,
    #[serde(default)]
    breakpoints: BTreeSet<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    steps: usize,
    ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    value: Value,
    #[serde(default)]
    ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Flow {
    entry: String,
    #[serde(default)]
    params: Types,
    #[serde(default)]
    vars: Types,
    output: DataType,
    nodes: BTreeMap<String, Node>,
}
impl Flow {
    fn ty(&self, key: &str) -> Result<DataType> {
        self.vars
            .get(key)
            .or_else(|| self.params.get(key))
            .copied()
            .ok_or(TYPE)
    }
    fn compatible(&self, expr: &Value, ty: DataType) -> Result<()> {
        if let Some(key) = reference(expr) {
            let actual = self.ty(key)?;
            if ty == actual || ty == DataType::Json {
                return Ok(());
            }
        } else if ty.permits(expr) {
            return Ok(());
        }
        Err(TYPE)
    }
}
#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    links: Links,
    #[serde(flatten)]
    op: Op,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    port: String,
    equals: Value,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Request {
        into: String,
        value: Value,
    },
    Condition {
        field: String,
        equals: Value,
    },
    Choose {
        field: String,
        cases: Vec<Case>,
    },
    Reply {
        value: Value,
    },
    Wait {
        ms: u64,
    },
    Manual {
        into: String,
        #[serde(default)]
        timeout_ms: u64,
    },
    Loop {
        limit: u32,
    },
    Tool {
        name: String,
        into: String,
        #[serde(default)]
        args: Values,
        #[serde(default)]
        timeout_ms: u64,
    },
    Parallel {
        join: String,
    },
    Join {
        #[serde(default)]
        timeout_ms: u64,
        #[serde(default)]
        take: Links,
    },
    Assert {
        field: String,
        equals: Value,
    },
    Timeout,
    Jump,
    Subflow {
        flow: String,
        into: String,
        #[serde(default)]
        bind: Values,
    },
    End {
        value: Value,
    },
}
impl Op {
    fn kind(&self) -> &'static str {
        match self {
            Self::Request { .. } => "request",
            Self::Condition { .. } => "condition",
            Self::Choose { .. } => "choose",
            Self::Reply { .. } => "reply",
            Self::Wait { .. } => "wait",
            Self::Manual { .. } => "manual",
            Self::Loop { .. } => "loop",
            Self::Tool { .. } => "tool",
            Self::Parallel { .. } => "parallel",
            Self::Join { .. } => "join",
            Self::Assert { .. } => "assert",
            Self::Timeout => "timeout",
            Self::Jump => "jump",
            Self::Subflow { .. } => "subflow",
            Self::End { .. } => "end",
        }
    }
}
fn reference(v: &Value) -> Option<&str> {
    if v.as_object()?.len() != 1 {
        return None;
    }
    v.get("ref")?.as_str()
}
fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}
fn address(flow: &str, id: &str) -> String {
    format!("{flow}/{id}")
}

pub struct Program {
    graph: Graph,
    pub fingerprint: String,
    pub warnings: Vec<String>,
}
impl Program {
    pub fn compile(mut doc: Value) -> Result<Self> {
        let graph: Graph = serde_json::from_value(doc.clone()).map_err(|_| BAD)?;
        let warnings = validate::validate(&graph)?;
        let map = doc.as_object_mut().ok_or(BAD)?;
        map.remove("layout");
        map.remove("breakpoints");
        Ok(Self {
            graph,
            fingerprint: hash(&doc),
            warnings,
        })
    }
    pub fn review(&self) -> Value {
        json!({"digest":self.fingerprint,"warnings":self.warnings,"flows":self.graph.flows.len(),
            "nodes":self.graph.flows.values().map(|f|f.nodes.len()).sum::<usize>()})
    }
    pub fn run(&self, commands: Controls) -> Result<Run> {
        execute::run(self, commands)
    }
}

/// Copy a closed or partial selection inside a named flow. Outgoing targets
/// outside the selection stay explicit. The caller connects the new entry.
pub fn duplicate(doc: &mut Value, flow: &str, ids: &[String]) -> Result<Links> {
    if ids.is_empty() || ids.len() > 64 || !name(flow) {
        return Err(BAD);
    }
    let nodes = doc["flows"][flow]["nodes"].as_object().ok_or(BAD)?;
    let mut remap = Links::new();
    for id in ids {
        if !name(id) || !nodes.contains_key(id) || remap.contains_key(id) {
            return Err(MISSING);
        }
        let mut n = 1;
        loop {
            let copy = format!("{}_{n}", &id[..id.len().min(58)]);
            if !nodes.contains_key(&copy) && !remap.values().any(|k| *k == copy) {
                remap.insert(id.clone(), copy);
                break;
            }
            n += 1
        }
    }
    if nodes.len() + remap.len() > 128 {
        return Err(BAD);
    }
    for (id, new) in &remap {
        let mut node = doc["flows"][flow]["nodes"][id].clone();
        if !node.is_object() {
            return Err(BAD);
        }
        if let Some(links) = node.get_mut("links").and_then(Value::as_object_mut) {
            for to in links.values_mut() {
                if let Some(copy) = to.as_str().and_then(|v| remap.get(v)) {
                    *to = json!(copy)
                }
            }
        }
        if let Some(copy) = node["join"].as_str().and_then(|v| remap.get(v)) {
            node["join"] = json!(copy)
        }
        doc["flows"][flow]["nodes"][new] = node;
        let from = address(flow, id);
        let to = address(flow, new);
        if let Some(sample) = doc["fixtures"].get(&from).cloned() {
            doc["fixtures"][&to] = sample;
        }
        if let Some(pos) = doc["layout"].get(&from).cloned() {
            let origin = pos.as_array().filter(|a| a.len() == 2).ok_or(BAD)?;
            doc["layout"][&to] = json!(
                origin
                    .iter()
                    .map(|n| n.as_u64().unwrap_or(0).min(9900) + 56)
                    .collect::<Vec<_>>()
            );
        }
        if doc["breakpoints"]
            .as_array()
            .is_some_and(|v| v.contains(&json!(from)))
        {
            doc["breakpoints"].as_array_mut().unwrap().push(json!(to));
        }
    }
    Ok(remap)
}
