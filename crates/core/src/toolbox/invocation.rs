use super::*;
use crate::schema::Schema;

#[derive(Debug, PartialEq, Eq, Copy, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stage {
    Approval,
    Granted,
    Running,
    Client,
    Reported,
    Unknown,
    Completed,
    Failed,
    Denied,
    Canceled,
    TimedOut,
    Disabled,
    Revoked,
}
use Stage::*;

pub(super) struct Job {
    pub target: Target,
    pub name: String,
    pub request: Proposal,
    pub provider_request: Option<u64>,
    pub binding: String,
    pub owner: Owner,
    pub stage: Stage,
    pub deadline: u64,
    pub attempt: Option<u32>,
    pub lost: bool,
    pub result_id: String,
    schema: Value,
    output: Option<Value>,
    result: Option<Value>,
    returned: Option<String>,
    started: u64,
    next_step: usize,
    approval: Option<bool>,
    events: Vec<Value>,
}

impl Job {
    pub fn new(
        d: &Definition,
        scope: &Scope,
        request: Proposal,
        now: u64,
        offer: &Offer,
        provider_request: Option<u64>,
        serial: u64,
    ) -> Result<Self> {
        if !valid(&request.call_id)
            || request.turn == 0
            || request.turn > 1_000_000
            || !(1..=300000).contains(&request.timeout_ms)
            || request.revision != d.revision
        {
            return Err(BAD);
        }
        let output = d.prepare(&request.arguments)?;
        let target = Target {
            scope: scope.clone(),
            call_id: request.call_id.clone(),
        };
        let binding = digest(&json!([
            &target,
            &request,
            &d.name,
            offer.catalog,
            provider_request,
            serial
        ]));
        let deadline = now.saturating_add(request.timeout_ms).min(offer.until);
        let mut job = Self {
            target,
            name: d.name.clone(),
            request,
            provider_request,
            binding,
            owner: d.owner.clone(),
            deadline,
            schema: d.result.clone(),
            stage: if d.needs_approval() {
                Approval
            } else {
                Granted
            },
            approval: None,
            output,
            result: None,
            returned: None,
            result_id: format!("result_{serial}"),
            events: vec![],
            attempt: None,
            lost: false,
            started: 0,
            next_step: 0,
        };
        job.event("requested", now);
        job.event(
            if d.needs_approval() {
                "awaiting_approval"
            } else {
                "policy_granted"
            },
            now,
        );
        Ok(job)
    }
    fn event(&mut self, kind: &str, at: u64) {
        self.events.push(json!({"stage":kind,"at_ms":at}))
    }
    pub fn active(&self) -> bool {
        matches!(self.stage, Approval | Granted | Running | Client)
    }
    pub fn stop(&mut self, state: Stage, now: u64) -> Result<()> {
        if self.stage == state {
            return Ok(());
        }
        if !self.active() {
            return Err(CONFLICT);
        }
        self.stage = state;
        self.events.push(json!({"stage":state,"at_ms":now}));
        Ok(())
    }
    pub fn decide(&mut self, allow: bool, now: u64) -> Result<()> {
        if self.approval == Some(allow) {
            return Ok(());
        }
        if self.stage != Approval {
            return Err(CONFLICT);
        }
        self.approval = Some(allow);
        self.stage = if allow { Granted } else { Denied };
        self.event(
            if allow {
                "owner_granted"
            } else {
                "owner_denied"
            },
            now,
        );
        Ok(())
    }
    pub fn invoke(&mut self, now: u64, attempt: u32) -> Result<()> {
        if self.attempt.is_some() {
            return Ok(());
        }
        if self.stage != Granted {
            return Err(Diagnostic("permission_required"));
        }
        self.started = now;
        self.attempt = Some(attempt);
        self.stage = if self.owner == Owner::Client {
            Client
        } else {
            Running
        };
        self.event(
            match self.owner {
                Owner::Client => "client_dispatched",
                Owner::Peer => "invoked",
                Owner::Hosted => "hosted_started",
            },
            now,
        );
        Ok(())
    }
    pub fn advance(&mut self, d: Option<&Definition>, now: u64) {
        if !self.active() {
            return;
        }
        if self.stage == Running {
            let Some(handler) = d.and_then(|d| d.handler.as_ref()) else {
                let _ = self.stop(Disabled, now);
                return;
            };
            let elapsed = now.min(self.deadline).saturating_sub(self.started);
            for step in handler
                .progress
                .iter()
                .skip(self.next_step)
                .take_while(|step| step.at_ms <= elapsed)
            {
                self.events.push(
                    json!({"stage":if self.owner==Owner::Hosted{"hosted_progress"}else{"progress"},
                    "at_ms":self.started+step.at_ms,"text":step.text}),
                );
                self.next_step += 1;
            }
            if elapsed >= handler.delay_ms {
                let attempt = self.attempt.expect("started");
                let failed = handler.fail_on.contains(&attempt);
                let output = if failed {
                    json!({"error":"scheduled_failure"})
                } else {
                    self.output.take().expect("synthetic output")
                };
                let finish = self.started + handler.delay_ms;
                self.result = Some(
                    json!({"result_id":self.result_id,"binding":self.binding,"synthetic":true,
                    "ok":!failed,"at_ms":finish,"content":output,"digest":digest(&output)}),
                );
                if handler.lose_ack_on.contains(&attempt) {
                    self.stage = Unknown;
                    self.lost = true;
                    self.event("acknowledgment_lost", finish)
                } else {
                    self.stage = if failed { Failed } else { Completed };
                    self.event(
                        if self.owner == Owner::Hosted {
                            "hosted_result"
                        } else {
                            "receipt"
                        },
                        finish,
                    )
                }
                return;
            }
        }
        if now >= self.deadline {
            let _ = self.stop(TimedOut, self.deadline);
        }
    }
    pub fn reconcile(&mut self, now: u64) -> Result<()> {
        if self.stage != Unknown {
            return if self.events.iter().any(|e| e["stage"] == "reconciled") {
                Ok(())
            } else {
                Err(CONFLICT)
            };
        }
        let proof = self.result.as_ref().ok_or(CONFLICT)?;
        self.stage = if proof["ok"] == true {
            Completed
        } else {
            Failed
        };
        self.lost = false;
        self.event("reconciled", now);
        Ok(())
    }
    pub fn check_return(&self, provided: Option<&str>, value: &Value) -> Result<String> {
        if value.to_string().len() > 8192 || !inventory::safe(value) {
            return Err(BAD);
        }
        let hash = digest(value);
        match self.stage {
            Client | Reported => {
                if provided.is_some() || !Schema::compile(&self.schema)?.matches(value) {
                    return Err(Diagnostic("tool_result_schema"));
                }
            }
            Completed | Failed => {
                if provided != Some(&self.result_id)
                    || self.result.as_ref().is_none_or(|v| v["digest"] != hash)
                {
                    return Err(Diagnostic("receipt_mismatch"));
                }
            }
            _ => return Err(Diagnostic("missing_receipt")),
        }
        if self.returned.as_ref().is_some_and(|v| v != &hash) {
            return Err(CONFLICT);
        }
        Ok(hash)
    }
    pub fn record_return(&mut self, hash: String, now: u64) {
        if self.returned.is_none() {
            self.returned = Some(hash);
            if self.stage == Client {
                self.stage = Reported
            }
            self.event("returned", now)
        }
    }
    pub fn summary(&self) -> Value {
        let verified =
            self.stage == Completed && self.result.as_ref().is_some_and(|v| v["ok"] == true);
        let observed =
            if self.stage == Unknown || self.owner == Owner::Client && self.attempt.is_some() {
                "unknown"
            } else if self.result.is_some() {
                "synthetic"
            } else {
                "none"
            };
        json!({"target":self.target,"turn":self.request.turn,"tool":self.name,"revision":self.request.revision,
            "owner":self.owner,"provider_request":self.provider_request,"binding":self.binding,"stage":self.stage,
            "attempt":self.attempt,"deadline_ms":self.deadline,"observation":observed,"verified":verified,"returned":self.returned})
    }
    pub fn detail(&self, owner: bool) -> Value {
        let mut v = self.summary();
        if owner {
            v["arguments"] = self.request.arguments.clone();
        }
        v["offer"] = self.request.offer.into();
        v["events"] = json!(self.events);
        v["receipt"] = if self.stage == Unknown {
            Value::Null
        } else {
            json!(self.result)
        };
        v
    }
}
