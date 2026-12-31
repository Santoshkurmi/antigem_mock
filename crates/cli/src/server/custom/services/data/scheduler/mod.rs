//! Durable synthetic work and a transaction-bound local webhook outbox.
//! Ticking performs no network I/O. A separate host grant is required per delivery.
use super::*;
mod control;
mod queue;
mod stream;
pub(in crate::server::custom::services) use control::Active;
pub(in crate::server) use control::manage;
pub(in crate::server) use stream::route;

const INVALID: Diagnostic = Diagnostic("job_invalid");
const MISSING: Diagnostic = Diagnostic("job_missing");
const DUPLICATE: Diagnostic = Diagnostic("job_conflict");
const STALE: Diagnostic = Diagnostic("job_stale");
const FORBIDDEN: Diagnostic = Diagnostic("job_scope");
const CAPACITY: Diagnostic = Diagnostic("job_cap");
const DEADLINE: Diagnostic = Diagnostic("job_expired");
const INACTIVE: Diagnostic = Diagnostic("job_drained");
const MAX: usize = 96;

fn deadline() -> u64 {
    3600000
}
fn attempts() -> u8 {
    3
}
fn backoff() -> u64 {
    1000
}
fn once() -> u8 {
    1
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Timing {
    pub delay_ms: u64,
    pub duration_ms: u64,
    pub deadline_ms: u64,
    pub attempts: u8,
    pub backoff_ms: u64,
    pub fail_first: u8,
    pub every_ms: u64,
    pub repetitions: u8,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            delay_ms: 0,
            duration_ms: 0,
            deadline_ms: deadline(),
            attempts: attempts(),
            backoff_ms: backoff(),
            fail_first: 0,
            every_ms: 0,
            repetitions: once(),
        }
    }
}
impl Timing {
    fn validate(&self) -> Result<()> {
        if self.delay_ms > 86400000
            || self.duration_ms > 3600000
            || self.deadline_ms <= self.delay_ms
            || self.deadline_ms > 604800000
            || !(1..=6).contains(&self.attempts)
            || !(10..=3600000).contains(&self.backoff_ms)
            || self.fail_first > 6
            || !(1..=24).contains(&self.repetitions)
            || self.repetitions > 1 && !(10..=86400000).contains(&self.every_ms)
            || self.repetitions == 1 && self.every_ms != 0
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: String,
    tenant: String,
    callback_account: String,
    events: BTreeMap<String, Rule>,
    inbox: BTreeMap<String, Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    task: String,
    contract: Value,
    #[serde(default)]
    timing: Timing,
}
pub(in crate::server::custom::services) struct Rules {
    pub tenant: String,
    pub callback_account: String,
    pub digest: String,
    events: BTreeMap<String, (Rule, Schema)>,
    inbox: BTreeMap<String, Schema>,
}
impl Rules {
    pub(super) fn uploads(&self) -> bool {
        self.events.contains_key("upload_attached")
    }
    pub(in crate::server::custom::services) fn compile(
        raw: &Value,
        project: &str,
        service: &str,
    ) -> Result<Self> {
        let p: Policy = serde_json::from_value(raw.clone()).map_err(|_| INVALID)?;
        if p.schema != "antigem.jobs/v1"
            || !safe(&p.tenant)
            || !safe(&p.callback_account)
            || p.tenant == p.callback_account
            || p.events.len() > 16
            || p.inbox.len() > 16
        {
            return Err(INVALID);
        }
        let mut events = BTreeMap::new();
        for (name, r) in p.events {
            if !safe(&name) || !safe(&r.task) {
                return Err(INVALID);
            }
            r.timing.validate()?;
            let schema = Schema::compile(&r.contract)?;
            events.insert(name, (r, schema));
        }
        let mut inbox = BTreeMap::new();
        for (name, v) in p.inbox {
            if !safe(&name) {
                return Err(INVALID);
            }
            inbox.insert(name, Schema::compile(&v)?);
        }
        Ok(Self {
            tenant: p.tenant,
            callback_account: p.callback_account,
            events,
            inbox,
            digest: hash(json!([project, service, raw]).to_string().as_bytes()),
        })
    }
}
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(in crate::server::custom::services) struct ScopeId {
    pub service: String,
    pub tenant: String,
    pub run: String,
}
impl ScopeId {
    pub fn check(&self, rules: &Rules) -> Result<()> {
        if !safe(&self.service) || self.tenant != rules.tenant || !safe(&self.run) {
            return Err(FORBIDDEN);
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Delivery {
    id: String,
    subscription: String,
    target: String,
    event: String,
    data: Value,
    #[serde(default)]
    attempt: u64,
    #[serde(default)]
    transport: Option<u64>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Job {
    kind: String,
    state: String,
    revision: u64,
    created: u64,
    due: u64,
    deadline: u64,
    timing: Timing,
    depends: Vec<String>,
    attempt: u8,
    total: u32,
    completed: u8,
    skipped: u8,
    work: u64,
    explanation: String,
    delivery: Option<Delivery>,
    event: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Subscription {
    event: String,
    target: String,
    expires: u64,
    enabled: bool,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Received {
    sequence: u64,
    digest: String,
    value: Value,
}
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(deny_unknown_fields)]
struct Stream {
    position: u64,
    seen: BTreeMap<String, Received>,
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub(in crate::server::custom::services) struct Queue {
    policy: String,
    version: u64,
    serial: u64,
    drained: bool,
    cursor: u64,
    items: BTreeMap<String, Job>,
    subscriptions: BTreeMap<String, Subscription>,
    inbound: BTreeMap<String, Stream>,
    #[serde(default)]
    uploads: BTreeMap<String, String>,
    history: VecDeque<Value>,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Task {
    Enqueue {
        id: String,
        kind: String,
        #[serde(default)]
        timing: Timing,
        #[serde(default)]
        depends: Vec<String>,
    },
    Subscribe {
        id: String,
        event: String,
        target: String,
        ttl_ms: u64,
    },
    Unsubscribe {
        id: String,
    },
    Retry {
        id: String,
    },
    Cancel {
        id: String,
    },
    Compensate {
        id: String,
    },
    Reconcile {
        id: String,
        outcome: String,
    },
    Drain {},
    Resume {},
    Tick {},
    Prune {
        id: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Callback {
    pub id: String,
    pub sequence: u64,
    pub data: Value,
}
pub(super) enum Action {
    Poll,
    Change {
        version: u64,
        task: Task,
    },
    Receive {
        topic: String,
        callback: Callback,
    },
    Dispatch {
        version: u64,
        id: String,
    },
    Finish {
        id: String,
        attempt: u64,
        transport: Option<u64>,
        state: &'static str,
    },
    Replay {
        id: String,
    },
}
pub(super) fn failure(e: Diagnostic) -> Reply {
    error(
        match e {
            FORBIDDEN | DENIED => 403,
            MISSING | EMPTY | MISS => 404,
            DUPLICATE | CONFLICT | STALE | INACTIVE | DEADLINE | STALE_PROJECT => 409,
            CAPACITY | LIMIT => 413,
            CONSTRAINT => 422,
            STORE => 503,
            _ => 400,
        },
        e.0,
    )
}
