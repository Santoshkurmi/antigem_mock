//! Two pinned MCP wire revisions. Local transport credentials select the
//! simulated tenant. No JSON-RPC method has access to control-plane actions.
mod calls;
mod methods;
mod rpc;
mod subscriptions;
mod transport;

use super::{
    State,
    auth::{Grant, random_id},
    routes::{Reply, error, json_reply},
};
use mock_core::{
    Diagnostic, Format, Result, decode, parse,
    project::{Key, Request as FileRequest},
    toolbox::{Command, Scope},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
pub(super) use transport::http;
pub use transport::stdio;

const CURRENT: &str = "2026-07-28";
const LEGACY: &str = "2025-11-25";
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const INFO: &str = "io.modelcontextprotocol/serverInfo";
const CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const LEVEL: &str = "io.modelcontextprotocol/logLevel";
const SUB: &str = "io.modelcontextprotocol/subscriptionId";
const BAD: Diagnostic = Diagnostic("invalid_mcp_config");
const MAX_MESSAGE: usize = 262144;
const MAX_INPUT_RESPONSE: usize = 8192;
const SESSION_TTL: Duration = Duration::from_secs(600);
const INPUT_TTL: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(25);
const INFO_VALUE: fn() -> Value =
    || json!({"name":"antigem-mock","version":env!("CARGO_PKG_VERSION")});

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    templates: BTreeMap<String, String>,
    versions: Vec<String>,
    keys: Vec<u64>,
    actors: Vec<String>,
    runs: Vec<String>,
    tools: Vec<String>,
    page_size: usize,
    #[serde(default)]
    resources: bool,
    #[serde(default)]
    prompts: bool,
    #[serde(default)]
    subscriptions: bool,
    #[serde(default)]
    sampling: bool,
    #[serde(default)]
    elicitation: bool,
}
fn valid(v: &str) -> bool {
    mock_core::session::name(v) && !mock_core::pack::sensitive(v)
}
impl Policy {
    fn validate(&self) -> Result<()> {
        if self.templates.len() > 16
            || self.templates.iter().any(|(k, v)| {
                !valid(k)
                    || v.len() > 1024
                    || v.matches("{topic}").count() != 1
                    || mock_core::pack::sensitive(v)
            })
            || !(1..=32).contains(&self.page_size)
            || self.versions.len() > 2
            || self
                .versions
                .iter()
                .any(|v| !matches!(v.as_str(), CURRENT | LEGACY))
            || self.keys.len() > 128
            || self.keys.contains(&0)
            || self.actors.len() > 32
            || self.runs.len() > 32
            || self.tools.len() > 64
            || self
                .actors
                .iter()
                .chain(&self.runs)
                .chain(&self.tools)
                .any(|v| !valid(v))
            || self.versions.iter().collect::<BTreeSet<_>>().len() != self.versions.len()
        {
            return Err(BAD);
        }
        Ok(())
    }
    fn enabled(&self, v: &str) -> bool {
        self.versions.iter().any(|s| s == v)
    }
    fn accepts(&self, scope: &Scope) -> bool {
        self.keys.contains(&scope.key_id)
            && self.actors.contains(&scope.actor)
            && self.runs.contains(&scope.run)
    }
    fn caps(&self) -> Value {
        let mut v = json!({"logging":{},"tools":{"listChanged":self.subscriptions}});
        if self.resources {
            v["resources"] =
                json!({"listChanged":self.subscriptions,"subscribe":self.subscriptions})
        }
        if self.prompts {
            v["prompts"] = json!({"listChanged":self.subscriptions})
        }
        v
    }
}

