//! Named capabilities with host-controlled implementations. A request can
//! select a registered name and supply typed data, never executable source.
use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
const UNSUPPORTED: Diagnostic = Diagnostic("action_unavailable");
const ISOLATION: Diagnostic = Diagnostic("action_isolation");
const INVALID: Diagnostic = Diagnostic("action_invalid");
const LIMIT: Diagnostic = Diagnostic("action_limit");
const TIMEOUT: Diagnostic = Diagnostic("action_timeout");
const CANCEL: Diagnostic = Diagnostic("action_cancelled");
const DENIED: Diagnostic = Diagnostic("action_denied");
const STALE: Diagnostic = Diagnostic("action_stale");
const PARSE: Diagnostic = Diagnostic("action_output");
const IO: Diagnostic = Diagnostic("action_io");
const UNCERTAIN: Diagnostic = Diagnostic("action_unknown");
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Launch {
    runtime: String,
    sha256: String,
    source: String,
    arguments: Vec<String>,
}
#[cfg(all(feature = "commands", target_os = "linux", target_arch = "x86_64"))]
mod worker;
pub fn worker() -> Result<()> {
    #[cfg(all(feature = "commands", target_os = "linux", target_arch = "x86_64"))]
    {
        worker::inside()
    }
    #[cfg(not(all(feature = "commands", target_os = "linux", target_arch = "x86_64")))]
    {
        Err(UNSUPPORTED)
    }
}

