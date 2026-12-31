//! A collection case owns one new run, a specific service revision and a
//! private fixture identity. The caller cannot select an existing run for writes.
use super::*;
use std::sync::Weak;

pub(in crate::server) struct CaseRun {
    pub hooks: scripts::Hooks,
    pub generation: u64,
    host: Weak<State>,
    service: String,
    revision: u64,
    pub run: String,
    pub key_id: u64,
    pub credentials: Option<Value>,
    handle: Option<String>,
    actor: Option<data::Actor>,
    keep: bool,
    pub preserve: bool,
    retired: bool,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::server) struct Source {
    pub run: String,
    pub expected: String,
    pub snapshot: Option<String>,
}
pub(in crate::server) struct Launch<'a> {
    pub service: &'a str,
    pub collection: &'a str,
    pub expected: u64,
    pub key_id: u64,
    pub subject: Option<&'a str>,
    pub source: Option<&'a Source>,
    pub keep: bool,
}

pub(in crate::server) fn check(
    s: &State,
    service: &str,
    expected: u64,
    key_id: u64,
    subject: Option<&str>,
) -> Result<()> {
    let grant = s.keys.lock().unwrap().by_id(key_id).ok_or(SCOPE)?;
    if grant.scopes != Some([Scope::Service].into())
        || grant.provider.is_some()
        || grant.models.is_some()
    {
        return Err(SCOPE);
    }
    let registry = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
    if registry.revision != expected {
        return Err(STALE_PROJECT);
    }
    let Some(Service::Http { identity, .. }) =
        registry.active.as_ref().and_then(|p| p.lookup(service))
    else {
        return Err(MISS);
    };
    if let Some(subject) = subject {
        let policy = identity.as_ref().ok_or(SCOPE)?;
        policy.data_identity(subject)?;
        if !policy.accepts(grant.hints.account.as_deref()) {
            return Err(SCOPE);
        }
    }
    Ok(())
}

impl CaseRun {
    pub fn begin(s: &Arc<State>, args: Launch<'_>) -> Result<Self> {
        let Launch {
            collection,
            service,
            expected,
            key_id,
            subject,
            source,
            keep,
        } = args;
        check(s, service, expected, key_id, subject)?;
        let new_run = crate::server::auth::random_id("case-")?;
        let mut grant = s.keys.lock().unwrap().by_id(key_id).ok_or(SCOPE)?;
        grant.hints.run = Some(new_run.clone());
        grant.hints.actor = Some("collection".into());
        let mut case = Self {
            hooks: Default::default(),
            generation: 0,
            host: Arc::downgrade(s),
            service: service.to_owned(),
            revision: expected,
            run: new_run,
            key_id,
            credentials: None,
            handle: None,
            actor: None,
            keep,
            preserve: false,
            retired: false,
        };
        let mut book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != expected {
            return Err(STALE_PROJECT);
        }
        let Registry {
            active,
            identities,
            database,
            ..
        } = &mut *book;
        let plan = active.as_ref().ok_or(MISS)?;
        case.hooks = plan.hooks.clone();
        case.generation = plan.hooks.generation();
        let Some(Service::Http { identity, .. }) = plan.lookup(service) else {
            return Err(MISS);
        };
        if plan.models.contains_key(service) && (identity.is_none() || subject.is_some()) {
            let principal = subject.map(identity::Principal::fixture);
            let actor = data::Actor::new(service, &grant, identity.as_deref(), principal.as_ref())?;
            if let Some(fork) = source {
                database.admin(
                    &plan.models,
                    actor.fork(&fork.run, &fork.expected, fork.snapshot.clone()),
                    s.clock.now(),
                )?;
            }
            case.actor = Some(actor);
        } else if source.is_some() {
            return Err(SCOPE);
        }
        if let Some(subject) = subject {
            let (handle, secret) =
                identities.temporary(plan, expected, service, subject, key_id, s.clock.now())?;
            case.handle = Some(handle);
            case.credentials = Some(secret);
        }
        book.actions.cases.insert(
            (key_id, case.run.clone()),
            (service.into(), collection.into()),
        );
        drop(book);
        Ok(case)
    }
    pub fn receipt(&self, id: &str) -> Result<Value> {
        let s = self.host.upgrade().ok_or(STALE_PROJECT)?;
        if !s.keys.lock().unwrap().is_live(self.key_id) {
            return Err(SCOPE);
        }
        let book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != self.revision {
            return Err(STALE_PROJECT);
        }
        let actor = self.actor.as_ref().ok_or(MISS)?;
        let model = book
            .active
            .as_ref()
            .and_then(|p| p.models.get(&self.service))
            .ok_or(MISS)?;
        book.database.receipt(model, actor, id, s.clock.now())
    }
    pub fn retire(&mut self) -> Result<()> {
        if self.retired {
            return Ok(());
        }
        self.retired = true;
        self.credentials = None;
        let Some(s) = self.host.upgrade() else {
            return Ok(());
        };
        let mut book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != self.revision {
            return Err(STALE_PROJECT);
        }
        book.actions
            .case_effects
            .remove(&(self.key_id, self.run.clone()));
        book.actions.cases.remove(&(self.key_id, self.run.clone()));
        if let Some(handle) = self.handle.take() {
            book.identities.retire(&handle)
        }
        if self.keep || self.preserve {
            return Ok(());
        }
        book.runs.remove(&(self.key_id, self.run.clone()));
        book.histories
            .retain(|owner, _| !owner.in_run(self.key_id, &self.run));
        book.storage.purge(self.key_id, &self.service, &self.run);
        if let Some(actor) = &self.actor {
            book.database.remove_case(actor)?
        }
        Ok(())
    }
}
impl Drop for CaseRun {
    fn drop(&mut self) {
        let _ = self.retire();
    }
}

