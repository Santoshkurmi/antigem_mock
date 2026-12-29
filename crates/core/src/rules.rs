//! One evaluation selects a reply plan. The caller serializes mutations per run.
use crate::matching::{Bindings, Context, Detail, Guard, Hints};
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
    #[serde(default)]
    extensions: BTreeMap<String, Value>,
    session: Option<crate::session::Flow>,
    #[serde(default)]
    generators: BTreeMap<String, Value>,
    #[serde(default)]
    limits: crate::generation::Limits,
    #[serde(default)]
    seed: u64,
    #[serde(default, rename = "expect")]
    _expect: Option<Value>,
    #[serde(default, rename = "driver")]
    driver: Option<crate::conversation::Driver>,
    #[serde(default, rename = "scope")]
    _scope: Option<String>,
    #[serde(default)]
    templates: crate::template::Library,
    schema: String,
    id: String,
    revision: u64,
    on_miss: OnMiss,
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    selection: Option<crate::choice::Selection>,
    state: Option<String>,
    transition: Option<crate::session::Transition>,
    #[serde(default)]
    wire: crate::dialects::Wire,
    id: String,
    priority: i32,
    when: Option<Value>,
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
#[serde(rename_all = "snake_case")]
enum Step {
    Generate(String),
    Template(Value),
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

struct Variant {
    generator: Option<String>,
    literal: ResponsePlan,
    expression: Option<Value>,
}
fn variant(mut steps: Vec<Step>, library: &crate::template::Library) -> Result<Variant> {
    let generator = if let [Step::Generate(name), Step::Finish(Finish::Stop)] = steps.as_slice() {
        let id = name.clone();
        steps[0] = Step::Text(String::new());
        Some(id)
    } else {
        None
    };
    let expression = if matches!(steps.first(), Some(Step::Template(_))) {
        let Step::Template(expr) = std::mem::replace(&mut steps[0], Step::Text(String::new()))
        else {
            unreachable!()
        };
        library.check_expr(&expr)?;
        if steps[1..]
            .iter()
            .any(|s| matches!(s, Step::Text(_) | Step::Json(_) | Step::Template(_)))
        {
            return Err(Diagnostic("multiple_templates"));
        }
        Some(expr)
    } else {
        None
    };
    Ok(Variant {
        generator,
        literal: plan(steps)?,
        expression,
    })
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
    selection: Option<crate::choice::Selection>,
    transition: Option<crate::session::Transition>,
    wire: crate::dialects::Wire,
    id: String,
    priority: i32,
    guard: Option<Guard>,
    variants: Vec<Variant>,
    exhaustion: Exhaustion,
    sequence: bool,
}

pub struct Scenario {
    source: Value,
    pub driver: Option<crate::conversation::Driver>,
    pub expect: crate::conversation::Expect,
    pub limits: crate::generation::Limits,
    pub seed: u64,
    pub session: Option<crate::session::Flow>,
    pub fingerprint: String,
    pub generators: BTreeMap<String, std::sync::Arc<crate::generation::Program>>,
    templates: crate::template::Library,
    pub id: String,
    pub revision: u64,
    entries: Vec<Entry>,
    pub lint: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Position(BTreeMap<usize, usize>);

#[derive(Debug, Serialize)]
pub struct Reason {
    pub id: String,
    pub priority: i32,
    pub result: &'static str,
    pub failed_field: Option<String>,
    pub checks: Vec<Detail>,
    pub skipped: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Decision {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draw: Option<crate::choice::Draw>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition: Option<crate::session::Transition>,
    #[serde(skip)]
    pub generator: Option<std::sync::Arc<crate::generation::Program>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expansion: Option<Value>,
    pub revision: u64,
    pub winner: Option<String>,
    pub reason: Option<&'static str>,
    pub slot: Option<usize>,
    pub candidates: Vec<Reason>,
    #[serde(skip)]
    pub plan: Option<ResponsePlan>,
    #[serde(skip)]
    pub wire: crate::dialects::Wire,
    #[serde(skip)]
    pub bindings: Bindings,
    pub captures: Vec<String>,
}

impl Scenario {
    pub fn source(&self) -> &Value {
        &self.source
    }
    pub fn distribution(&self, rule: &str, hints: &Hints) -> Result<Value> {
        let Some(entry) = self.entries.iter().find(|e| e.id == rule) else {
            return Err(Diagnostic("unknown_rule"));
        };
        let Some(selection) = &entry.selection else {
            return Ok(Value::Null);
        };
        let key = crate::choice::Identity {
            scenario: &self.id,
            seed: hints.seed.unwrap_or(self.seed),
            rule,
            hints,
        };
        let mut counts = vec![0usize; entry.variants.len()];
        let mut attempts = 0usize;
        for visit in 0..256 {
            match selection.draw_validated(key, visit) {
                Ok((i, _)) => {
                    counts[i] += 1;
                    attempts += 1
                }
                Err(e) if matches!(e.0, "exhausted" | "tape_exhausted") => break,
                Err(e) => return Err(e),
            }
        }
        Ok(serde_json::json!({"draws":attempts,"counts":counts}))
    }
    pub fn load(input: &[u8], format: Format) -> Result<Self> {
        Self::compile(decode(input, format)?)
    }
    pub fn compile(input: Value) -> Result<Self> {
        use sha2::{Digest, Sha256};
        let fingerprint = format!("{:x}", Sha256::digest(input.to_string()));
        let file: File =
            serde_json::from_value(input.clone()).map_err(|_| Diagnostic("invalid_scenario"))?;
        if file.schema != "antigem.rules/v1"
            || file.revision == 0
            || !label(&file.id)
            || !(1..=256).contains(&file.rules.len())
        {
            return Err(Diagnostic("invalid_scenario"));
        }
        if file.extensions.len() > 32
            || file
                .extensions
                .keys()
                .any(|n| !n.starts_with("x-") || !crate::session::name(n))
        {
            return Err(Diagnostic("invalid_extension_name"));
        }
        file.templates.validate()?;
        let mut expect = crate::conversation::Expect::default();
        if let Some(driver) = &file.driver {
            driver.validate(file.limits.turns)?;
            if let Some(value) = file._expect {
                expect =
                    serde_json::from_value(value).map_err(|_| Diagnostic("invalid_expectation"))?;
                if expect.external_calls != 0 {
                    return Err(Diagnostic("external_calls_disabled"));
                }
            }
            if file.limits.virtual_ms > 365 * 86_400_000
                || file.limits.private_spool_bytes > crate::generation::HARD_BYTES
            {
                return Err(Diagnostic("driver_limit"));
            }
        }
        let mut generators = BTreeMap::new();
        for (id, definition) in file.generators {
            if !label(&id) || generators.len() >= 64 {
                return Err(Diagnostic("generator_limit"));
            }
            generators.insert(
                id,
                std::sync::Arc::new(crate::generation::Program::compile(
                    definition,
                    file.limits.clone(),
                    file.seed,
                )?),
            );
        }
        let mut ids = BTreeSet::new();
        let mut fallback = false;
        let mut entries = vec![];
        let mut seen = BTreeMap::new();
        let mut terms = 0usize;
        let mut lint = vec![];
        for mut r in file.rules {
            for state in r.state.iter().chain(r.transition.iter().map(|t| &t.to)) {
                if file
                    .session
                    .as_ref()
                    .is_none_or(|f| !f.states.contains_key(state))
                {
                    return Err(Diagnostic("unknown_state"));
                }
            }
            if let Some(state) = r.state {
                let test = serde_json::json!({"field":"state","eq":state});
                r.when = Some(if let Some(old) = r.when.take() {
                    serde_json::json!({"all":[test,old]})
                } else {
                    test
                });
            }
            if !label(&r.id) || !ids.insert(r.id.clone()) {
                return Err(Diagnostic("invalid_rule_id"));
            }
            let guard = match &r.when {
                Some(source) if !r.catch_all => {
                    let key = source.to_string();
                    if let Some((prior, priority)) = seen.get(&key) {
                        let issue = if *priority == r.priority {
                            "overlapping_tie"
                        } else {
                            "shadowed"
                        };
                        lint.push(format!("{issue} {prior} {}", r.id));
                    } else {
                        seen.insert(key, (r.id.clone(), r.priority));
                    }
                    Some(Guard::compile(source)?)
                }
                None if r.catch_all && file.on_miss == OnMiss::Demo && !fallback => {
                    fallback = true;
                    None
                }
                _ => return Err(Diagnostic("unsafe_guard")),
            };
            let (variants, sequence) = match (r.actions, r.sequence) {
                (Some(a), None) if r.exhaustion == Exhaustion::Fail => {
                    (vec![variant(a, &file.templates)?], false)
                }
                (None, Some(s)) if (1..=128).contains(&s.len()) => (
                    s.into_iter()
                        .map(|a| variant(a, &file.templates))
                        .collect::<Result<Vec<_>>>()?,
                    true,
                ),
                _ => return Err(Diagnostic("invalid_sequence")),
            };
            if let Some(selection) = &r.selection {
                selection.validate(variants.len())?;
                if !sequence || r.exhaustion != Exhaustion::Fail {
                    return Err(Diagnostic("invalid_distribution"));
                }
            }
            for v in &variants {
                if let Some(id) = &v.generator
                    && (!generators.contains_key(id)
                        || !r.wire.calls.is_empty()
                        || r.wire.reasoning.is_some())
                {
                    return Err(Diagnostic("invalid_generator_reference"));
                }
            }
            terms += guard.as_ref().map_or(0, Guard::terms);
            if terms > 1024 {
                return Err(Diagnostic("guard_limit"));
            }
            r.wire.validate()?;
            entries.push(Entry {
                selection: r.selection,
                transition: r.transition,
                wire: r.wire,
                id: r.id,
                priority: r.priority,
                guard,
                variants,
                exhaustion: r.exhaustion,
                sequence,
            });
        }
        if (file.on_miss == OnMiss::Demo) != fallback {
            return Err(Diagnostic("missing_fallback"));
        }
        if let Some(session) = &file.session {
            session.validate(&ids)?
        }
        Ok(Self {
            source: input,
            fingerprint,
            limits: file.limits,
            driver: file.driver,
            expect,
            seed: file.seed,
            session: file.session,
            templates: file.templates,
            generators,
            id: file.id,
            revision: file.revision,
            entries,
            lint,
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
        self.scoped(provider, turn, position, consume, &Hints::default())
    }
    pub fn scoped(
        &self,
        provider: &str,
        turn: &Turn,
        position: &mut Position,
        consume: bool,
        hints: &Hints,
    ) -> Decision {
        let mut context = Context::new(provider, turn, hints);
        let mut captures = BTreeMap::new();
        let mut choice = Decision {
            draw: None,
            transition: None,
            generator: None,
            expansion: None,
            revision: self.revision,
            winner: None,
            reason: None,
            slot: None,
            candidates: vec![],
            plan: None,
            bindings: Bindings::default(),
            captures: vec![],
            wire: Default::default(),
        };
        let mut matched = vec![];
        let mut fallback = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let mut bindings = Bindings::default();
            let mut checks = vec![];
            let accepted = match &entry.guard {
                None => true,
                Some(g) => match g.evaluate(&mut context, &mut bindings, &mut checks) {
                    Ok(hit) => hit,
                    Err(e) => {
                        choice.reason = Some(e.0);
                        return choice;
                    }
                },
            };
            let failed = if accepted {
                None
            } else {
                checks.last().map(|d| d.field.clone())
            };
            let result = if !accepted {
                "mismatch"
            } else if entry.guard.is_none() {
                fallback = Some(index);
                "fallback_unused"
            } else {
                captures.insert(index, bindings);
                matched.push(index);
                "lower_priority"
            };
            choice.candidates.push(Reason {
                id: entry.id.clone(),
                priority: entry.priority,
                result,
                failed_field: failed,
                skipped: entry.guard.as_ref().map_or(0, Guard::terms) - checks.len(),
                checks,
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
        let visit = *position.0.get(&i).unwrap_or(&0);
        let slot = if let Some(selection) = &entry.selection {
            let key = crate::choice::Identity {
                scenario: &self.id,
                seed: hints.seed.unwrap_or(self.seed),
                rule: &entry.id,
                hints,
            };
            match selection.draw_validated(key, visit) {
                Ok((n, draw)) => {
                    choice.draw = Some(draw);
                    n
                }
                Err(err) => {
                    choice.reason = Some(err.0);
                    choice.candidates[i].result = "selection_failed";
                    return choice;
                }
            }
        } else {
            visit
        };
        let Some(reply) = entry.variants.get(slot) else {
            choice.reason = Some("exhausted");
            choice.candidates[i].result = "exhausted";
            return choice;
        };
        choice.bindings = captures.remove(&i).unwrap_or_default();
        choice.captures = choice.bindings.names();
        choice.transition = entry.transition.clone();
        choice.winner = Some(entry.id.clone());
        choice.candidates[i].result = "selected";
        choice.slot = entry.sequence.then_some(slot);
        choice.wire = entry.wire.clone();
        if choice.draw.as_ref().is_some_and(|draw| draw.refused) {
            choice.wire.output.mode = crate::dialects::OutputMode::Refusal;
            choice.wire.calls.clear();
        }
        if let Some(name) = &reply.generator {
            let program = self.generators[name].clone();
            choice.expansion = Some(program.preview());
            choice.generator = Some(program)
        }
        let mut value = reply.literal.clone();
        if let (Some(expr), ResponsePlan::Message { parts, .. }) = (&reply.expression, &mut value) {
            match self.templates.render(expr, &choice.bindings, slot) {
                Ok(rendered) => parts[0] = rendered,
                Err(e) => {
                    choice.reason = Some(e.0);
                    choice.candidates[i].result = "template_failed";
                    return choice;
                }
            }
        }
        choice.plan = Some(value);
        if entry.sequence && consume {
            let len = entry.variants.len();
            let next = if entry.selection.is_some() {
                visit.saturating_add(1)
            } else {
                match entry.exhaustion {
                    Exhaustion::Fail => slot + 1,
                    Exhaustion::RepeatLast => (slot + 1).min(len - 1),
                    Exhaustion::Cycle => (slot + 1) % len,
                }
            };
            position.0.insert(i, next);
        }
        choice
    }
}
