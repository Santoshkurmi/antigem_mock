use super::*;
use crate::server::client::{
    Lab,
    targets::{webhook, webhook_result},
};
use std::sync::Weak;
use tokio::time::{Duration, sleep};

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Command {
    #[serde(rename = "job_clock")]
    Clock { change: Value },
    #[serde(rename = "job_status")]
    Status { scope: ScopeId },
    #[serde(rename = "job_command")]
    Change {
        scope: ScopeId,
        expected: u64,
        version: u64,
        task: Task,
    },
    #[serde(rename = "job_replay")]
    Replay { scope: ScopeId, id: String },
    #[serde(rename = "job_delivery")]
    Deliver {
        scope: ScopeId,
        id: String,
        expected: u64,
        version: u64,
        grant: u64,
        reviewed: Option<String>,
    },
}
struct Pending {
    client: Weak<Lab>,
    transport: u64,
}
#[derive(Default)]
pub(in crate::server::custom::services) struct Active {
    pending: BTreeMap<(ScopeId, String), Pending>,
    pub warning: Option<&'static str>,
}
impl Active {
    fn stop(&mut self, scope: &ScopeId, id: &str) {
        if let Some(item) = self.pending.remove(&(scope.clone(), id.to_owned()))
            && let Some(lab) = item.client.upgrade()
        {
            let _ = webhook_result(&lab, item.transport, true);
        }
    }
    pub fn clear(&mut self) {
        for (scope, id) in self.pending.keys().cloned().collect::<Vec<_>>() {
            self.stop(&scope, &id)
        }
    }
    pub fn reconcile(&mut self, db: &mut Store, plan: &Plan, now: u64) {
        for (scope, id) in self.pending.keys().cloned().collect::<Vec<_>>() {
            let ok = plan
                .models
                .get(&scope.service)
                .and_then(|model| db.scheduled(model, &scope, Action::Poll, now).ok())
                .is_some_and(|v| {
                    v["jobs"].as_array().is_some_and(|jobs| {
                        jobs.iter()
                            .any(|j| j["id"] == id && j["state"] == "delivering")
                    })
                });
            if !ok {
                self.stop(&scope, &id)
            }
        }
    }
}

pub(super) fn apply(book: &mut Registry, scope: &ScopeId, op: Action, now: u64) -> Result<Value> {
    let plan = book.active.as_ref().ok_or(MISSING)?;
    let model = plan
        .models
        .get(&scope.service)
        .filter(|m| m.scheduler.is_some())
        .ok_or(MISSING)?;
    let mut result = book.database.scheduled(model, scope, op, now)?;
    if let Some(message) = book.active_jobs.warning {
        result["warning"] = json!(message)
    }
    Ok(result)
}

