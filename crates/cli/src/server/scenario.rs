use super::{
    State,
    auth::Grant,
    inspect,
    routes::{Reply, error, json_reply},
};
use hyper::http::request::Parts;
use mock_core::{
    Format, decode,
    input::{Mode, Turn},
    rules::{Decision, Position, Scenario},
};
use serde_json::{Value, json};
use std::collections::HashMap;

pub(super) struct Active {
    scenario: Option<std::sync::Arc<Scenario>>,
    positions: HashMap<(u64, Option<String>, Option<String>), Position>,
}
impl Active {
    pub fn new(scenario: Option<Scenario>) -> Self {
        Self {
            scenario: scenario.map(std::sync::Arc::new),
            positions: HashMap::new(),
        }
    }
    pub fn source(&self) -> Option<std::sync::Arc<Scenario>> {
        self.scenario.clone()
    }
    pub fn status(&self) -> Value {
        self.scenario
            .as_ref()
            .map(|s| json!({"id":s.id,"revision":s.revision,"lint":s.lint}))
            .unwrap_or_else(|| json!({"revision":0}))
    }
    pub(super) fn position(&self, key: u64, actor: &str) -> Position {
        self.positions
            .get(&(key, None, Some(actor.into())))
            .cloned()
            .unwrap_or_default()
    }
    pub(super) fn restore_position(&mut self, key: u64, actor: &str, pos: Position) {
        self.positions.insert((key, None, Some(actor.into())), pos);
    }
    fn revision(&self) -> u64 {
        self.scenario.as_ref().map_or(0, |s| s.revision)
    }

    fn select(
        &mut self,
        provider: &str,
        turn: &Turn,
        grant: &Grant,
        consume: bool,
    ) -> Option<Decision> {
        let s = self.scenario.as_ref()?;
        if consume {
            let key = (grant.id, grant.hints.run.clone(), grant.hints.actor.clone());
            if self.positions.len() >= 512 && !self.positions.contains_key(&key) {
                return Some(Decision {
                    revision: s.revision,
                    reason: Some("position_limit"),
                    ..Decision::default()
                });
            }
            let pos = self.positions.entry(key).or_default();
            Some(s.scoped(provider, turn, pos, true, &grant.hints))
        } else {
            let mut pos = self
                .positions
                .get(&(grant.id, grant.hints.run.clone(), grant.hints.actor.clone()))
                .cloned()
                .unwrap_or_default();
            Some(s.scoped(provider, turn, &mut pos, false, &grant.hints))
        }
    }
}

pub(super) fn replace(body: &[u8], state: &State) -> Reply {
    let Ok(Value::Object(mut map)) = decode(body, Format::Json) else {
        return error(400, "invalid_change");
    };
    let Some(expected) = map.remove("expected").and_then(|v| v.as_u64()) else {
        return error(400, "invalid_revision");
    };
    if map.len() != 1 {
        return error(400, "invalid_change");
    }
    let Some(doc) = map.remove("scenario") else {
        return error(400, "invalid_change");
    };
    let candidate = match Scenario::compile(doc) {
        Ok(s) => s,
        Err(e) => return error(400, e.0),
    };
    let mut active = state.scenario.lock().unwrap();
    if active.revision() != expected || candidate.revision <= expected {
        return error(409, "stale_revision");
    }
    *active = Active::new(Some(candidate));
    json_reply(200, active.status())
}

pub(super) fn choose(turn: &Turn, grant: &Grant, state: &State, consume: bool) -> Option<Decision> {
    choose_for("openai", turn, grant, state, consume)
}
pub fn choose_for(
    provider: &str,
    turn: &Turn,
    grant: &Grant,
    state: &State,
    consume: bool,
) -> Option<Decision> {
    if let Some(probe) = state.stage.as_ref().and_then(|m| m.probe.as_ref()) {
        *probe.lock().unwrap() = Some(turn.clone());
        return None;
    }
    let mut active = state.scenario.lock().unwrap();
    if consume {
        if let Some(observer) = &state.observed {
            *observer.lock().unwrap() = turn
                .messages
                .iter()
                .flat_map(|m| m.parts.iter())
                .filter_map(|part| {
                    if let mock_core::input::Part::Text(t) = part {
                        Some(t.clone())
                    } else {
                        None
                    }
                })
                .collect()
        }
        let keys = state.keys.lock().unwrap();
        active.positions.retain(|id, _| keys.is_live(id.0));
    }
    let selected = active
        .source()
        .and_then(|source| super::sessions::select(state, source, provider, turn, grant, consume))
        .or_else(|| active.select(provider, turn, grant, consume));
    if consume
        && let Some(mock_core::rules::ResponsePlan::Message {
            usage: Some(usage), ..
        }) = selected.as_ref().and_then(|d| d.plan.as_ref())
    {
        grant.receipt.fixture([usage.input, usage.output]);
    }
    if consume
        && let Some(draw) = selected
            .as_ref()
            .and_then(|decision| decision.draw.as_ref())
    {
        grant.delay.store(
            u64::from(draw.delay_ms),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    selected
}

pub(super) fn evaluate(parts: &Parts, bytes: &[u8], grant: &Grant, state: &State) -> Reply {
    if parts.uri.query().is_some() {
        return error(400, "invalid_query");
    }
    let catalog = grant
        .pinned
        .clone()
        .unwrap_or_else(|| state.registry.lock().unwrap().current.clone());
    let turn = match inspect::normalize(bytes, &catalog, Some(grant), Mode::Strict) {
        Ok(t) => t,
        Err((s, e)) => return inspect::invalid(s, &e),
    };
    let consume = parts.uri.path() == "/openai/v1/simulate";
    let Some(d) = choose(&turn, grant, state, consume) else {
        return error(409, "scenario_missing");
    };
    let mut value = json!({"decision":d});
    if consume {
        value["plan"] = json!(d.plan)
    }
    json_reply(if d.reason.is_some() { 409 } else { 200 }, value)
}
