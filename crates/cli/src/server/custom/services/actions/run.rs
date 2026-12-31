use super::*;
use std::sync::Weak;
type Answer = (u16, i32, Value);
struct Work {
    job: Invocation,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    until: Instant,
    recording: Option<Value>,
}
impl Work {
    async fn perform(&self) -> Result<Answer> {
        let job = &self.job;
        let profile = job.spec.clone();
        let input = &job.request.input;
        if self.stop.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        if Instant::now() >= self.until {
            return Err(TIMEOUT);
        }
        let (exit, bytes) = match job.request.mode()? {
            "fixture" => {
                tokio::time::sleep(Duration::from_millis(profile.delay_ms)).await;
                return Ok((
                    200,
                    0,
                    profile.project_output(profile.fixture.as_ref().ok_or(INVALID)?)?,
                ));
            }
            "replay" => {
                let cached = self.recording.as_ref().ok_or(STALE)?;
                let value = profile.project_output(&cached["result"])?;
                if hash(value.to_string().as_bytes()) != cached["output_digest"] {
                    return Err(STALE);
                }
                return Ok((
                    cached["status"].as_u64().ok_or(STALE)? as u16,
                    cached["exit"].as_i64().ok_or(STALE)? as i32,
                    value,
                ));
            }
            "manual" => return std::future::pending().await,
            "live" | "record" => match &profile.adapter {
                Adapter::File { path, sha256 } => {
                    let file = path.clone();
                    let bytes = tokio::task::spawn_blocking(move || {
                        profile::read_private(Path::new(&file), 16384)
                    })
                    .await
                    .map_err(|_| IO)??;
                    if hash(&bytes) != *sha256 {
                        return Err(DENIED);
                    }
                    (0, bytes)
                }
                Adapter::Command { .. } => {
                    let launch = profile.adapter.launch(input)?;
                    let stop = self.stop.clone();
                    let until = self.until;
                    let body = input.to_string().into_bytes();
                    tokio::task::spawn_blocking(move || run_worker(launch, body, &stop, until))
                        .await
                        .map_err(|_| ISOLATION)??
                }
                Adapter::Http { .. } | Adapter::Mcp { .. } => {
                    (0, peers::call(&profile.adapter, &job.receipt, input).await?)
                }
                _ => return Err(DENIED),
            },
            _ => return Err(INVALID),
        };
        let (status, value) = profile.result(exit, &bytes)?;
        Ok((status, exit, value))
    }
    async fn run(self, server: Weak<State>) {
        // Join command cleanup before changing the receipt, even on cancel.
        let mut answer =
            if self.job.live() && matches!(self.job.spec.adapter, Adapter::Command { .. }) {
                self.perform().await
            } else {
                tokio::select! {
                    biased;
                    _=self.wake.notified()=>Err(CANCEL),
                    _=tokio::time::sleep_until(self.until.into())=>Err(TIMEOUT),
                    outcome=self.perform()=>outcome
                }
            };
        let Some(s) = server.upgrade() else { return };
        if Instant::now() >= self.until {
            answer = Err(TIMEOUT)
        } else if self.stop.load(Ordering::Acquire)
            || !s.keys.lock().unwrap().is_live(self.job.scope.key_id)
        {
            answer = Err(CANCEL)
        }
        let Some(book) = &s.services else { return };
        let mut book = book.lock().unwrap();
        if book.revision != self.job.revision {
            return;
        }
        let desk = &mut book.actions;
        if desk
            .running
            .get(&self.job.receipt)
            .is_some_and(|v| expired(&v.lease))
        {
            answer = Err(CANCEL)
        }
        if desk
            .running
            .get(&self.job.receipt)
            .is_some_and(|v| Arc::ptr_eq(&v.stop, &self.stop))
            && desk.finish(&self.job, answer).is_err()
        {
            // The durable intent remains unresolved. No retries or grants.
            desk.disabled = true;
            desk.running.remove(&self.job.receipt);
            desk.permits.clear();
        }
    }
}
fn run_worker(
    launch: Launch,
    body: Vec<u8>,
    stop: &AtomicBool,
    until: Instant,
) -> Result<(i32, Vec<u8>)> {
    #[cfg(all(feature = "commands", target_os = "linux", target_arch = "x86_64"))]
    {
        worker::run(launch, body, stop, until)
    }
    #[cfg(not(all(feature = "commands", target_os = "linux", target_arch = "x86_64")))]
    {
        let _ = (launch, body, stop, until);
        Err(UNSUPPORTED)
    }
}
impl Desk {
    fn save(&mut self, item: &mut Value, answer: Answer, retain: bool) -> Result<()> {
        let (status, exit, output) = answer;
        item["state"] = json!("complete");
        item["status"] = json!(status);
        item["exit"] = json!(exit);
        item["output_digest"] = json!(hash(output.to_string().as_bytes()));
        if retain {
            item["result"] = output.clone()
        }
        self.log.as_ref().ok_or(IO)?.put(item, false)?;
        if !retain {
            if self.retained.len() >= 32 {
                self.retained.pop_front();
            }
            self.retained
                .push_back((item["receipt"].as_str().ok_or(IO)?.into(), output))
        }
        Ok(())
    }
    fn finish(&mut self, job: &Invocation, answer: Result<Answer>) -> Result<()> {
        let mut item = job.intent("pending");
        match answer {
            Ok(answer) => self.save(&mut item, answer, job.retain())?,
            Err(error) => {
                let uncertain = job.live() && job.spec.effect == "write";
                let state = if uncertain {
                    "unknown"
                } else if error == CANCEL {
                    "cancelled"
                } else {
                    "failed"
                };
                item["state"] = json!(state);
                item["status"] = json!(if uncertain || error == CANCEL {
                    409
                } else if error == TIMEOUT {
                    504
                } else {
                    502
                });
                item["error"] = json!(error.0);
                self.log.as_ref().ok_or(IO)?.put(&item, false)?;
            }
        }
        self.running.remove(&job.receipt);
        Ok(())
    }
    pub(super) fn answer(&mut self, project: &str, id: &str, value: &Value) -> Result<Value> {
        let mut receipt = self.result(project, id)?;
        if receipt["state"] != "waiting"
            || self
                .running
                .get(id)
                .is_none_or(|v| v.stop.load(Ordering::Acquire) || Instant::now() >= v.until)
        {
            return Err(STALE);
        }
        let profile = self.get(receipt["name"].as_str().ok_or(STALE)?)?;
        let value = profile.project_output(value)?;
        self.save(&mut receipt, (200, 0, value), false)?;
        self.running.remove(id);
        self.result(project, id)
    }
    pub(super) fn start(&mut self, s: &Arc<State>, job: Invocation, actor: &str) -> Result<Value> {
        let store = self.log.as_ref().ok_or(DENIED)?;
        if let Some(existing) = store.get(&job.receipt)? {
            if existing["identity"] != job.identity {
                return Err(STALE);
            }
            return self.result(&job.spec.project, &job.receipt);
        }
        if self.running.len() >= 4 {
            return Err(LIMIT);
        }
        let mut until = Instant::now() + Duration::from_millis(job.spec.timeout_ms);
        let mut lease = None;
        let (permit, identity, actor) = job.authority(actor, &self.cases);
        if job.live() {
            let p = self
                .permits
                .get(&permit)
                .filter(|p| {
                    p.approved
                        && !expired(&p.lease)
                        && p.until > Instant::now()
                        && p.identity == identity
                        && p.actor == actor
                })
                .ok_or(DENIED)?;
            until = until.min(p.until);
            lease = p.lease.clone();
        }
        let recording = job
            .request
            .source
            .as_ref()
            .map(|id| {
                store
                    .get(id)?
                    .filter(|v| {
                        v["cache"] == job.cache
                            && v["state"] == "complete"
                            && v.get("result").is_some()
                    })
                    .ok_or(STALE)
            })
            .transpose()?;
        let entry = job.intent(if job.request.mode()? == "manual" {
            "waiting"
        } else {
            "pending"
        });
        store.put(&entry, true)?;
        let key = (job.scope.key_id, job.scope.run.clone());
        if self.cases.contains_key(&key) {
            *self.case_effects.entry(key).or_default() += 1;
        }
        self.permits.remove(&permit);
        let stop = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(Notify::new());
        self.running.insert(
            job.receipt.clone(),
            Running {
                lease,
                stop: stop.clone(),
                wake: wake.clone(),
                until,
                key: job.scope.key_id,
            },
        );
        let work = Work {
            job,
            stop,
            wake,
            until,
            recording,
        };
        tokio::spawn(work.run(Arc::downgrade(s)));
        Ok(entry)
    }
}
