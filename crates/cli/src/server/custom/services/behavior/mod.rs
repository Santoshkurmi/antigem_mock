use super::*;
use hyper::HeaderMap;
use mock_core::matching::{Bindings, Context, Guard, Hints};
mod compose;
mod send;
use compose::Response;
pub(in crate::server) use send::schedule;
pub(super) use send::{Delivery, Monitor};
pub(super) const TIE: Diagnostic = Diagnostic("branch_conflict");
pub(super) const EXHAUSTED: Diagnostic = Diagnostic("sequence_exhausted");
pub(super) const NO_MATCH: Diagnostic = Diagnostic("branch_miss");
const BAD_PLAN: Diagnostic = Diagnostic("invalid_behavior");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    #[serde(default)]
    seed: u64,
    branches: Vec<Branch>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Branch {
    id: String,
    #[serde(default)]
    priority: i32,
    when: Option<Value>,
    #[serde(default)]
    mode: Mode,
    choices: Vec<Response>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Fixed,
    Sequence,
    Cycle,
    Weighted,
}

struct Candidate {
    instruction: Branch,
    guard: Option<Guard>,
}
pub(super) struct Program {
    seed: u64,
    candidates: Vec<Candidate>,
}
pub(super) struct ResultPlan {
    pub problem: Option<Value>,
    pub status: u16,
    pub mime: &'static str,
    pub payload: Vec<u8>,
    pub action: Action,
}
pub(super) struct Action {
    pub branch: String,
    pub headers: BTreeMap<String, String>,
    pub timing: Delivery,
    pub details: Value,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(super) struct SampleHints {
    turn: u32,
    attempt: u32,
    seed: Option<u64>,
    actor: Option<String>,
    run: Option<String>,
    last_rule: Option<String>,
    time_ms: u64,
}
#[derive(Default)]
pub(super) struct Log {
    pub turn: u32,
    pub last: String,
}
pub(super) type Histories = BTreeMap<uploads::Owner, BTreeMap<String, Log>>;
pub(super) enum Session<'a> {
    Preview(&'a SampleHints),
    Live(&'a Hints, Option<&'a BTreeMap<String, Log>>),
}
impl Session<'_> {
    fn hints(&self, route: &str) -> Result<Hints> {
        let mut h = match self {
            Self::Preview(sample) => {
                if sample.turn > 1000000
                    || sample.attempt > 1000000
                    || [&sample.run, &sample.actor, &sample.last_rule]
                        .into_iter()
                        .flatten()
                        .any(|s| !safe(s))
                {
                    return Err(BAD_PLAN);
                }
                Hints {
                    turn: sample.turn.max(1),
                    attempt: sample.attempt.max(1),
                    seed: sample.seed,
                    run: sample.run.clone(),
                    actor: sample.actor.clone(),
                    last_rule: sample.last_rule.clone(),
                    time_ms: sample.time_ms,
                    ..Default::default()
                }
            }
            Self::Live(hints, history) => {
                let mut h = (*hints).clone();
                if let Some(log) = history.and_then(|store| store.get(route)) {
                    h.turn = log.turn.checked_add(1).ok_or(LIMIT)?;
                    h.last_rule = Some(log.last.clone());
                } else {
                    h.turn = 1
                }
                h
            }
        };
        h.route = Some(route.to_owned());
        Ok(h)
    }
}

fn draw(seed: u64, h: &Hints, id: &str, purpose: &str) -> u64 {
    let digest = Sha256::digest(
        json!([
            seed, h.route, h.run, h.actor, h.turn, h.attempt, id, purpose
        ])
        .to_string()
        .as_bytes(),
    );
    u64::from_be_bytes(digest[..8].try_into().unwrap())
}

