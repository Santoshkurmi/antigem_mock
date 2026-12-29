//! Stateful runs use an optimistic, per-turn reservation. No lock is held
//! across transport work. The delivery wrapper owns the single finalization.
mod delivery;
mod storage;
use super::{
    State,
    auth::{Grant, random_id},
    routes::{Reply, error, json_reply},
};
pub use delivery::{Lease, Link};
use mock_core::{
    Diagnostic, Result,
    input::Turn,
    rules::{Decision, Position, Scenario},
    session::{Boundary, Flow, Transition, name},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use storage::Store;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    id: String,
    key: u64,
    run: String,
    actor: String,
    fingerprint: String,
    revision: u64,
    version: u64,
    state: String,
    vars: BTreeMap<String, Value>,
    turn: u32,
    last_rule: Option<String>,
    position: Position,
    history: Vec<String>,
    expires: u64,
    pending: bool,
    indeterminate: bool,
    waiting: bool,
    verify: Option<String>,
    checkpoint: bool,
    #[serde(default)]
    operations: Vec<String>,
}

impl Run {
    fn fresh(s: &Scenario, flow: &Flow, key: u64, run: String, actor: String) -> Result<Self> {
        Ok(Self {
            id: random_id("run-")?,
            key,
            run,
            actor,
            fingerprint: s.fingerprint.clone(),
            revision: s.revision,
            version: 0,
            state: flow.initial.clone(),
            vars: flow.states[&flow.initial].set.clone(),
            turn: 0,
            last_rule: None,
            position: Position::default(),
            history: vec![],
            expires: now() + u64::from(flow.ttl_seconds),
            pending: false,
            indeterminate: false,
            waiting: false,
            verify: None,
            checkpoint: false,
            operations: vec![],
        })
    }
    fn enter(&mut self, flow: &Flow, to: &str) {
        self.state = to.into();
        self.vars.extend(flow.states[to].set.clone());
    }
    fn log(&mut self, flow: &Flow, event: &str) {
        if self.history.len() >= flow.history {
            self.history.remove(0);
        }
        self.history.push(event.into());
    }
    fn view(&self, detached: bool) -> Value {
        json!({"id":self.id,"key_id":if detached{None}else{Some(self.key)},"run":self.run,
            "actor":self.actor,"revision":self.revision,"version":self.version,"state":self.state,
            "turn":self.turn,"last_rule":self.last_rule,"pending":self.pending,"indeterminate":self.indeterminate,
            "awaiting_result":self.waiting,"awaiting_verification":self.verify.is_some(),"checkpoint":self.checkpoint,
            "detached":detached,"history":self.history,"expires":self.expires})
    }
}

struct Slot {
    run: Run,
    scenario: Option<Arc<Scenario>>,
}
pub struct Ledger {
    runs: BTreeMap<String, Slot>,
    store: Option<Store>,
    failed: bool,
}
impl Ledger {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let store = path.map(Store::open).transpose()?;
        let mut runs = BTreeMap::new();
        if let Some(db) = &store {
            for mut run in db.load()? {
                if run.expires <= now() {
                    db.delete(&run.id)?;
                    continue;
                }
                if run.waiting || run.pending {
                    run.pending = false;
                    run.indeterminate = true;
                    run.version += 1;
                    db.save(&run)?;
                }
                runs.insert(
                    run.id.clone(),
                    Slot {
                        run,
                        scenario: None,
                    },
                );
            }
        }
        Ok(Self {
            runs,
            store,
            failed: false,
        })
    }
    fn persist(&mut self, r: Run, scenario: Option<Arc<Scenario>>) -> Result<()> {
        if self.failed {
            return Err(Diagnostic("session_storage"));
        }
        if self.runs.len() >= 128 && !self.runs.contains_key(&r.id) {
            return Err(Diagnostic("session_limit"));
        }
        if let Some(db) = &self.store {
            db.save(&r)?
        }
        self.runs.insert(r.id.clone(), Slot { run: r, scenario });
        Ok(())
    }
    fn remove(&mut self, id: &str) -> Result<()> {
        if let Some(db) = &self.store {
            db.delete(id)?
        }
        self.runs.remove(id);
        Ok(())
    }
    pub fn expire(&mut self) {
        let stamp = now();
        let ids = self
            .runs
            .iter()
            .filter(|(_, s)| s.run.expires <= stamp)
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for id in ids {
            if self.remove(&id).is_err() {
                self.failed = true;
            }
        }
    }
    pub fn revoke(&mut self, key: u64) {
        let ids = self
            .runs
            .iter()
            .filter(|(_, s)| s.scenario.is_some() && s.run.key == key)
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for id in ids {
            if self.remove(&id).is_err() {
                self.failed = true;
            }
        }
    }
    pub(super) fn state_for(&mut self, key: u64, run: &str, actor: &str) -> Option<String> {
        self.expire();
        self.find(key, run, actor).map(|s| s.run.state.clone())
    }
    fn find(&self, key: u64, run: &str, actor: &str) -> Option<&Slot> {
        self.runs.values().find(|s| {
            !s.run.checkpoint
                && s.scenario.is_some()
                && s.run.key == key
                && s.run.run == run
                && s.run.actor == actor
        })
    }
    pub fn list(&mut self) -> Value {
        self.expire();
        json!({"storage_failed":self.failed,"sessions":self.runs.values().map(|s|s.run.view(s.scenario.is_none())).collect::<Vec<_>>()})
    }
}

