//! One evaluation selects a reply plan. The caller serializes mutations per run.
use crate::{Diagnostic, Format, MAX_ACTIONS, MAX_OUTPUT, Result, decode, input::Turn};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum OnMiss {
    Fail,
    Demo,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: String,
    id: String,
    revision: u64,
    on_miss: OnMiss,
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    #[serde(default)]
    wire: crate::dialects::Wire,
    id: String,
    priority: i32,
    when: Option<Guard>,
    #[serde(default)]
    catch_all: bool,
    actions: Option<Vec<Step>>,
    sequence: Option<Vec<Vec<Step>>>,
    #[serde(default)]
    exhaustion: Exhaustion,
}

#[derive(Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Exhaustion {
    #[default]
    Fail,
    RepeatLast,
    Cycle,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Guard {
    all: Vec<Condition>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Field {
    #[serde(rename = "provider")]
    Provider,
    #[serde(rename = "model")]
    Model,
    #[serde(rename = "last_user.text")]
    LastUser,
    #[serde(rename = "result.status")]
    ResultStatus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    field: Field,
    eq: Option<String>,
    contains: Option<String>,
}
impl Condition {
    fn check(&self, provider: &str, model: &str, text: Option<&str>, result: Option<&str>) -> bool {
        let value = match self.field {
            Field::Provider => Some(provider),
            Field::Model => Some(model),
            Field::LastUser => text,
            Field::ResultStatus => result,
        };
        value.is_some_and(|v| {
            self.eq.as_deref() == Some(v)
                || self
                    .contains
                    .as_ref()
                    .is_some_and(|pattern| v.contains(pattern))
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Text(String),
    Json(Value),
    Usage(Usage),
    Finish(Finish),
    Error(ServiceError),
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub input: u32,
    pub output: u32,
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Failed,
    Interrupted,
    Stop,
    Length,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ServiceError {
    pub status: u16,
    pub code: String,
    pub retry_after_seconds: Option<u16>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResponsePlan {
    Message {
        parts: Vec<String>,
        usage: Option<Usage>,
        finish: Finish,
    },
    Error(ServiceError),
}

fn plan(mut steps: Vec<Step>) -> Result<ResponsePlan> {
    let invalid = Diagnostic("invalid_response");
    if steps.len() > MAX_ACTIONS {
        return Err(invalid);
    }
    let finish = match steps.pop() {
        Some(Step::Error(e))
            if steps.is_empty() && (400..=599).contains(&e.status) && label(&e.code) =>
        {
            return Ok(ResponsePlan::Error(e));
        }
        Some(Step::Finish(f)) => f,
        _ => return Err(invalid),
    };
    let mut parts = vec![];
    let mut usage = None;
    let mut structured = false;
    for step in steps {
        match step {
            Step::Text(t) if !structured && usage.is_none() => parts.push(t),
            Step::Json(value) if parts.is_empty() && usage.is_none() => {
                structured = true;
                parts.push(value.to_string());
            }
            Step::Usage(counts) if usage.is_none() => usage = Some(counts),
            _ => return Err(invalid),
        }
    }
    if parts.is_empty() || parts.iter().map(String::len).sum::<usize>() > MAX_OUTPUT {
        return Err(invalid);
    }
    Ok(ResponsePlan::Message {
        parts,
        usage,
        finish,
    })
}

fn label(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with("mock-test-")
        && !name.starts_with("mock-owner-")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

struct Entry {
    wire: crate::dialects::Wire,
    id: String,
    priority: i32,
    guard: Option<Guard>,
    variants: Vec<ResponsePlan>,
    exhaustion: Exhaustion,
    sequence: bool,
}

pub struct Scenario {
    pub id: String,
    pub revision: u64,
    entries: Vec<Entry>,
}

#[derive(Default, Clone)]
pub struct Position(BTreeMap<usize, usize>);

#[derive(Debug, Serialize)]
pub struct Reason {
    pub id: String,
    pub priority: i32,
    pub result: &'static str,
    pub failed_field: Option<Field>,
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub revision: u64,
    pub winner: Option<String>,
    pub reason: Option<&'static str>,
    pub slot: Option<usize>,
    pub candidates: Vec<Reason>,
    #[serde(skip)]
    pub plan: Option<ResponsePlan>,
    #[serde(skip)]
    pub wire: crate::dialects::Wire,
}

impl Scenario {
    pub fn load(input: &[u8], format: Format) -> Result<Self> {
        Self::compile(decode(input, format)?)
    }
    pub fn compile(input: Value) -> Result<Self> {
        let file: File =
            serde_json::from_value(input).map_err(|_| Diagnostic("invalid_scenario"))?;
        if file.schema != "antigem.rules/v1"
            || file.revision == 0
            || !label(&file.id)
            || !(1..=256).contains(&file.rules.len())
        {
            return Err(Diagnostic("invalid_scenario"));
        }
        let mut ids = BTreeSet::new();
        let mut fallback = false;
        let mut entries = vec![];
        for r in file.rules {
            if !label(&r.id) || !ids.insert(r.id.clone()) {
                return Err(Diagnostic("invalid_rule_id"));
            }
            match &r.when {
                Some(guard) if !r.catch_all && (1..=16).contains(&guard.all.len()) => {
                    for c in &guard.all {
                        match (&c.eq, &c.contains) {
                            (Some(s), None) if s.len() <= 4096 => {}
                            (None, Some(s))
                                if !s.is_empty()
                                    && s.len() <= 4096
                                    && matches!(c.field, Field::LastUser) => {}
                            _ => return Err(Diagnostic("invalid_condition")),
                        }
                    }
                }
                None if r.catch_all && file.on_miss == OnMiss::Demo && !fallback => fallback = true,
                _ => return Err(Diagnostic("unsafe_guard")),
            }
            let (variants, sequence) = match (r.actions, r.sequence) {
                (Some(a), None) if r.exhaustion == Exhaustion::Fail => (vec![plan(a)?], false),
                (None, Some(s)) if (1..=128).contains(&s.len()) => {
                    (s.into_iter().map(plan).collect::<Result<Vec<_>>>()?, true)
                }
                _ => return Err(Diagnostic("invalid_sequence")),
            };
            r.wire.validate()?;
            entries.push(Entry {
                wire: r.wire,
                id: r.id,
                priority: r.priority,
                guard: r.when,
                variants,
                exhaustion: r.exhaustion,
                sequence,
            });
        }
        if (file.on_miss == OnMiss::Demo) != fallback {
            return Err(Diagnostic("missing_fallback"));
        }
        Ok(Self {
            id: file.id,
            revision: file.revision,
            entries,
        })
    }

    /// Preview and execution use the same snapshot. Only a selected, valid
    /// sequence can advance the cursor. A miss or tie cannot consume a slot.
    pub fn decide(
        &self,
        provider: &str,
        turn: &Turn,
        position: &mut Position,
        consume: bool,
    ) -> Decision {
        let text = turn.last_user_text();
        let result = turn.result_status();
        let mut choice = Decision {
            revision: self.revision,
            winner: None,
            reason: None,
            slot: None,
            candidates: vec![],
            plan: None,
            wire: Default::default(),
        };
        let mut matched = vec![];
        let mut fallback = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let failed = entry.guard.as_ref().and_then(|g| {
                g.all
                    .iter()
                    .find(|c| !c.check(provider, &turn.model, text.as_deref(), result))
                    .map(|c| c.field)
            });
            let result = if failed.is_some() {
                "mismatch"
            } else if entry.guard.is_none() {
                fallback = Some(index);
                "fallback_unused"
            } else {
                matched.push(index);
                "lower_priority"
            };
            choice.candidates.push(Reason {
                id: entry.id.clone(),
                priority: entry.priority,
                result,
                failed_field: failed,
            });
        }
        let best = matched.iter().map(|i| self.entries[*i].priority).max();
        matched.retain(|i| Some(self.entries[*i].priority) == best);
        if matched.len() > 1 {
            for i in matched {
                choice.candidates[i].result = "tie";
            }
            choice.reason = Some("ambiguous_match");
            return choice;
        }
        let Some(i) = matched.first().copied().or(fallback) else {
            choice.reason = Some("no_match");
            return choice;
        };
        let entry = &self.entries[i];
        let slot = *position.0.get(&i).unwrap_or(&0);
        let Some(reply) = entry.variants.get(slot) else {
            choice.reason = Some("exhausted");
            choice.candidates[i].result = "exhausted";
            return choice;
        };
        choice.winner = Some(entry.id.clone());
        choice.candidates[i].result = "selected";
        choice.slot = entry.sequence.then_some(slot);
        choice.wire = entry.wire.clone();
        choice.plan = Some(reply.clone());
        if entry.sequence && consume {
            let len = entry.variants.len();
            let next = match entry.exhaustion {
                Exhaustion::Fail => slot + 1,
                Exhaustion::RepeatLast => (slot + 1).min(len - 1),
                Exhaustion::Cycle => (slot + 1) % len,
            };
            position.0.insert(i, next);
        }
        choice
    }
}
