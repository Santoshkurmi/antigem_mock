//! Offline tool peer with discovery, scoped consent, time-based delivery and
//! independent receipts. No command can access a host, file or network.
mod inventory;
mod invocation;
use crate::{Diagnostic, Result};
pub use inventory::{Class, Definition, Inventory, Owner};
use invocation::{Job, Stage};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_tool_contract");
const LIMIT: Diagnostic = Diagnostic("tool_limit");
const CONFLICT: Diagnostic = Diagnostic("tool_state_conflict");
const GONE: Diagnostic = Diagnostic("unknown_tool_call");
const STALE: Diagnostic = Diagnostic("stale_tool_revision");
const EXPIRED: Diagnostic = Diagnostic("expired_offer");

fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}
fn valid(value: &str) -> bool {
    crate::session::name(value) && !crate::pack::sensitive(value)
}
fn timeout() -> u64 {
    30000
}
fn lifetime() -> u64 {
    60000
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub key_id: u64,
    pub run: String,
    pub actor: String,
}
impl Scope {
    pub fn check(&self) -> Result<()> {
        if self.key_id == 0 || !valid(&self.run) || !valid(&self.actor) {
            Err(Diagnostic("tool_scope_required"))
        } else {
            Ok(())
        }
    }
    pub fn target(&self, id: &str) -> Target {
        Target {
            scope: self.clone(),
            call_id: id.into(),
        }
    }
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub scope: Scope,
    pub call_id: String,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub offer: u64,
    pub revision: u64,
    pub turn: u64,
    pub call_id: String,
    pub tool: String,
    pub arguments: Value,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
}
struct Offer {
    scope: Scope,
    until: u64,
    catalog: u64,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Discover {
        #[serde(default = "lifetime")]
        ttl_ms: u64,
    },
    Propose {
        request: Proposal,
    },
    Invoke {
        call_id: String,
    },
    Poll {
        call_id: String,
    },
    Cancel {
        call_id: String,
    },
    Return {
        call_id: String,
        result_id: Option<String>,
        content: Value,
    },
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Install {
        expected: u64,
        inventory: Inventory,
    },
    Disable {
        expected: u64,
        name: String,
    },
    Inspect {
        target: Target,
    },
    Decide {
        target: Target,
        binding: String,
        allow: bool,
    },
    Reconcile {
        target: Target,
        binding: String,
    },
    Source,
    Example,
}
#[derive(Default)]
pub struct Registry {
    inventory: Option<Inventory>,
    offers: BTreeMap<u64, Offer>,
    jobs: BTreeMap<Target, Job>,
    next_offer: u64,
    versions: BTreeMap<String, (u64, String)>,
}
impl Registry {
    pub fn revision(&self) -> u64 {
        self.inventory.as_ref().map_or(0, |v| v.revision)
    }
    pub fn inventory(&self) -> Result<&Inventory> {
        self.inventory
            .as_ref()
            .ok_or(Diagnostic("tools_not_configured"))
    }
    pub fn overview(&mut self, now: u64) -> Value {
        self.advance(now);
        let list:Vec<_>=self.inventory.iter().flat_map(|inv|inv.tools.iter()).map(|v|json!({"name":v.name,
            "revision":v.revision,"class":v.class,"enabled":v.enabled,"owner":v.owner,"approval":v.needs_approval()})).collect();
        json!({"revision":self.revision(),"tools":list,"offers":self.offers.len(),
            "calls":self.jobs.values().map(Job::summary).collect::<Vec<_>>(),"now_ms":now})
    }
    fn install(&mut self, inventory: Inventory, expected: u64, now: u64) -> Result<()> {
        if self.revision() != expected || inventory.revision != expected + 1 {
            return Err(STALE);
        }
        inventory.validate()?;
        let mut versions = self.versions.clone();
        for d in &inventory.tools {
            let mut v = json!(d);
            v["enabled"] = Value::Null;
            let hash = digest(&v);
            if versions
                .get(&d.name)
                .is_some_and(|(r, h)| *r > d.revision || *r == d.revision && *h != hash)
            {
                return Err(STALE);
            }
            versions.insert(d.name.clone(), (d.revision, hash));
        }
        if versions.len() > 512 {
            return Err(LIMIT);
        }
        self.advance(now);
        for job in self.jobs.values_mut().filter(|v| v.active()) {
            job.stop(Stage::Disabled, now)?;
        }
        self.offers.clear();
        self.versions = versions;
        self.inventory = Some(inventory);
        Ok(())
    }
    pub fn control(&mut self, op: Control, now: u64) -> Result<Value> {
        self.advance(now);
        match op {
            Control::Example => {
                return crate::decode(
                    include_bytes!("../../../../examples/toolbox.json"),
                    crate::Format::Json,
                );
            }
            Control::Source => return Ok(json!(self.inventory()?)),
            Control::Install {
                inventory,
                expected,
            } => self.install(inventory, expected, now)?,
            Control::Disable { expected, name } => {
                if expected != self.revision() || expected >= 1_000_000 {
                    return Err(STALE);
                }
                let catalog = self.inventory.as_mut().ok_or(BAD)?;
                let tool = catalog
                    .tools
                    .iter_mut()
                    .find(|d| d.name == name && d.enabled)
                    .ok_or(BAD)?;
                tool.enabled = false;
                catalog.revision += 1;
                self.offers.clear();
                for job in self
                    .jobs
                    .values_mut()
                    .filter(|j| j.name == name && j.active())
                {
                    job.stop(Stage::Disabled, now)?
                }
            }
            Control::Inspect { target } => {
                return self.jobs.get(&target).map(|j| j.detail(true)).ok_or(GONE);
            }
            Control::Decide {
                ref target,
                ref binding,
                ..
            }
            | Control::Reconcile {
                ref target,
                ref binding,
            } => {
                let job = self.jobs.get_mut(target).ok_or(GONE)?;
                if &job.binding != binding {
                    return Err(Diagnostic("binding_mismatch"));
                }
                if let Control::Decide { allow, .. } = op {
                    job.decide(allow, now)?
                } else {
                    job.reconcile(now)?
                }
                return Ok(job.detail(true));
            }
        }
        Ok(self.overview(now))
    }
    pub fn revoke(&mut self, key: u64, now: u64) {
        self.offers.retain(|_, v| v.scope.key_id != key);
        for v in self
            .jobs
            .values_mut()
            .filter(|v| v.target.scope.key_id == key && v.active())
        {
            let _ = v.stop(Stage::Revoked, now);
        }
    }
    pub fn live_keys(&self) -> BTreeSet<u64> {
        self.offers
            .values()
            .map(|v| v.scope.key_id)
            .chain(
                self.jobs
                    .values()
                    .filter(|v| v.active())
                    .map(|v| v.target.scope.key_id),
            )
            .collect()
    }
    pub fn advance(&mut self, now: u64) {
        self.offers.retain(|_, v| v.until > now);
        for j in self.jobs.values_mut().filter(|j| j.active()) {
            j.advance(
                self.inventory
                    .as_ref()
                    .and_then(|v| v.get(&j.target.scope, &j.name).ok()),
                now,
            )
        }
    }
    fn discover(&mut self, scope: &Scope, ttl: u64, now: u64) -> Result<Value> {
        if !(1..=300000).contains(&ttl) || self.offers.len() >= 512 {
            return Err(LIMIT);
        }
        let tools: Vec<_> = self
            .inventory()?
            .tools
            .iter()
            .filter(|v| v.offered(scope))
            .map(Definition::public)
            .collect();
        let until = now.checked_add(ttl).ok_or(LIMIT)?;
        self.next_offer = self.next_offer.checked_add(1).ok_or(LIMIT)?;
        self.offers.insert(
            self.next_offer,
            Offer {
                scope: scope.clone(),
                until,
                catalog: self.revision(),
            },
        );
        Ok(
            json!({"offer":self.next_offer,"catalog":self.revision(),"expires_ms":until,"tools":tools}),
        )
    }
    fn offer(&self, scope: &Scope, id: u64, now: u64) -> Result<&Offer> {
        self.offers
            .get(&id)
            .filter(|o| o.until > now && o.scope == *scope && o.catalog == self.revision())
            .ok_or(EXPIRED)
    }
    fn prepare(
        &self,
        scope: &Scope,
        requests: Vec<Proposal>,
        provider: Option<u64>,
        now: u64,
    ) -> Result<Vec<Job>> {
        scope.check()?;
        if requests.is_empty() || requests.len() > 32 || self.jobs.len() + requests.len() > 512 {
            return Err(LIMIT);
        }
        let mut ids = BTreeSet::new();
        let mut jobs = vec![];
        for request in requests {
            let offer = self.offer(scope, request.offer, now)?;
            if !ids.insert(request.call_id.clone())
                || self.jobs.contains_key(&scope.target(&request.call_id))
            {
                return Err(CONFLICT);
            }
            let d = self.inventory()?.get(scope, &request.tool)?;
            jobs.push(Job::new(
                d,
                scope,
                request,
                now,
                offer,
                provider,
                (self.jobs.len() + jobs.len() + 1) as u64,
            )?);
        }
        Ok(jobs)
    }
    fn register(&mut self, jobs: Vec<Job>) {
        for job in jobs {
            self.jobs.insert(job.target.clone(), job);
        }
    }
    /// Validate again at completion. A partial model message cannot create a job.
    pub fn provider(
        &mut self,
        scope: &Scope,
        requests: Vec<Proposal>,
        request_id: u64,
        now: u64,
        commit: bool,
    ) -> Result<()> {
        let jobs = self.prepare(scope, requests, Some(request_id), now)?;
        if commit {
            self.register(jobs)
        }
        Ok(())
    }
    pub fn submit_results(
        &mut self,
        scope: &Scope,
        results: &[(String, Value, bool)],
        now: u64,
        commit: bool,
    ) -> Result<()> {
        let mut checked = BTreeMap::new();
        for (id, value, failed) in results {
            let target = scope.target(id);
            let job = self
                .jobs
                .get(&target)
                .filter(|j| j.provider_request.is_some())
                .ok_or(GONE)?;
            if job.owner != Owner::Client && *failed != (job.stage == Stage::Failed) {
                return Err(Diagnostic("receipt_mismatch"));
            }
            let result_id = (job.owner != Owner::Client).then_some(job.result_id.as_str());
            let hash = job.check_return(result_id, value)?;
            if checked.insert(target, hash).is_some() {
                return Err(CONFLICT);
            }
        }
        if commit {
            for (target, hash) in checked {
                self.jobs
                    .get_mut(&target)
                    .expect("checked")
                    .record_return(hash, now)
            }
        }
        Ok(())
    }
    pub fn act(&mut self, scope: &Scope, op: Command, now: u64) -> Result<Value> {
        scope.check()?;
        self.advance(now);
        let id = match &op {
            Command::Discover { ttl_ms } => return self.discover(scope, *ttl_ms, now),
            Command::Propose { request } => {
                let key = scope.target(&request.call_id);
                if let Some(old) = self.jobs.get(&key) {
                    if &old.request != request || old.provider_request.is_some() {
                        return Err(CONFLICT);
                    }
                    return Ok(old.detail(false));
                }
                let jobs = self.prepare(scope, vec![request.clone()], None, now)?;
                self.register(jobs);
                return Ok(self.jobs[&key].detail(false));
            }
            Command::Invoke { call_id }
            | Command::Poll { call_id }
            | Command::Cancel { call_id }
            | Command::Return { call_id, .. } => call_id,
        };
        let key = scope.target(id);
        let job = self.jobs.get(&key).ok_or(GONE)?;
        let attempt = if matches!(op, Command::Invoke { .. }) && job.attempt.is_none() {
            self.jobs
                .values()
                .filter(|v| {
                    v.target.scope == *scope
                        && v.name == job.name
                        && v.request.revision == job.request.revision
                        && v.attempt.is_some()
                })
                .count() as u32
                + 1
        } else {
            0
        };
        let job = self.jobs.get_mut(&key).expect("checked");
        match op {
            Command::Invoke { .. } => {
                job.invoke(now, attempt)?;
                job.advance(
                    self.inventory
                        .as_ref()
                        .and_then(|v| v.get(scope, &job.name).ok()),
                    now,
                )
            }
            Command::Cancel { .. } => job.stop(Stage::Canceled, now)?,
            Command::Return {
                result_id, content, ..
            } => {
                let hash = job.check_return(result_id.as_deref(), &content)?;
                job.record_return(hash, now)
            }
            _ => (),
        }
        if std::mem::take(&mut job.lost) {
            return Err(Diagnostic("acknowledgment_lost"));
        }
        Ok(job.detail(false))
    }
}