mod control;
mod log;
mod peers;
mod profile;
mod run;
pub(in crate::server) use control::{manage, route};
use profile::{Adapter, Profile};
use std::path::Path;
use tokio::sync::Notify;

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Subject {
    service: String,
    tenant: String,
    run: String,
    actor: String,
    key_id: u64,
}
impl Subject {
    fn valid(&self, plan: &Plan, grant: &Grant) -> Result<()> {
        if ![&self.service, &self.tenant, &self.actor, &self.run]
            .iter()
            .all(|v| safe(v))
            || plan.lookup(&self.service).is_none()
            || grant.id != self.key_id
            || grant.hints.account.as_ref() != Some(&self.tenant)
            || grant.scopes != Some([Scope::Service].into())
            || grant.provider.is_some()
            || grant.models.is_some()
        {
            return Err(DENIED);
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    name: String,
    mode: String,
    input: Value,
    branch: Option<String>,
    source: Option<String>,
}
impl Request {
    fn mode(&self) -> Result<&str> {
        if !safe(&self.id) || !safe(&self.name) {
            return Err(INVALID);
        }
        let choice = match (self.mode.as_str(), self.branch.as_deref()) {
            ("hybrid", Some(choice)) => choice,
            (choice, None) => choice,
            _ => return Err(INVALID),
        };
        if !matches!(choice, "fixture" | "manual" | "live" | "record" | "replay")
            || (choice == "replay") != self.source.is_some()
            || self
                .source
                .as_ref()
                .is_some_and(|k| k.len() != 64 || !safe(k))
        {
            return Err(INVALID);
        }
        Ok(choice)
    }
}
struct Invocation {
    scope: Subject,
    request: Request,
    spec: Arc<Profile>,
    revision: u64,
    receipt: String,
    cache: String,
    identity: String,
}
impl Invocation {
    fn authority(
        &self,
        via: &str,
        cases: &BTreeMap<(u64, String), (String, String)>,
    ) -> (String, String, String) {
        if via == "service"
            && self.scope.actor == "collection"
            && let Some((service, c)) = cases.get(&(self.scope.key_id, self.scope.run.clone()))
            && *service == self.scope.service
        {
            let binding = Subject {
                run: c.clone(),
                ..self.scope.clone()
            };
            let key = identifier(&self.spec.project, &binding, &self.request.id);
            let (_, identity) = identity(&binding, &self.spec, &self.request);
            return (key, identity, "collection".into());
        }
        (self.receipt.clone(), self.identity.clone(), via.into())
    }
    fn live(&self) -> bool {
        matches!(self.request.mode(), Ok("live" | "record"))
    }
    fn retain(&self) -> bool {
        matches!(self.request.mode(), Ok("fixture" | "record" | "replay"))
    }
    fn intent(&self, state: &str) -> Value {
        json!({"receipt":self.receipt,"project":self.spec.project,"name":self.spec.id,"scope":self.scope,
        "id":self.request.id,"mode":self.request.mode,"branch":self.request.branch,"state":state,
        "revision":self.revision,"profile":self.spec.digest(),"cache":self.cache,"identity":self.identity,"status":202,"effect":if self.live(){self.spec.effect.as_str()}else{"none"}})
    }
}
#[derive(Clone)]
pub(in crate::server) struct Lease {
    pub(super) until: Instant,
    pub(super) owner: std::sync::Weak<()>,
}
fn expired(lease: &Option<Lease>) -> bool {
    lease
        .as_ref()
        .is_some_and(|v| v.until <= Instant::now() || v.owner.upgrade().is_none())
}
struct Permit {
    lease: Option<Lease>,
    digest: String,
    identity: String,
    until: Instant,
    actor: String,
    request: Value,
    approved: bool,
}
struct Running {
    lease: Option<Lease>,
    key: u64,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    until: Instant,
}
impl Running {
    fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one()
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        self.stop()
    }
}
#[derive(Default)]
pub(in crate::server) struct Desk {
    fixed: BTreeMap<String, Arc<Profile>>,
    temporary: BTreeMap<String, Arc<Profile>>,
    pub(super) cases: BTreeMap<(u64, String), (String, String)>,
    pub(super) case_effects: BTreeMap<(u64, String), u32>,
    log: Option<log::Ledger>,
    disabled: bool,
    permits: BTreeMap<String, Permit>,
    running: BTreeMap<String, Running>,
    retained: VecDeque<(String, Value)>,
}
impl Desk {
    pub(super) fn load(&mut self, path: &Path, store: &data::Store) -> Result<()> {
        let doc: profile::Config =
            parse(&profile::read_private(path, 131072)?, Format::Json).map_err(|_| INVALID)?;
        if doc.schema != "antigem.actions/v1" || doc.actions.is_empty() || doc.actions.len() > 32 {
            return Err(INVALID);
        }
        for profile in doc.actions {
            profile.check(true)?;
            if profile.post_path.is_some()
                && self.fixed.values().any(|p| {
                    p.project == profile.project
                        && p.service == profile.service
                        && p.post_path == profile.post_path
                })
            {
                return Err(INVALID);
            }
            if self
                .fixed
                .insert(profile.id.clone(), Arc::new(profile))
                .is_some()
            {
                return Err(INVALID);
            }
        }
        self.log = Some(log::Ledger::open(Some(store))?);
        Ok(())
    }
    pub(in crate::server) fn check_ports(&self, data: u16, control: u16) -> Result<()> {
        if self.fixed.values().any(|p| {
            p.adapter
                .port()
                .is_some_and(|port| port == data || port == control)
        }) {
            return Err(DENIED);
        }
        Ok(())
    }
    pub(super) fn has_host_profiles(&self) -> bool {
        !self.fixed.is_empty()
    }
    pub(super) fn clear(&mut self) {
        for (id, active) in std::mem::take(&mut self.running) {
            active.stop();
            if let Some(store) = &self.log
                && let Ok(Some(mut v)) = store.get(&id)
            {
                v["state"] = json!("unknown");
                v["status"] = json!(409);
                v["error"] = json!("action_interrupted");
                if store.put(&v, false).is_err() {
                    self.disabled = true
                }
            }
        }
        self.temporary.clear();
        self.cases.clear();
        self.case_effects.clear();
        self.retained.clear();
        self.permits.clear();
    }
    pub(super) fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        self.permits
            .retain(|_, v| v.until > Instant::now() && !expired(&v.lease));
        for item in self.running.values() {
            if !live(item.key) || item.until <= Instant::now() || expired(&item.lease) {
                item.stop()
            }
        }
    }
    fn get(&self, name: &str) -> Result<&Arc<Profile>> {
        self.fixed
            .get(name)
            .or_else(|| self.temporary.get(name))
            .ok_or(DENIED)
    }
    fn prepare(
        &self,
        plan: &Plan,
        revision: u64,
        scope: Subject,
        request: Request,
        grant: &Grant,
    ) -> Result<Invocation> {
        scope.valid(plan, grant)?;
        let spec = self.get(&request.name)?.clone();
        if spec.service != scope.service
            || spec.project != plan.source.id
            || spec.tenant != scope.tenant
        {
            return Err(DENIED);
        }
        let mode = request.mode()?;
        if matches!(mode, "live" | "record") {
            if self.disabled
                || matches!(spec.adapter, Adapter::Fixture | Adapter::Manual)
                || mode == "record" && !spec.retain
            {
                return Err(DENIED);
            }
            if !spec.adapter.supported() {
                return Err(UNSUPPORTED);
            }
        }
        if mode == "fixture" && spec.fixture.is_none()
            || mode == "manual" && !matches!(spec.adapter, Adapter::Manual)
        {
            return Err(DENIED);
        }
        spec.check_input(&request.input)?;
        let receipt = identifier(&spec.project, &scope, &request.id);
        let (cache, identity) = identity(&scope, &spec, &request);
        Ok(Invocation {
            scope,
            spec,
            request,
            revision,
            receipt,
            cache,
            identity,
        })
    }
    fn review(&mut self, job: Invocation, actor: &str, lease: Option<Lease>) -> Result<Value> {
        if !job.live()
            || self
                .log
                .as_ref()
                .ok_or(DENIED)?
                .get(&job.receipt)?
                .is_some()
        {
            return Err(STALE);
        }
        if self.permits.len() >= 32 && !self.permits.contains_key(&job.receipt) {
            return Err(LIMIT);
        }
        if self.permits.get(&job.receipt).is_some_and(|p| p.approved) {
            return Err(STALE);
        }
        let nonce = crate::server::auth::random_id("review-")?;
        let identity = job.identity.clone();
        let digest = hash(
            json!([nonce, identity, actor, job.revision])
                .to_string()
                .as_bytes(),
        );
        let request = json!({"scope":job.scope,"request":job.request,"configuration":job.spec.detail(&job.request.input)?});
        let until = Instant::now() + Duration::from_millis(job.spec.ttl_ms);
        self.permits.insert(
            job.receipt.clone(),
            Permit {
                until: lease.as_ref().map_or(until, |v| v.until.min(until)),
                lease,
                identity,
                actor: actor.into(),
                digest: digest.clone(),
                request,
                approved: false,
            },
        );
        Ok(
            json!({"receipt":job.receipt,"review":digest,"approval_required":true,"via":actor,"profile":job.spec.summary()}),
        )
    }
    fn status(&self, project: &str, owner: bool) -> Result<Value> {
        let items = self
            .fixed
            .values()
            .chain(self.temporary.values())
            .filter(|v| v.project == project)
            .map(|v| v.summary())
            .collect::<Vec<_>>();
        let mut permits = vec![];
        for (id, p) in &self.permits {
            let mut info = json!({"receipt":id,"review":p.digest,"approved":p.approved,"via":p.actor,
                "remaining_ms":p.until.saturating_duration_since(Instant::now()).as_millis()});
            if owner {
                info["details"] = p.request.clone()
            }
            permits.push(info)
        }
        let recent = self
            .log
            .as_ref()
            .map(|log| log.recent(project))
            .transpose()?
            .unwrap_or_default();
        Ok(
            json!({"profiles":items,"disabled":self.disabled,"approvals":permits,"receipts":recent,"running":self.running.keys().collect::<Vec<_>>()}),
        )
    }
    fn result(&self, project: &str, receipt: &str) -> Result<Value> {
        let mut item = self
            .log
            .as_ref()
            .ok_or(STALE)?
            .get(receipt)?
            .filter(|v| v["project"] == project)
            .ok_or(STALE)?;
        if let Some((_, output)) = self.retained.iter().find(|(id, _)| id == receipt) {
            item["result"] = output.clone()
        }
        Ok(item)
    }
}
fn identity(scope: &Subject, spec: &Profile, request: &Request) -> (String, String) {
    let cache = hash(
        json!([scope, spec.digest(), request.input])
            .to_string()
            .as_bytes(),
    );
    let identity = hash(json!([cache, request]).to_string().as_bytes());
    (cache, identity)
}
fn identifier(project: &str, scope: &Subject, id: &str) -> String {
    hash(
        json!(["antigem.receipt/v1", project, scope, id])
            .to_string()
            .as_bytes(),
    )
}