fn deny(s: &Scenario, code: &'static str) -> Decision {
    Decision {
        revision: s.revision,
        reason: Some(code),
        ..Decision::default()
    }
}

pub fn select(
    state: &State,
    current: Arc<Scenario>,
    provider: &str,
    turn: &Turn,
    grant: &Grant,
    consume: bool,
) -> Option<Decision> {
    let mut db = state.sessions.lock().unwrap();
    db.expire();
    let metadata = current
        .session
        .as_ref()
        .and_then(|f| f.metadata_key.as_ref())
        .and_then(|name| turn.native["metadata"].get(name));
    let prior = grant.lease.prior();
    let inherited = if let Some(link) = &prior {
        let Some(slot) = db.runs.get(&link.id) else {
            return Some(deny(&current, "expired_reference"));
        };
        if slot.run.key != grant.id || slot.run.version != link.version || slot.scenario.is_none() {
            return Some(deny(&current, "stale_reference"));
        }
        Some(slot.run.clone())
    } else {
        None
    };
    let label = grant
        .hints
        .run
        .as_deref()
        .or_else(|| metadata.and_then(Value::as_str))
        .or_else(|| inherited.as_ref().map(|r| r.run.as_str()))
        .unwrap_or("default");
    let actor = grant
        .hints
        .actor
        .as_deref()
        .or_else(|| inherited.as_ref().map(|r| r.actor.as_str()))
        .unwrap_or("main");
    if inherited
        .as_ref()
        .is_some_and(|r| r.actor != actor || r.run != label)
    {
        return Some(deny(&current, "foreign_reference"));
    }
    let existing = db.find(grant.id, label, actor);
    let s = existing.and_then(|r| r.scenario.clone()).unwrap_or(current);
    let flow = s.session.as_ref()?;
    let rejected = |code| Some(deny(&s, code));
    if !name(label) || !name(actor) || metadata.is_some_and(|v| !v.is_string()) {
        return rejected("invalid_identity");
    }
    if db.failed {
        return rejected("session_storage");
    }
    if existing.is_none()
        && db.runs.values().any(|v| {
            v.scenario.is_none() && v.run.run == label && v.run.actor == actor && !v.run.checkpoint
        })
    {
        return rejected("recovery_required");
    }
    let mut run = if let Some(slot) = existing {
        slot.run.clone()
    } else {
        match Run::fresh(&s, flow, grant.id, label.into(), actor.into()) {
            Ok(r) => r,
            Err(e) => return rejected(e.0),
        }
    };
    if grant.expected.is_some_and(|v| v != run.version) {
        return rejected("stale_turn");
    }
    if run.pending {
        return rejected("turn_in_progress");
    }
    if run.indeterminate {
        return rejected("indeterminate");
    }
    if run.verify.is_some() {
        return rejected("verification_required");
    }
    if run.turn >= flow.max_turns {
        return rejected("turn_limit");
    }
    if run.waiting && turn.result_status().is_none() {
        return rejected("result_required");
    }
    if let Some(op) = &grant.operation
        && run.operations.contains(op)
    {
        return rejected("duplicate_operation");
    }
    let current_state = &flow.states[&run.state];
    if current_state.terminal {
        return rejected("terminal_state");
    }
    let mut hints = grant.hints.clone();
    hints.run = Some(label.into());
    hints.actor = Some(actor.into());
    hints.state = Some(run.state.clone());
    hints.last_rule = run.last_rule.clone();
    hints.vars = json!(run.vars);
    hints.turn = run.turn + 1;
    let mut position = run.position.clone();
    let decision = s.scoped(provider, turn, &mut position, consume, &hints);
    let Some(rule) = decision
        .winner
        .as_ref()
        .filter(|_| decision.reason.is_none())
    else {
        return Some(decision);
    };
    if !current_state.expect.is_empty() && !current_state.expect.contains(rule) {
        return rejected("unexpected_rule");
    }
    if !consume {
        return Some(decision);
    }
    let before = run.clone();
    if let Some(op) = &grant.operation {
        if run.operations.len() >= 128 {
            return rejected("operation_limit");
        }
        run.operations.push(op.clone())
    }
    run.position = position;
    run.version += 1;
    run.turn += 1;
    run.pending = true;
    run.last_rule = Some(rule.clone());
    run.expires = now() + u64::from(flow.ttl_seconds);
    run.log(flow, "request_reserved");
    if let Some(t) = &decision.transition
        && t.at == Boundary::RequestReserved
    {
        run.enter(flow, &t.to)
    }
    if let Err(e) = db.persist(run.clone(), Some(s.clone())) {
        return rejected(e.0);
    }
    let ticket = Ticket {
        audit: None,
        ledger: state.sessions.clone(),
        id: run.id,
        version: run.version,
        before,
        transition: decision.transition.clone(),
        has_result: turn.result_status().is_some(),
        has_calls: !decision.wire.calls.is_empty(),
        scripted_error: matches!(
            decision.plan,
            Some(mock_core::rules::ResponsePlan::Error(_))
        ),
        wait_ms: current_state.wait_ms,
    };
    grant.lease.set(ticket);
    Some(decision)
}

