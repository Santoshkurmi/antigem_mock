//! Socket.IO protocol 5 over Engine.IO 4. Independent from the raw WebSocket
//! and provider protocols. All listeners use the existing authenticated data port.
use super::*;
use crate::server::auth::{self, Channel, random_id};
use futures_util::{SinkExt, StreamExt};
use mock_core::validation::Schema;
use std::time::{Duration, Instant};
use tokio::{sync::Notify, time::timeout};
use tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};
mod control;
mod hub;
mod transport;
mod wire;
pub(in crate::server) use control::manage;
pub(super) use control::workflow;
pub(super) use hub::Hub;
pub(in crate::server) use transport::{matches, open, poll};
use wire::{Frame, Kind, Packet};

const INVALID: Diagnostic = Diagnostic("invalid_socket_io");
const DENIED: Diagnostic = Diagnostic("socket_io_denied");
const BAD_PACKET: Diagnostic = Diagnostic("socket_io_packet");
const GONE: Diagnostic = Diagnostic("socket_io_session");
const STALE: Diagnostic = Diagnostic("socket_io_revision");
const BUSY: Diagnostic = Diagnostic("socket_io_capacity");
const VERSION: Diagnostic = Diagnostic("socket_io_version");
const TIMEOUT: Diagnostic = Diagnostic("socket_io_timeout");
const MAX_PAYLOAD: usize = 65536;
const MAX_TEXT: usize = 8192;
const MAX_BINARY: usize = 8192;
fn ping() -> u64 {
    5000
}
fn deadline() -> u64 {
    3000
}
fn lifetime() -> u64 {
    15000
}
fn replay() -> usize {
    12
}
fn capacity() -> usize {
    32
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    schema: String,
    auth: String,
    namespaces: Vec<Space>,
    #[serde(default = "ping")]
    heartbeat_ms: u64,
    #[serde(default = "deadline")]
    timeout_ms: u64,
    #[serde(default = "lifetime")]
    recovery_ms: u64,
    #[serde(default = "replay")]
    replay: usize,
    #[serde(default = "capacity")]
    capacity: usize,
    #[serde(default)]
    workflows: Vec<Link>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Space {
    id: String,
    role: String,
    rooms: BTreeSet<String>,
    events: Vec<Event>,
}
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Join,
    Leave,
    Echo,
    Reply,
    Room,
    Broadcast,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    name: String,
    action: Mode,
    output: Option<String>,
    body: Option<Value>,
    schema: Option<Value>,
    #[serde(default)]
    binary: bool,
    #[serde(default)]
    exclude_sender: bool,
    #[serde(default)]
    hold_ack: bool,
    #[serde(default)]
    deduplicate: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    service: String,
    event: String,
    namespace: String,
    room: String,
    output: String,
    schema: Value,
}
struct Rule {
    event: Event,
    contract: Option<Schema>,
}
struct ChannelSpec {
    role: String,
    rooms: BTreeSet<String>,
    rules: BTreeMap<String, Rule>,
}
pub(super) struct Profile {
    auth: String,
    spaces: BTreeMap<String, ChannelSpec>,
    links: Vec<(Link, Schema)>,
    beat: Duration,
    timeout: Duration,
    recovery: Duration,
    replay: usize,
    capacity: usize,
}
fn event_name(s: &str) -> bool {
    safe(s)
        && !matches!(
            s,
            "connect"
                | "connect_error"
                | "disconnect"
                | "disconnecting"
                | "removeListener"
                | "newListener"
                | "ready"
        )
}
fn payload(data: &Value) -> Result<()> {
    if data.to_string().len() > MAX_TEXT
        || files::screen(data).is_err()
        || scripts::screen(data).is_err()
    {
        return Err(BAD_PACKET);
    }
    Ok(())
}
impl Profile {
    pub fn compile(config: &Value) -> Result<Self> {
        files::screen(config)?;
        let spec: Spec = serde_json::from_value(config.clone()).map_err(|_| INVALID)?;
        if spec.schema != "antigem.socket-io/v1"
            || !safe(&spec.auth)
            || !(1..=8).contains(&spec.namespaces.len())
            || !(100..=60000).contains(&spec.heartbeat_ms)
            || !(100..=60000).contains(&spec.timeout_ms)
            || spec.recovery_ms > 120000
            || !(1..=24).contains(&spec.replay)
            || !(4..=64).contains(&spec.capacity)
            || spec.workflows.len() > 8
        {
            return Err(INVALID);
        }
        let mut spaces = BTreeMap::new();
        for space in spec.namespaces {
            if !safe(&space.id)
                || !safe(&space.role)
                || space.rooms.len() > 16
                || space.rooms.iter().any(|s| !safe(s))
                || space.events.len() > 32
                || spaces.contains_key(&space.id)
            {
                return Err(INVALID);
            }
            let mut rules = BTreeMap::new();
            for e in space.events {
                let fanout = matches!(e.action, Mode::Room | Mode::Broadcast);
                if !event_name(&e.name)
                    || rules.contains_key(&e.name)
                    || e.output.as_deref().is_some_and(|v| !event_name(v))
                    || fanout != e.output.is_some()
                    || e.body.is_some() != (e.action == Mode::Reply)
                    || e.binary && e.action != Mode::Echo
                    || e.exclude_sender && !fanout
                    || e.deduplicate && !fanout
                    || e.hold_ack && !e.deduplicate
                {
                    return Err(INVALID);
                }
                if let Some(body) = &e.body {
                    payload(body)?
                }
                let contract = e.schema.as_ref().map(Schema::compile).transpose()?;
                rules.insert(e.name.clone(), Rule { event: e, contract });
            }
            spaces.insert(
                space.id,
                ChannelSpec {
                    role: space.role,
                    rooms: space.rooms,
                    rules,
                },
            );
        }
        let mut links = vec![];
        for link in spec.workflows {
            if !safe(&link.service)
                || !safe(&link.event)
                || !event_name(&link.output)
                || spaces
                    .get(&link.namespace)
                    .is_none_or(|n| !n.rooms.contains(&link.room))
            {
                return Err(INVALID);
            }
            let contract = Schema::compile(&link.schema)?;
            links.push((link, contract));
        }
        Ok(Self {
            auth: spec.auth,
            spaces,
            links,
            beat: Duration::from_millis(spec.heartbeat_ms),
            timeout: Duration::from_millis(spec.timeout_ms),
            recovery: Duration::from_millis(spec.recovery_ms),
            replay: spec.replay,
            capacity: spec.capacity,
        })
    }
    pub fn validate_links(&self, plan: &Plan) -> Result<()> {
        for (link, _) in &self.links {
            if !matches!(
                plan.lookup(&link.service),
                Some(Service::Http { identity: None, .. })
            ) || !plan
                .models
                .get(&link.service)
                .and_then(|m| m.program.as_ref())
                .is_some_and(|p| p.emits(&link.event))
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}
#[derive(Clone)]
pub(super) struct Commit {
    pub service: String,
    pub run: String,
    pub events: Vec<Value>,
    pub revision: u64,
}
fn reject(e: Diagnostic) -> Reply {
    error(
        match e {
            Diagnostic("invalid_credentials") => 401,
            DENIED => 403,
            GONE => 404,
            STALE => 409,
            TIMEOUT => 408,
            BUSY => 429,
            _ => 400,
        },
        e.0,
    )
}