#[derive(Clone, Default)]
struct Capabilities {
    sampling: bool,
    elicitation: bool,
}
impl Capabilities {
    fn new(v: &Value) -> Self {
        Self {
            sampling: v["sampling"].is_object(),
            elicitation: v["elicitation"].is_object()
                && (v["elicitation"]["form"].is_object() || v["elicitation"] == json!({})),
        }
    }
}
struct Session {
    scope: Scope,
    ready: bool,
    expires: Instant,
    caps: Capabilities,
    logging: bool,
    seen: BTreeSet<String>,
    subscribed: BTreeSet<String>,
}
#[derive(Clone)]
struct Peer {
    tenant: Scope,
    stdio: bool,
    modern: bool,
    session: String,
    policy: Policy,
    epoch: u64,
    log: bool,
    caps: Capabilities,
}
impl Peer {
    fn key(&self) -> Key {
        Key {
            key_id: self.tenant.key_id,
            run: self.tenant.run.clone(),
        }
    }
    fn ident(&self, id: &Value) -> String {
        json!([self.tenant, self.session, self.modern, id]).to_string()
    }
    fn authorized(&self, s: &State) -> bool {
        if !s.keys.lock().unwrap().is_live(self.tenant.key_id) {
            return false;
        }
        let hub = s.mcp.lock().unwrap();
        self.epoch == hub.epoch
            && (self.modern
                || hub.sessions.get(&self.session).is_some_and(|x| {
                    x.scope == self.tenant && x.ready && x.expires > Instant::now()
                }))
    }
}
struct Pending {
    binding: String,
    expires: Instant,
    channel: Option<oneshot::Sender<Value>>,
}
#[derive(Default)]
pub(super) struct Hub {
    epoch: u64,
    prompt_revision: u64,
    policy: Policy,
    sessions: BTreeMap<String, Session>,
    active: BTreeMap<String, (Arc<AtomicBool>, Option<String>)>,
    inputs: BTreeMap<String, Pending>,
    requests: u64,
    lost: u64,
    drop_next: bool,
    cut_next: bool,
    ledger: VecDeque<Value>,
}
impl Hub {
    pub(super) fn expire(&mut self) {
        let time = Instant::now();
        self.sessions.retain(|_, v| v.expires > time);
        self.inputs.retain(|_, v| v.expires > time)
    }
    fn view(&mut self) -> Value {
        self.expire();
        json!({"revision":self.prompt_revision,"prompt_revision":self.prompt_revision,"config":self.policy,"sessions":self.sessions.len(),"active":self.active.len(),
            "pending_input":self.inputs.len(),"requests":self.requests,"dropped":self.lost,"recent":self.ledger})
    }
    fn record(&mut self, method: &str, modern: bool) {
        self.requests += 1;
        if self.ledger.len() == 40 {
            self.ledger.pop_front();
        }
        let label = if rpc::known(method) {
            method
        } else {
            "unknown"
        };
        self.ledger.push_back(json!({"ordinal":self.requests,"method":label,"version":if modern{CURRENT}else{LEGACY}}));
    }
    fn configure(&mut self, p: Policy) -> Result<()> {
        p.validate()?;
        self.epoch += 1;
        self.prompt_revision += 1;
        self.policy = p;
        self.sessions.clear();
        self.inputs.clear();
        self.drop_next = false;
        self.cut_next = false;
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Templates {
        expected: u64,
        templates: BTreeMap<String, String>,
    },
    Configure {
        expected: u64,
        config: Policy,
    },
    Disable {
        expected: u64,
        version: String,
    },
    Example,
    DropNotification,
    PartialReply,
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    let mut hub = s.mcp.lock().unwrap();
    if method == "GET" {
        return json_reply(200, hub.view());
    }
    let Ok(op) = parse::<Operation>(body, Format::Json) else {
        return error(400, BAD.0);
    };
    match op {
        Operation::Example => return json_reply(200, example()),
        Operation::Templates {
            expected,
            templates,
        } => {
            if expected != hub.prompt_revision {
                return error(409, "mcp_conflict");
            }
            let mut config = hub.policy.clone();
            config.templates = templates;
            if config.validate().is_err() {
                return error(400, BAD.0);
            }
            hub.policy = config;
            hub.prompt_revision += 1;
        }
        Operation::DropNotification => hub.drop_next = true,
        Operation::PartialReply => hub.cut_next = true,
        Operation::Configure { expected, .. } | Operation::Disable { expected, .. } => {
            if expected != hub.prompt_revision {
                return error(409, "mcp_conflict");
            }
            let config = match op {
                Operation::Configure { config, .. } => config,
                Operation::Disable { version, .. } if hub.policy.enabled(&version) => {
                    let mut policy = hub.policy.clone();
                    policy.versions.retain(|v| *v != version);
                    policy
                }
                _ => return error(400, BAD.0),
            };
            if let Err(e) = hub.configure(config) {
                return error(400, e.0);
            }
        }
    }
    json_reply(200, hub.view())
}
fn example() -> Value {
    serde_json::from_str(include_str!("../../../../../examples/mcp.json"))
        .expect("checked MCP example")
}
enum Packet {
    Json(Value),
    Cut,
}
type Channel = mpsc::Sender<Packet>;
enum Content {
    Empty,
    One(Value),
    Events(mpsc::Receiver<Packet>),
}
struct Answer {
    status: u16,
    session: Option<String>,
    content: Content,
}
impl Answer {
    fn empty(status: u16) -> Self {
        Self {
            status,
            session: None,
            content: Content::Empty,
        }
    }
    fn one(v: Value) -> Self {
        Self {
            status: 200,
            session: None,
            content: Content::One(v),
        }
    }
    fn code(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
    fn stream() -> (Channel, Self) {
        let (tx, rx) = mpsc::channel(12);
        (
            tx,
            Self {
                status: 200,
                session: None,
                content: Content::Events(rx),
            },
        )
    }
}
fn failure(id: &Value, code: i64, msg: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":msg}})
}
fn problem(id: &Value, code: i64, msg: &str) -> Answer {
    Answer::one(failure(id, code, msg))
}
fn success(id: &Value, mut result: Value, modern: bool) -> Value {
    if modern {
        if result.get("resultType").is_none() {
            result["resultType"] = "complete".into();
        }
        result["_meta"][INFO] = INFO_VALUE();
    }
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn valid_id(v: &Value) -> bool {
    v.as_i64()
        .is_some_and(|n| n.unsigned_abs() <= 9007199254740991)
        || v.as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 96 && !mock_core::pack::sensitive(s))
}
fn notify(method: &str, payload: Value) -> Value {
    json!({"jsonrpc":"2.0","method":method,"params":payload})
}
fn log_enabled(v: &Value) -> bool {
    matches!(v.as_str(), Some("debug" | "info"))
}
fn message() -> Value {
    notify(
        "notifications/message",
        json!({"level":"info","logger":"mock","data":"Synthetic tool request accepted"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_specific_envelopes() {
        let id = json!(0);
        let v = success(&id, json!({"x":1}), true);
        assert_eq!(v["result"]["resultType"], "complete");
        assert_eq!(v["result"]["_meta"][INFO]["name"], "antigem-mock");
        let v = success(&id, json!({"resultType":"input_required"}), true);
        assert_eq!(v["result"]["resultType"], "input_required");
        let v = success(&id, json!({"x":1}), false);
        assert_eq!(v, json!({"jsonrpc":"2.0","id":0,"result":{"x":1}}));
        for bad in [
            json!(null),
            json!(1.2),
            json!(""),
            json!("SECRET_SENTINEL"),
            json!("mock-mcp-token"),
            json!(9007199254740992u64),
        ] {
            assert!(!valid_id(&bad))
        }
    }
    #[test]
    fn policy_is_atomic_and_telemetry_is_bounded() {
        let mut hub = Hub::default();
        let actor = Scope {
            key_id: 1,
            run: "demo".into(),
            actor: "developer".into(),
        };
        assert!(!hub.policy.accepts(&actor));
        hub.configure(serde_json::from_value(example()).unwrap())
            .unwrap();
        assert!(hub.policy.accepts(&actor));
        let mut config = hub.policy.clone();
        config.versions.push(CURRENT.into());
        assert!(hub.configure(config).is_err());
        assert_eq!(hub.epoch, 1);
        for _ in 0..80 {
            hub.record("PRIVATE_MARKER", true)
        }
        let v = hub.view();
        assert_eq!(v["recent"].as_array().unwrap().len(), 40);
        assert_eq!(v["recent"][0]["ordinal"], 41);
        assert!(!v.to_string().contains("PRIVATE_MARKER"));
    }
    #[test]
    fn virtual_paths_are_scoped_and_escaped() {
        assert_eq!(
            methods::uri("src/é a?#%.txt"),
            "mock://project/src/%C3%A9%20a%3F%23%25.txt"
        );
    }
}