struct Ticket {
    audit: Option<(u64, Arc<Mutex<super::inspect::Inspector>>)>,
    ledger: Arc<Mutex<Ledger>>,
    id: String,
    version: u64,
    before: Run,
    transition: Option<Transition>,
    has_result: bool,
    has_calls: bool,
    scripted_error: bool,
    wait_ms: u32,
}
impl Ticket {
    fn complete(&self, delivery: &str) {
        let mut db = self.ledger.lock().unwrap();
        let Some(slot) = db.runs.get(&self.id) else {
            return;
        };
        if slot.run.version != self.version || !slot.run.pending {
            return;
        }
        let Some(s) = slot.scenario.clone() else {
            return;
        };
        let flow = s.session.as_ref().unwrap();
        let mut run = slot.run.clone();
        run.pending = false;
        match delivery {
            "rejected" if self.scripted_error => run.log(flow, "scripted_error"),
            "rejected" => {
                run = self.before.clone();
                run.version = self.version;
                run.log(flow, "rejected");
            }
            "completed" => {
                run.waiting = self.has_calls;
                run.log(flow, "response_finished");
                if self.has_result {
                    run.log(flow, "result_observed")
                }
                if self.has_calls {
                    run.log(flow, "call_committed")
                }
                if let Some(t) = &self.transition {
                    match t.at {
                        Boundary::CallCommitted if self.has_calls => run.enter(flow, &t.to),
                        Boundary::ResponseFinished => run.enter(flow, &t.to),
                        Boundary::ResultObserved if self.has_result => run.enter(flow, &t.to),
                        Boundary::EffectVerified => run.verify = Some(t.to.clone()),
                        Boundary::RequestReserved => {}
                        _ => run.indeterminate = true,
                    }
                }
            }
            _ => {
                run.log(flow, "delivery_unknown");
                if self.has_result {
                    run.log(flow, "result_observed");
                    run.waiting = false
                }
                if self.has_calls
                    || self
                        .transition
                        .as_ref()
                        .is_none_or(|t| t.at != Boundary::RequestReserved)
                {
                    run.indeterminate = true
                }
            }
        }
        if let Some((id, inspector)) = &self.audit {
            inspector.lock().unwrap().note(*id,"transition",json!({"before":self.before.state,"after":run.state,
                "turn":run.turn,"version":run.version,"unknown":run.indeterminate,"waiting":run.waiting}));
        }
        if db.persist(run, Some(s)).is_err() {
            db.failed = true;
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    id: String,
    expected: u64,
    action: String,
    target: Option<String>,
    key_id: Option<u64>,
    assert_state: Option<String>,
}

pub fn command(state: &State, body: &[u8]) -> Reply {
    let Ok(cmd) = mock_core::parse::<Command>(body, mock_core::Format::Json) else {
        return error(400, "invalid_command");
    };
    let current = state.scenario.lock().unwrap().source();
    if cmd
        .key_id
        .is_some_and(|id| !state.keys.lock().unwrap().is_live(id))
    {
        return error(400, "invalid_key");
    }
    let mut db = state.sessions.lock().unwrap();
    db.expire();
    let Some(slot) = db.runs.get(&cmd.id) else {
        return error(404, "unknown_run");
    };
    if slot.run.version != cmd.expected {
        return error(409, "stale_version");
    }
    if slot.run.pending {
        return error(409, "pending");
    }
    if cmd
        .assert_state
        .as_ref()
        .is_some_and(|v| v != &slot.run.state)
    {
        return error(409, "assertion_failed");
    }
    if cmd.action == "assert" {
        return json_reply(200, slot.run.view(slot.scenario.is_none()));
    }
    if cmd.action == "reset" {
        return match db.remove(&cmd.id) {
            Ok(_) => json_reply(200, json!({"reset":true})),
            Err(e) => error(500, e.0),
        };
    }
    let detached = slot.scenario.is_none();
    let Some(s) = slot.scenario.clone().or(current) else {
        return error(409, "scenario_missing");
    };
    let Some(flow) = &s.session else {
        return error(409, "profile_mismatch");
    };
    let mut run = slot.run.clone();
    if s.fingerprint != run.fingerprint || !flow.states.contains_key(&run.state) {
        return error(409, "profile_mismatch");
    }
    if detached && cmd.action != "attach" {
        return error(409, "detached");
    }
    if run.checkpoint && cmd.action != "fork" && cmd.action != "attach" {
        return error(409, "immutable_checkpoint");
    }
    match cmd.action.as_str() {
        "attach" if detached => {
            let Some(k) = cmd.key_id else {
                return error(400, "missing_key");
            };
            if !run.checkpoint && db.find(k, &run.run, &run.actor).is_some() {
                return error(409, "run_exists");
            }
            run.key = k;
            run.version += 1;
            run.log(flow, "attached")
        }
        "checkpoint" | "fork" if !run.indeterminate && !run.waiting && run.verify.is_none() => {
            let fork = cmd.action == "fork";
            if fork {
                let Some(target) = cmd.target.filter(|n| name(n)) else {
                    return error(400, "missing_target");
                };
                if db.find(run.key, &target, &run.actor).is_some() {
                    return error(409, "run_exists");
                }
                run.run = target;
            }
            let Ok(id) = random_id("run-") else {
                return error(503, "entropy_unavailable");
            };
            run.id = id;
            run.checkpoint = !fork;
            run.log(flow, if fork { "forked" } else { "checkpoint" });
        }
        "verify" if !run.indeterminate && run.verify.is_some() => {
            let next = run.verify.take().unwrap();
            run.enter(flow, &next);
            run.version += 1;
            run.log(flow, "effect_verified")
        }
        _ => return error(409, "invalid_transition"),
    }
    let result = run.view(false);
    match db.persist(run, Some(s)) {
        Ok(_) => json_reply(200, result),
        Err(e) => error(409, e.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_excludes_expired_sessions_before_housekeeping() {
        let scene = Arc::new(
            Scenario::compile(json!({
                "schema":"antigem.rules/v1","id":"expiry","revision":1,"on_miss":"demo",
                "session":{"initial":"one","states":{"one":{}}},
                "rules":[{"id":"hello","catch_all":true,"priority":1,
                          "actions":[{"text":"ok"},{"finish":"stop"}]}]
            }))
            .unwrap(),
        );
        let mut db = Ledger::open(None).unwrap();
        let mut run = Run::fresh(
            &scene,
            scene.session.as_ref().unwrap(),
            1,
            "default".into(),
            "main".into(),
        )
        .unwrap();
        run.expires = now();
        db.persist(run.clone(), Some(scene.clone())).unwrap();
        assert_eq!(db.list()["sessions"], json!([]));
        db.persist(run, Some(scene)).unwrap();
        assert_eq!(db.state_for(1, "default", "main"), None);
        assert!(db.runs.is_empty());
    }
}
