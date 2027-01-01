use super::*;

#[derive(Default)]
pub(in crate::server) struct Desk {
    pub enabled: bool,
    pending: BTreeMap<String, (String, Spec)>,
    approved: BTreeMap<String, (Arc<Approved>, bool)>,
    jobs: BTreeMap<u64, Job>,
    serial: u64,
}
struct Job {
    script: String,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Value>>,
    wake: Arc<tokio::sync::Notify>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "script_status")]
    Status {},
    #[serde(rename = "script_review")]
    Review { expected: u64, script: Spec },
    #[serde(rename = "script_decide")]
    Decide {
        expected: u64,
        id: String,
        reviewed: String,
        mode: String,
    },
    #[serde(rename = "script_export")]
    Export { id: String },
    #[serde(rename = "script_test")]
    Test {
        expected: u64,
        id: String,
        reviewed: String,
        context: Input,
        breakpoint: Option<String>,
        #[serde(default)]
        delay_ms: u64,
    },
    #[serde(rename = "script_result")]
    Result { job: u64 },
    #[serde(rename = "script_cancel")]
    Cancel { job: u64 },
    #[serde(rename = "script_revoke")]
    Revoke { expected: u64, id: String },
    #[serde(rename = "script_disable")]
    Disable {},
}
impl Desk {
    pub(in crate::server::custom::services) fn portable(&self, id: &str) -> Result<Value> {
        let (rule, _) = self.approved.get(id).ok_or(ACCESS)?;
        if rule.revoked.load(Ordering::Acquire) {
            return Err(ACCESS);
        }
        Ok(
            json!({"source":rule.spec,"sha256":rule.digest,"enabled":false,"approval_required":true}),
        )
    }
    pub fn clear(&mut self) {
        for (rule, _) in self.approved.values() {
            rule.revoked.store(true, Ordering::Release)
        }
        self.pending.clear();
        self.approved.clear();
        self.jobs.clear();
    }
    fn status(&self, revision: u64) -> Value {
        json!({"available":AVAILABLE,"enabled":self.enabled,"api":VERSION,"runtime":RUNTIME,"revision":revision,
            "pending":self.pending.iter().map(|(id,(digest,spec))|json!({"id":id,"digest":digest,"script":spec})).collect::<Vec<_>>(),
            "approved":self.approved.values().map(|(rule,live)|json!({"id":rule.spec.id,"service":rule.spec.service,
                "hook":rule.spec.hook,"target":rule.spec.target,"digest":rule.digest,"live":live})).collect::<Vec<_>>(),
            "jobs":self.jobs.iter().map(|(id,job)|json!({"job":id,"script":job.script,"state":job.result.lock().unwrap()["state"]})).collect::<Vec<_>>(),
            "limits":{"bytes":8192,"memory":8388608,"stack":262144,"output":16384,"interrupts":80,"engine_ms":120,"worker_ms":700}})
    }
    fn revoke(&mut self, hooks: &Hooks, id: &str) {
        if let Some((rule, _)) = self.approved.remove(id) {
            rule.revoked.store(true, Ordering::Release)
        }
        hooks.revoke(Some(id));
        self.jobs.retain(|_, v| v.script != id);
    }
    fn apply(
        &mut self,
        plan: Option<&Plan>,
        revision: u64,
        action: Action,
        owner: bool,
    ) -> Result<Value> {
        if matches!(action, Action::Status {}) {
            let mut status = self.status(revision);
            if !owner {
                for pending in status["pending"].as_array_mut().unwrap() {
                    pending.as_object_mut().unwrap().remove("script");
                }
            }
            return Ok(status);
        }
        if !self.enabled || !AVAILABLE {
            return Err(DISABLED);
        }
        if matches!(action, Action::Disable {}) {
            if !owner {
                return Err(ACCESS);
            }
            self.enabled = false;
            self.clear();
            if let Some(p) = plan {
                p.hooks.revoke(None);
            }
            return Ok(self.status(revision));
        }
        let plan = plan.ok_or(STALE)?;
        match action {
            Action::Review { expected, script } if expected == revision => {
                if !self.pending.contains_key(&script.id) && self.pending.len() >= 16 {
                    return Err(BUDGET);
                }
                script.check(plan)?;
                let check = evaluate(
                    &json!({"spec":script,"lint":true,"context":{}}),
                    &AtomicBool::new(false),
                )?;
                if check["lint"] != true {
                    return Err(FAILED);
                }
                let digest = hash(
                    json!([
                        VERSION,
                        RUNTIME,
                        plan.source.id,
                        revision,
                        crate::server::auth::random_id("review-")?,
                        script
                    ])
                    .to_string()
                    .as_bytes(),
                );
                let result = json!({"id":script.id,"digest":digest,"script":script,"lint":true,"enabled":false,"approval_required":true});
                self.pending.insert(script.id.clone(), (digest, script));
                return Ok(result);
            }
            Action::Decide {
                expected,
                id,
                reviewed,
                mode,
            } if expected == revision => {
                if !owner {
                    return Err(ACCESS);
                }
                let (digest, spec) = self
                    .pending
                    .get(&id)
                    .filter(|v| v.0 == reviewed)
                    .cloned()
                    .ok_or(STALE)?;
                if !matches!(mode.as_str(), "live" | "fixture" | "deny") {
                    return Err(BAD);
                }
                if mode != "deny" {
                    if !self.approved.contains_key(&id) && self.approved.len() >= 16 {
                        return Err(BUDGET);
                    }
                    let key = spec.key();
                    if mode == "live"
                        && plan
                            .hooks
                            .0
                            .lock()
                            .unwrap()
                            .items
                            .get(&key)
                            .is_some_and(|v| v.spec.id != id)
                    {
                        return Err(STALE);
                    }
                    self.revoke(&plan.hooks, &id);
                    let rule = Arc::new(Approved {
                        spec,
                        digest,
                        revoked: AtomicBool::new(false),
                    });
                    if mode == "live" {
                        let mut active = plan.hooks.0.lock().unwrap();
                        active.items.insert(key, rule.clone());
                        active.generation += 1;
                    }
                    self.approved.insert(id.clone(), (rule, mode == "live"));
                }
                self.pending.remove(&id);
            }
            Action::Export { id } => {
                let spec = self
                    .approved
                    .get(&id)
                    .map(|v| &v.0.spec)
                    .or_else(|| self.pending.get(&id).map(|v| &v.1))
                    .ok_or(STALE)?;
                return Ok(json!({"script":spec,"enabled":false,"approval_required":true}));
            }
            Action::Revoke { expected, id } if expected == revision => {
                if !self.approved.contains_key(&id) {
                    return Err(STALE);
                }
                self.revoke(&plan.hooks, &id);
                self.pending.remove(&id);
            }
            Action::Test {
                expected,
                id,
                reviewed,
                context,
                breakpoint,
                delay_ms,
            } if expected == revision => {
                let script = self
                    .approved
                    .get(&id)
                    .filter(|v| v.0.digest == reviewed)
                    .ok_or(STALE)?
                    .0
                    .clone();
                if delay_ms > 5000
                    || breakpoint.as_deref().is_some_and(|v| !permitted(v))
                    || json!(context).to_string().len() > 32768
                {
                    return Err(BUDGET);
                }
                if self.jobs.len() >= 16 {
                    let first = self
                        .jobs
                        .iter()
                        .find(|(_, j)| j.result.lock().unwrap()["state"] != "pending")
                        .map(|(k, _)| *k)
                        .ok_or(BUDGET)?;
                    self.jobs.remove(&first);
                }
                self.serial += 1;
                let job = self.serial;
                let view = json!({"job":job,"state":"pending","id":id});
                let cancel = Arc::new(AtomicBool::new(false));
                let result = Arc::new(Mutex::new(view.clone()));
                let wake = Arc::new(tokio::sync::Notify::new());
                self.jobs.insert(
                    job,
                    Job {
                        script: id,
                        cancel: cancel.clone(),
                        result: result.clone(),
                        wake: wake.clone(),
                    },
                );
                tokio::spawn(async move {
                    if delay_ms > 0 {
                        tokio::select! {
                            _=wake.notified()=>return,
                            _=tokio::time::sleep(std::time::Duration::from_millis(delay_ms))=>()
                        }
                    }
                    if cancel.load(Ordering::Acquire) {
                        return;
                    }
                    let signal = cancel.clone();
                    let execution = tokio::task::spawn_blocking(move || {
                        script.run(context, breakpoint.as_deref(), &signal)
                    })
                    .await
                    .unwrap_or(Err(FAILED));
                    let mut done = result.lock().unwrap();
                    if !cancel.load(Ordering::Acquire) {
                        *done = match execution {
                            Ok(out) => {
                                json!({"job":job,"state":if out.paused.is_some(){"paused"}else{"done"},"passed":out.passed()&&out.paused.is_none(),"output":out})
                            }
                            Err(e) => {
                                json!({"job":job,"state":"failed","passed":false,"error":e.0})
                            }
                        };
                    }
                });
                return Ok(view);
            }
            Action::Result { job } => {
                return Ok(self
                    .jobs
                    .get(&job)
                    .ok_or(STALE)?
                    .result
                    .lock()
                    .unwrap()
                    .clone());
            }
            Action::Cancel { job } => {
                let item = self.jobs.get(&job).ok_or(STALE)?;
                let mut row = item.result.lock().unwrap();
                if row["state"] != "pending" {
                    return Err(STALE);
                }
                item.cancel.store(true, Ordering::Release);
                item.wake.notify_one();
                row["state"] = json!("cancelled");
                return Ok(row.clone());
            }
            _ => return Err(STALE),
        }
        Ok(self.status(revision))
    }
}

pub(in crate::server) fn manage(s: &State, bytes: &[u8], owner: bool) -> Reply {
    let Some(services) = &s.services else {
        return error(404, "unknown_route");
    };
    let mut book = services.lock().unwrap();
    let Registry {
        active,
        scripts,
        revision,
        ..
    } = &mut *book;
    match parse(bytes, Format::Json)
        .and_then(|action| scripts.apply(active.as_ref(), *revision, action, owner))
    {
        Ok(value) => json_reply(200, value),
        Err(e) => error(
            match e {
                ACCESS | DISABLED => 403,
                BUDGET => 413,
                STALE => 409,
                _ => 400,
            },
            e.0,
        ),
    }
}