pub(in crate::server) fn openapi(id: &str, service: &str, document: Value) -> Result<Value> {
    contracts::import(id.into(), service.into(), "default".into(), document)
}

/// Only proof metadata for the current disposable case leaves the service.
impl CaseRun {
    pub(in crate::server) fn proof(&self) -> Result<Value> {
        let s = self.host.upgrade().ok_or(STALE_PROJECT)?;
        if !s.keys.lock().unwrap().is_live(self.key_id)
            || self.hooks.generation() != self.generation
        {
            return Err(STALE_PROJECT);
        }
        let mut book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
        if book.revision != self.revision {
            return Err(STALE_PROJECT);
        }
        let Registry {
            active,
            database,
            storage,
            actions,
            ..
        } = &mut *book;
        let mut out = json!({"files":storage.case_files(self.key_id,&self.service,&self.run),
            "actions":actions.case_effects.get(&(self.key_id,self.run.clone())).copied().unwrap_or_default()});
        if let Some(actor) = &self.actor {
            let mut info = database.admin(
                &active.as_ref().ok_or(MISS)?.models,
                actor.inspect(),
                s.clock.now(),
            )?;
            for field in ["version", "events", "counts", "receipts", "assets"] {
                out[field] = info[field].take();
            }
            out["jobs"] = json!(hash(info["jobs"].to_string().as_bytes()));
        }
        Ok(out)
    }
}
pub(in crate::server) fn measurable(s: &State) -> Result<()> {
    if s.services
        .as_ref()
        .ok_or(MISS)?
        .lock()
        .unwrap()
        .actions
        .has_host_profiles()
    {
        return Err(SCOPE);
    }
    Ok(())
}
pub(in crate::server) fn pin(s: &State) -> Result<Value> {
    let book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
    let plan = book.active.as_ref().ok_or(MISS)?;
    Ok(
        json!({"project":plan.source.id,"digest":hash(json!(plan.source).to_string().as_bytes()),"revision":book.revision,
        "storage":book.database.mode(),"script_generation":plan.hooks.generation()}),
    )
}
pub(in crate::server) fn boundary(schema: &Value, sample: Value) -> Result<Value> {
    contracts::cases(schema, sample)
}
