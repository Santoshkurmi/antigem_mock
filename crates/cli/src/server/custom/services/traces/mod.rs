//! Explicit, expiring capture of bounded synthetic examples. Raw traffic is
//! never journaled. A completed producer is distinct from client receipt.
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
mod compare;
mod control;
mod infer;
mod observe;
pub(in crate::server) use control::manage;
pub(super) use observe::Incoming;
pub(in crate::server) use observe::{Stamp, observe};
const ACCESS: Diagnostic = Diagnostic("trace_denied");
const STALE: Diagnostic = Diagnostic("trace_changed");
const INVALID: Diagnostic = Diagnostic("trace_invalid");
const INCOMPLETE: Diagnostic = Diagnostic("trace_incomplete");
const LIMIT: Diagnostic = Diagnostic("trace_limit");
const MISS: Diagnostic = Diagnostic("trace_missing");
const MAX: usize = 48;
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Policy {
    service: String,
    run: String,
    actor: String,
    key_id: u64,
    synthetic: bool,
    routes: BTreeSet<String>,
    request: BTreeSet<String>,
    response: BTreeSet<String>,
    #[serde(default)]
    query: BTreeSet<String>,
    #[serde(default)]
    headers: BTreeSet<String>,
    limit: usize,
    ttl_ms: u64,
}
fn field(v: &str) -> bool {
    safe(v) && scripts::permitted(v) && !matches!(v, "auth" | "key" | "session" | "passphrase")
}
fn http_service<'a>(plan: &'a Plan, name: &str) -> Result<&'a Service> {
    plan.lookup(name)
        .filter(|v| matches!(v, Service::Http { identity: None, .. }))
        .ok_or(ACCESS)
}
impl Policy {
    fn validate(&self, plan: &Plan, key: &Grant) -> Result<()> {
        if !self.synthetic
            || self.key_id != key.id
            || key.scopes != Some([Scope::Service].into())
            || key.models.is_some()
            || key.provider.is_some()
            || !field(&self.actor)
            || !field(&self.run)
            || !(1..=MAX).contains(&self.limit)
            || !(250..=300000).contains(&self.ttl_ms)
            || self.routes.is_empty()
            || self.routes.len() > 24
            || self.request.len() + self.response.len() + self.query.len() + self.headers.len() > 64
            || self
                .request
                .iter()
                .chain(&self.response)
                .chain(&self.query)
                .chain(&self.headers)
                .any(|k| !field(k))
            || self
                .headers
                .iter()
                .any(|v| !v.starts_with("x-fixture-") && v != "x-client-locale")
        {
            return Err(ACCESS);
        }
        let Service::Http {
            document, uploads, ..
        } = http_service(plan, &self.service)?
        else {
            return Err(ACCESS);
        };
        for route in &self.routes {
            let r = document
                .routes
                .iter()
                .find(|r| r.id == *route)
                .ok_or(INVALID)?;
            if Some(&r.auth) != key.hints.account.as_ref()
                || uploads.contains_key(route)
                || r.extension.is_some()
                || r.rule.is_some()
                || r.response.framing != super::super::Framing::Json
            {
                return Err(ACCESS);
            }
        }
        Ok(())
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: u64,
    project: String,
    revision: u64,
    service: String,
    route: String,
    contract: String,
    scope: String,
    account: String,
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    request: Option<Value>,
    observed: BTreeSet<String>,
    allowed: BTreeSet<String>,
    response: Value,
    masked_inputs: usize,
    masked_outputs: usize,
    status: u16,
    branch: Option<String>,
    codes: Vec<String>,
    timing: Value,
    elapsed_us: u64,
    complete: bool,
}
impl Record {
    fn summary(&self) -> Value {
        json!({"id":self.id,"revision":self.revision,"method":self.method,"service":self.service,"route":self.route,
            "status":self.status,"complete":self.complete,"elapsed_us":self.elapsed_us,"branch":self.branch,
            "codes":self.codes,"masked_inputs":self.masked_inputs,"masked_outputs":self.masked_outputs})
    }
    fn full(&self) -> Result<()> {
        if !self.complete {
            return Err(INCOMPLETE);
        }
        Ok(())
    }
}
struct Session {
    policy: Policy,
    revision: u64,
    until: Instant,
    remaining: usize,
}
struct Pending {
    policy: Policy,
    revision: u64,
    review: String,
    until: Instant,
}
struct Export {
    token: String,
    ids: Vec<u64>,
    cursor: usize,
}
#[derive(Default)]
struct History {
    epoch: u64,
    next: u64,
    rows: VecDeque<Record>,
    rejected: u64,
    evicted: u64,
    active: usize,
}
impl History {
    fn get(&self, project: &str, id: u64) -> Result<&Record> {
        self.rows
            .iter()
            .find(|v| v.project == project && v.id == id)
            .ok_or(MISS)
    }
}
#[derive(Default)]
pub(super) struct Desk {
    history: Arc<Mutex<History>>,
    pending: Option<Pending>,
    session: Option<Session>,
    export: Option<Export>,
}
impl Desk {
    pub fn stop(&mut self) {
        self.session = None;
        self.pending = None;
        self.export = None;
        let mut h = self.history.lock().unwrap();
        h.epoch += 1;
        h.active = 0;
    }
    pub fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        if self
            .session
            .as_ref()
            .is_some_and(|v| v.until <= Instant::now() || !live(v.policy.key_id))
        {
            self.stop()
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|v| v.until <= Instant::now() || !live(v.policy.key_id))
        {
            self.pending = None
        }
    }
    fn status(&self, project: &str, revision: u64) -> Value {
        let h = self.history.lock().unwrap();
        json!({"revision":revision,"active":h.active,"rejected":h.rejected,"evicted":h.evicted,
            "rows":h.rows.iter().rev().filter(|r|r.project==project).map(Record::summary).collect::<Vec<_>>(),
            "pending":self.pending.as_ref().map(|v|json!({"review":v.review,"policy":v.policy})),
            "session":self.session.as_ref().map(|v|json!({"policy":v.policy,"remaining":v.remaining,
                "remaining_ms":v.until.saturating_duration_since(Instant::now()).as_millis()}))})
    }
}