fn settle(value: Value, delivery: &str) -> &'static str {
    if value["sent"] == false {
        return "unsent";
    }
    if value["state"] != "complete" {
        return "uncertain";
    }
    let data = value["base64"]
        .as_str()
        .and_then(|b| STANDARD.decode(b).ok())
        .and_then(|bytes| decode(&bytes, Format::Json).ok());
    match (value["status"].as_u64(), data) {
        (Some(200..=299), Some(packet)) if packet["ack"] == delivery => "acknowledged",
        (Some(409 | 429 | 503), Some(packet)) if packet["not_accepted"] == delivery => "declined",
        _ => "uncertain",
    }
}
struct Watch {
    revision: u64,
    scope: ScopeId,
    id: String,
    attempt: u64,
    transport: u64,
}
async fn observe(s: Weak<State>, lab: Weak<Lab>, job: Watch) {
    let result = loop {
        let Some(client) = lab.upgrade() else {
            break "uncertain";
        };
        match webhook_result(&client, job.transport, false) {
            Ok(v) if v["state"] == "pending" => (),
            Ok(v) => break settle(v, &job.id),
            Err(_) => break "uncertain",
        }
        drop(client);
        sleep(Duration::from_millis(15)).await;
    };
    let Some(state) = s.upgrade() else { return };
    let Some(services) = &state.services else {
        return;
    };
    let mut book = services.lock().unwrap();
    if book.revision != job.revision {
        return;
    }
    let key = (job.scope.clone(), job.id.clone());
    if !book
        .active_jobs
        .pending
        .get(&key)
        .is_some_and(|p| p.transport == job.transport)
    {
        return;
    }
    book.active_jobs.pending.remove(&key);
    let cmd = Action::Finish {
        id: job.id,
        attempt: job.attempt,
        transport: Some(job.transport),
        state: result,
    };
    if let Err(e) = apply(&mut book, &job.scope, cmd, state.clock.now()) {
        book.active_jobs.warning = Some(e.0)
    }
}
fn run(s: &Arc<State>, lab: &Arc<Lab>, command: Command) -> Result<Value> {
    let services = s.services.as_ref().ok_or(MISSING)?;
    let mut book = services.lock().unwrap();
    let now = s.clock.now();
    match command {
        Command::Status { scope } => apply(&mut book, &scope, Action::Poll, now),
        Command::Replay { scope, id } => apply(&mut book, &scope, Action::Replay { id }, now),
        Command::Change {
            scope,
            expected,
            version,
            task,
        } if book.revision == expected => {
            let response = apply(&mut book, &scope, Action::Change { version, task }, now)?;
            let Registry {
                database,
                active_jobs,
                active,
                ..
            } = &mut *book;
            active_jobs.reconcile(database, active.as_ref().ok_or(MISSING)?, now);
            Ok(response)
        }
        Command::Deliver {
            scope,
            id,
            expected,
            version,
            grant,
            reviewed,
        } if book.revision == expected => {
            let summary = apply(&mut book, &scope, Action::Poll, now)?;
            let original = apply(&mut book, &scope, Action::Replay { id: id.clone() }, now)?;
            if summary["version"] != version || original["job"]["state"] != "ready" {
                return Err(STALE);
            }
            let target = original["job"]["delivery"]["target"]
                .as_str()
                .ok_or(INVALID)?;
            let payload = original["payload"].clone();
            if reviewed.is_none() {
                let mut preview = webhook(s, lab, target, grant, payload, None)?;
                preview["job"] = original["job"].clone();
                preview["version"] = json!(version);
                return Ok(preview);
            }
            if book.active_jobs.pending.len() >= 8 {
                return Err(CAPACITY);
            }
            let attempt = original["job"]["delivery"]["attempt"]
                .as_u64()
                .ok_or(INVALID)?
                + 1;
            apply(
                &mut book,
                &scope,
                Action::Dispatch {
                    version,
                    id: id.clone(),
                },
                now,
            )?;
            let accepted = match webhook(s, lab, target, grant, payload, reviewed) {
                Ok(v) => v,
                Err(e) => {
                    apply(
                        &mut book,
                        &scope,
                        Action::Finish {
                            id,
                            attempt,
                            transport: None,
                            state: "unsent",
                        },
                        now,
                    )?;
                    return Err(e);
                }
            };
            let transport = accepted["id"].as_u64().ok_or(INVALID)?;
            book.active_jobs.pending.insert(
                (scope.clone(), id.clone()),
                Pending {
                    client: Arc::downgrade(lab),
                    transport,
                },
            );
            let job = Watch {
                revision: book.revision,
                scope,
                id,
                attempt,
                transport,
            };
            tokio::spawn(observe(Arc::downgrade(s), Arc::downgrade(lab), job));
            Ok(json!({"attempt":attempt,"transfer":accepted}))
        }
        _ => Err(STALE),
    }
}
pub(in crate::server) fn manage(s: &Arc<State>, lab: &Arc<Lab>, bytes: &[u8]) -> Reply {
    if s.services.is_none() {
        return error(404, "unknown_route");
    }
    let command = match parse(bytes, Format::Json) {
        Ok(Command::Clock { change }) => {
            if !matches!(change["op"].as_str(), Some("pause" | "advance" | "resume")) {
                return failure(INVALID);
            }
            return s.clock.command(change.to_string().as_bytes());
        }
        Ok(v) => v,
        Err(e) => return failure(e),
    };
    match run(s, lab, command) {
        Ok(mut v) => {
            v["clock"] = s.clock.status();
            json_reply(200, v)
        }
        Err(Diagnostic("client_destination_denied")) => failure(FORBIDDEN),
        Err(Diagnostic("client_grant_stale")) => failure(STALE),
        Err(Diagnostic("client_rate_limit")) => error(429, "client_rate_limit"),
        Err(e) => failure(e),
    }
}
