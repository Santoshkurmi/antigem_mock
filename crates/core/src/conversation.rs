//! Scripts and bounded client-side memory for protocol workloads.
use crate::{Diagnostic, Result, session::name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const BAD: Diagnostic = Diagnostic("invalid_driver");
const PRESSURE: Diagnostic = Diagnostic("history_limit");
fn actors() -> Vec<String> {
    vec!["main".into()]
}
fn model() -> String {
    "demo-b".into()
}
fn max_units() -> u64 {
    32768
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    #[serde(default = "actors")]
    pub actors: Vec<String>,
    #[serde(default = "model")]
    pub model: String,
    #[serde(default)]
    pub think_ms: u64,
    #[serde(default)]
    pub stream_every: u64,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
    pub history: History,
    pub repeat: Repeat,
    pub checkpoint: Checkpoint,
    #[serde(default)]
    pub stop_on: Vec<String>,
    pub stop_if_reply: Option<String>,
    pub max_output: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub every_turns: u64,
    pub keep: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub times: u64,
    pub index: String,
    pub user: Pattern,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub every: u64,
    pub then: String,
    pub otherwise: String,
}
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    Full,
    Rolling,
    Summary,
    Retrieval,
    Reference,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub strategy: Strategy,
    pub maximum_messages: usize,
    #[serde(default = "max_units")]
    pub maximum_units: u64,
    pub refresh_every: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactChange {
    pub key: String,
    pub value: Option<String>,
    pub expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub at: Option<u64>,
    pub every: Option<u64>,
    pub actor: Option<String>,
    pub if_last: Option<String>,
    #[serde(default)]
    pub messages: Vec<Message>,
    #[serde(default)]
    pub choices: Vec<String>,
    pub user: Option<String>,
    pub fact: Option<FactChange>,
    pub probe: Option<String>,
    pub expect_reply: Option<String>,
    pub expect_included: Option<bool>,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub completed_turns: Option<u64>,
    pub rule_hits: Option<BTreeMap<String, u64>>,
    pub per_report: Option<Report>,
    #[serde(default)]
    pub external_calls: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub chapter_headers: u64,
    pub rows: u64,
    pub last_marker: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: String,
    pub content: String,
}
impl Message {
    fn new(role: &str, text: String) -> Self {
        Self {
            role: role.into(),
            content: text,
        }
    }
    pub fn units(&self) -> u64 {
        (4 + self.content.len() as u64).div_ceil(4)
    }
}
pub fn total(rows: &[Message]) -> u64 {
    rows.iter().map(Message::units).sum()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Fact {
    pub value: Option<String>,
    pub revision: u64,
    pub turn: u64,
    pub prior: Vec<String>,
}
impl Fact {
    pub fn marker(&self, key: &str) -> String {
        match &self.value {
            Some(v) => format!("[fact:{key}={v}]"),
            None => format!("[deleted:{key}]"),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Memory {
    pub rounds: VecDeque<Vec<Message>>,
    pub facts: BTreeMap<String, Fact>,
    pub original: u64,
    pub visits: u64,
    pub full_unavailable: bool,
    pub previous_id: Option<String>,
    pub last: Option<String>,
    pub dropped_rounds: u64,
}
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct Units {
    pub original: u64,
    pub forwarded: u64,
    pub dropped: u64,
    pub summarized: u64,
    pub retrieved: u64,
    pub cached: u64,
}
impl Units {
    pub fn add(&mut self, other: &Self) {
        self.original += other.original;
        self.forwarded += other.forwarded;
        self.dropped += other.dropped;
        self.summarized += other.summarized;
        self.retrieved += other.retrieved;
        self.cached += other.cached;
    }
}
pub struct Request {
    pub actor: String,
    pub messages: Vec<Message>,
    pub supplied: Vec<Message>,
    pub expected: Option<String>,
    pub probe: Option<String>,
    pub expect_included: Option<bool>,
    pub units: Units,
    pub choice: Option<usize>,
}
fn render(s: &str, turn: u64, actor: &str, visit: u64) -> String {
    s.replace("${turn}", &turn.to_string())
        .replace("${actor}", actor)
        .replace("${visit}", &visit.to_string())
}
impl Driver {
    pub fn validate(&self, host_limit: u64) -> Result<()> {
        let n = self.repeat.times;
        if !(1..=100000).contains(&n)
            || n > host_limit
            || self.repeat.index != "turn"
            || self.repeat.user.every == 0
            || self.actors.is_empty()
            || self.actors.len() > 16
            || self.stop_if_reply.as_ref().is_some_and(|s| s.len() > 8192)
            || self.actors.iter().any(|x| !name(x))
            || self.actors.iter().collect::<BTreeSet<_>>().len() != self.actors.len()
            || !name(&self.model)
            || self.think_ms > 86400000
            || self.steps.len() > 1024
            || !(1..=256).contains(&self.history.maximum_messages)
            || !(1..=65536).contains(&self.history.maximum_units)
            || self.history.refresh_every == Some(0)
            || self.checkpoint.every_turns == 0
            || !(1..=64).contains(&self.checkpoint.keep)
            || self.tools.len() > 16
            || self.tools.iter().any(|(k, v)| !name(k) || v.len() > 4096)
            || (!self.tools.is_empty()
                && (self.stream_every != 0 || self.history.strategy == Strategy::Reference))
            || self.history.strategy == Strategy::Reference && self.stream_every != 0
            || self.stop_on.iter().any(|s| {
                !matches!(
                    s.as_str(),
                    "assertion_failure" | "repeated_pending_call" | "operator_stop"
                )
            })
        {
            return Err(BAD);
        }
        let valid_marker = |s: &str| self.actors.iter().all(|a| name(&render(s, n, a, n)));
        for step in &self.steps {
            if step.if_last.as_ref().is_some_and(|s| s.len() > 8192)
                || step.expect_reply.as_ref().is_some_and(|s| s.len() > 8192)
                || step.at.is_some() == step.every.is_some()
                || step.every == Some(0)
                || step.at.is_some_and(|t| t == 0 || t > n)
                || step
                    .actor
                    .as_ref()
                    .is_some_and(|a| !self.actors.contains(a))
                || step.fact.as_ref().is_some_and(|f| {
                    !valid_marker(&f.key) || f.value.as_ref().is_some_and(|v| !valid_marker(v))
                })
                || step.probe.as_ref().is_some_and(|s| !name(s))
                || step.choices.len() > 32
                || step.expect_included.is_some() && step.probe.is_none()
                || !step.choices.is_empty() && step.user.is_some()
                || step.messages.len() > 16
                || step.messages.iter().any(|m| {
                    !matches!(
                        m.role.as_str(),
                        "system" | "developer" | "user" | "assistant"
                    )
                })
            {
                return Err(BAD);
            }
        }
        Ok(())
    }
    pub fn actor(&self, turn: u64) -> Result<&str> {
        let index = turn
            .checked_sub(1)
            .and_then(|v| v.checked_rem(self.actors.len() as u64))
            .ok_or(BAD)?;
        Ok(&self.actors[index as usize])
    }
    pub fn request(
        &self,
        mem: &mut Memory,
        turn: u64,
        seed: u64,
        forced: Option<usize>,
    ) -> Result<Request> {
        if turn == 0
            || turn > self.repeat.times
            || self.actors.is_empty()
            || self.repeat.user.every == 0
        {
            return Err(BAD);
        }
        if mem.full_unavailable {
            return Err(PRESSURE);
        }
        let actor = self.actor(turn)?;
        let step = |s: &&Step| {
            (s.at == Some(turn) || s.every.is_some_and(|v| v > 0 && turn.is_multiple_of(v)))
                && s.actor.as_deref().is_none_or(|v| v == actor)
                && s.if_last
                    .as_ref()
                    .is_none_or(|v| mem.last.as_ref() == Some(v))
        };
        let mut matching = self.steps.iter().filter(step);
        let selected = matching.next();
        if matching.next().is_some() {
            return Err(Diagnostic("ambiguous_script_step"));
        }
        let visit = mem.visits.checked_add(1).ok_or(BAD)?;
        let pattern = &self.repeat.user;
        let mut user = if turn.is_multiple_of(pattern.every) {
            &pattern.then
        } else {
            &pattern.otherwise
        };
        let mut supplied = vec![];
        let mut choice = None;
        if let Some(s) = selected {
            if let Some(text) = &s.user {
                user = text
            }
            if !s.choices.is_empty() {
                let index = forced
                    .unwrap_or_else(|| (seed.wrapping_add(turn) % s.choices.len() as u64) as usize);
                user = s
                    .choices
                    .get(index)
                    .ok_or(Diagnostic("invalid_user_choice"))?;
                choice = Some(index);
            }
            for msg in &s.messages {
                supplied.push(Message::new(
                    &msg.role,
                    render(&msg.content, turn, actor, visit),
                ))
            }
            if let Some(f) = &s.fact {
                let key = render(&f.key, turn, actor, visit);
                let value = f.value.as_ref().map(|s| render(s, turn, actor, visit));
                if !name(&key) || value.as_ref().is_some_and(|s| !name(s)) {
                    return Err(BAD);
                }
                let old = mem.facts.get(&key);
                if old.map_or(0, |v| v.revision) != f.expected_revision
                    || f.value.is_none() && old.is_none()
                {
                    return Err(Diagnostic("fact_revision_conflict"));
                }
                let mut prior = old.map(|prev| prev.prior.clone()).unwrap_or_default();
                if let Some(prev) = old {
                    prior.push(prev.marker(&key))
                }
                if prior.len() > 16 {
                    prior.remove(0);
                }
                let fact = Fact {
                    value,
                    revision: f.expected_revision.checked_add(1).ok_or(BAD)?,
                    turn,
                    prior,
                };
                supplied.push(Message::new("user", fact.marker(&key)));
                mem.facts.insert(key, fact);
                if mem.facts.len() > 64 {
                    return Err(Diagnostic("fact_limit"));
                }
                if matches!(
                    self.history.strategy,
                    Strategy::Summary | Strategy::Retrieval
                ) {
                    // Retire corrections atomically. Never split a historical exchange.
                    mem.dropped_rounds += mem.rounds.len() as u64;
                    mem.rounds.clear();
                }
            }
        }
        if choice.is_none() && forced.is_some() {
            return Err(Diagnostic("invalid_user_choice"));
        }
        supplied.push(Message::new("user", render(user, turn, actor, visit)));
        if supplied.iter().any(|m| m.content.len() > crate::MAX_TEXT) {
            return Err(PRESSURE);
        }
        let probe = selected.and_then(|s| s.probe.clone());
        let expected = selected
            .and_then(|s| s.expect_reply.as_ref())
            .map(|v| render(v, turn, actor, visit));
        let mut prefix = vec![];
        if !self.instructions.is_empty()
            && (self.history.strategy != Strategy::Reference || mem.previous_id.is_none())
        {
            prefix.push(Message::new("developer", self.instructions.clone()))
        }
        let pinned = total(&prefix);
        let mut units = Units {
            original: mem.original + total(&supplied) + pinned,
            ..Default::default()
        };
        match self.history.strategy {
            Strategy::Summary | Strategy::Retrieval => {
                if self
                    .history
                    .refresh_every
                    .is_some_and(|v| v > 0 && turn.is_multiple_of(v))
                {
                    mem.dropped_rounds += mem.rounds.len() as u64;
                    mem.rounds.clear();
                }
                for (k, f) in &mem.facts {
                    let row = Message::new("developer", format!("turn {} {}", f.turn, f.marker(k)));
                    if self.history.strategy == Strategy::Summary {
                        units.summarized += row.units();
                        prefix.push(row);
                    } else if probe.as_ref() == Some(k) {
                        units.retrieved += row.units();
                        prefix.push(row);
                    }
                }
            }
            Strategy::Reference => units.cached = mem.original,
            _ => {}
        }
        let fixed = total(&prefix) + total(&supplied);
        let fixed_count = prefix.len() + supplied.len();
        let mut count: usize = mem.rounds.iter().map(Vec::len).sum();
        let mut cost: u64 = mem.rounds.iter().map(|r| total(r)).sum();
        while count + fixed_count > self.history.maximum_messages
            || cost + fixed > self.history.maximum_units
        {
            if self.history.strategy == Strategy::Full {
                return Err(PRESSURE);
            }
            let old = mem.rounds.pop_front().ok_or(PRESSURE)?;
            mem.dropped_rounds += 1;
            count -= old.len();
            cost -= total(&old);
        }
        units.dropped = mem.original.saturating_sub(cost + units.cached);
        units.forwarded = cost + fixed;
        prefix.extend(mem.rounds.iter().flatten().cloned());
        prefix.extend(supplied.iter().cloned());
        Ok(Request {
            actor: actor.into(),
            messages: prefix,
            supplied,
            expected,
            probe,
            expect_included: selected.and_then(|s| s.expect_included),
            units,
            choice,
        })
    }
    pub fn remember(&self, mem: &mut Memory, req: &Request, text: &str, bytes: u64) {
        mem.visits += 1;
        mem.original += total(&req.supplied) + (4 + bytes).div_ceil(4);
        mem.last = (text.len() as u64 == bytes).then(|| text.to_owned());
        if self.history.strategy == Strategy::Reference {
            return;
        }
        let mut rows = req.supplied.clone();
        if bytes > 8192 {
            if self.history.strategy == Strategy::Full {
                // A subsequent full-history request must reject an incomplete prefix.
                mem.full_unavailable = true;
            } else {
                mem.dropped_rounds += mem.rounds.len() as u64 + 1;
                mem.rounds.clear();
            }
        } else {
            rows.push(Message::new("assistant", text.into()));
            mem.rounds.push_back(rows);
        }
    }
}