impl Program {
    pub fn compile(
        source: &Value,
        names: &BTreeSet<&str>,
        checked: bool,
        method: &str,
    ) -> Result<Self> {
        let Source { seed, branches } =
            serde_json::from_value(source.clone()).map_err(|_| BAD_PLAN)?;
        if !(1..=24).contains(&branches.len()) {
            return Err(LIMIT);
        }
        let mut seen = BTreeSet::new();
        let mut candidates = vec![];
        let mut terms = 0;
        for branch in branches {
            if !safe(&branch.id)
                || !seen.insert(branch.id.clone())
                || !(1..=32).contains(&branch.choices.len())
                || matches!(branch.mode, Mode::Fixed) && branch.choices.len() != 1
            {
                return Err(BAD_PLAN);
            }
            let mut fields = names.clone();
            let (guard, captures) = if let Some(test) = &branch.when {
                let (guard, captures) = Guard::service(test)?;
                terms += guard.terms();
                if terms > 128 {
                    return Err(LIMIT);
                }
                (Some(guard), captures)
            } else {
                (None, BTreeSet::new())
            };
            for name in &captures {
                if !fields.insert(name) {
                    return Err(COLLISION);
                }
            }
            for option in &branch.choices {
                if option.delivery.manual && method == "HEAD" {
                    return Err(BAD_PLAN);
                }
                if option.etag && !matches!(method, "GET" | "HEAD") {
                    return Err(BAD_PLAN);
                }
                option.validate(&fields, checked)?;
            }
            candidates.push(Candidate {
                instruction: branch,
                guard,
            });
        }
        Ok(Self { seed, candidates })
    }

    pub fn render(
        &self,
        route: &Route,
        vars: &BTreeMap<String, Value>,
        origins: &BTreeMap<String, Value>,
        session: &Session<'_>,
        headers: &HeaderMap,
    ) -> Result<ResultPlan> {
        let h = session.hints(&route.id)?;
        let mut values = json!(vars);
        // Optional bindings render null, but existence predicates need actual absence.
        for (name, info) in origins {
            if info["shape"] == "missing" {
                values.as_object_mut().unwrap().remove(name);
            }
        }
        let mut context = Context::service(&values, &h);
        let mut matched = None;
        let mut tie = false;
        let mut evidence = vec![];
        for entry in &self.candidates {
            let b = &entry.instruction;
            let mut bindings = Bindings::default();
            let mut details = vec![];
            let pass = if let Some(guard) = &entry.guard {
                guard.evaluate(&mut context, &mut bindings, &mut details)?
            } else {
                true
            };
            let skipped = entry
                .guard
                .as_ref()
                .map_or(0, Guard::terms)
                .saturating_sub(details.len());
            evidence.push(json!({"id":b.id,"priority":b.priority,"matched":pass,"tested":details,"skipped":skipped}));
            if pass {
                match matched {
                    Some((p, _, _)) if p > b.priority => (),
                    Some((p, _, _)) if p == b.priority => tie = true,
                    _ => {
                        matched = Some((b.priority, b, bindings));
                        tie = false
                    }
                }
            }
        }
        let rejected = |status: u16, reason: Diagnostic| {
            let error = json!({"error":{"code":reason.0}});
            Ok(ResultPlan {
                status,
                problem: Some(error.clone()),
                mime: "application/json",
                payload: error.to_string().into_bytes(),
                action: Action {
                    branch: String::new(),
                    headers: BTreeMap::new(),
                    timing: Delivery::default(),
                    details: json!({"reason":reason.0,"turn":h.turn,"candidates":evidence}),
                },
            })
        };
        if tie {
            return rejected(409, TIE);
        }
        let Some((_, winner, bindings)) = matched else {
            return rejected(404, NO_MATCH);
        };
        let seed = h.seed.unwrap_or(self.seed);
        let slot = (h.turn - 1) as usize;
        let options = &winner.choices;
        let index = match winner.mode {
            Mode::Fixed => 0,
            Mode::Sequence => slot,
            Mode::Cycle => slot % options.len(),
            Mode::Weighted => {
                let total = options.iter().map(|v| v.weight as u64).sum::<u64>();
                let mut chosen = draw(seed, &h, &winner.id, "choice") % total;
                options
                    .iter()
                    .position(|v| {
                        if chosen < u64::from(v.weight) {
                            true
                        } else {
                            chosen -= u64::from(v.weight);
                            false
                        }
                    })
                    .ok_or(BAD_PLAN)?
            }
        };
        let Some(response) = options.get(index) else {
            return rejected(410, EXHAUSTED);
        };
        let mut variables = vars.clone();
        for name in bindings.names() {
            if let Some(v) = bindings.get(&name) {
                variables.insert(name, v.clone());
            }
        }
        let mut result =
            response.render(&variables, headers, draw(seed, &h, &winner.id, "jitter"))?;
        result.action.branch = winner.id.clone();
        result.action.details = json!({"branch":winner.id,"choice":index,"candidates":evidence,
            "turn":h.turn,"attempt":h.attempt,"seed":seed,"captures":bindings.names(),
            "cost":result.action.timing.cost(result.payload.len())?});
        Ok(result)
    }
}
