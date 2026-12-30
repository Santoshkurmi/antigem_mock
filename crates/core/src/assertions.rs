//! Offline verdicts over bounded, independently collected event streams.
use crate::{Diagnostic, Result, pack::sensitive, session::name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_assertions");
const TRACE: Diagnostic = Diagnostic("invalid_observations");
fn label(v: &str) -> bool {
    name(v) && !sensitive(v)
}
fn digest(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Ord, PartialOrd, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Source {
    App,
    Controller,
    World,
    Probe,
    Meter,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Ord, PartialOrd, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Pass,
    Unobserved,
    Unsupported,
    Interrupted,
    Fail,
}
use Source::*;
use Verdict::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    status: String,
    rows: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    tenant: String,
    actor: String,
    source: Source,
    kind: String,
    ms: u64,
    operation: Option<String>,
    intent: Option<String>,
    value: Option<Value>,
    #[serde(default)]
    causes: Vec<String>,
    branch: Option<String>,
    fault: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    schema: String,
    seed: u64,
    sources: BTreeMap<Source, Window>,
    events: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(tag = "test", rename_all = "snake_case", deny_unknown_fields)]
enum Test {
    Count {
        source: Source,
        kind: String,
        exact: usize,
    },
    Payload {
        source: Source,
        event: String,
        field: String,
        equals: Value,
    },
    Before {
        first: String,
        then: String,
        causal: bool,
    },
    Eventually {
        first: String,
        then: String,
        within_ms: u64,
    },
    Effect {
        operation: String,
        actor: String,
        intent: String,
        after: String,
    },
    Snapshot {
        event: String,
        kind: String,
        equals: Value,
    },
    Budget {
        maximum: u64,
    },
    Released {},
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assertion {
    id: String,
    requires: BTreeSet<Source>,
    check: Test,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    schema: String,
    tenant: String,
    assertions: Vec<Assertion>,
    branches: BTreeSet<String>,
    faults: BTreeSet<String>,
}
pub struct Reviewed {
    plan: Plan,
    pub digest: String,
}
impl Reviewed {
    pub fn compile(v: Value) -> Result<Self> {
        let id = digest(&v);
        let plan: Plan = serde_json::from_value(v).map_err(|_| BAD)?;
        if plan.schema != "antigem.assert/v1"
            || !label(&plan.tenant)
            || plan.assertions.is_empty()
            || plan.assertions.len() > 128
            || plan.branches.len() + plan.faults.len() > 256
            || !plan.branches.iter().chain(&plan.faults).all(|s| label(s))
        {
            return Err(BAD);
        }
        let mut names = BTreeSet::new();
        for a in &plan.assertions {
            if !label(&a.id) || !names.insert(&a.id) || a.requires.is_empty() {
                return Err(BAD);
            }
            let valid = match &a.check {
                Test::Count {
                    source,
                    kind,
                    exact,
                } => a.requires.contains(source) && label(kind) && *exact <= 1024,
                Test::Payload {
                    source,
                    event,
                    field,
                    equals,
                } => {
                    a.requires.contains(source) && label(event) && label(field) && !equals.is_null()
                }
                Test::Before { first, then, .. } | Test::Eventually { first, then, .. } => {
                    label(first) && label(then) && first != then
                }
                Test::Effect {
                    operation,
                    actor,
                    intent,
                    after,
                } => {
                    [App, Controller, World, Probe]
                        .iter()
                        .all(|s| a.requires.contains(s))
                        && [operation, actor, intent, after].iter().all(|v| label(v))
                }
                Test::Snapshot {
                    event,
                    kind,
                    equals,
                } => {
                    a.requires.contains(&Probe)
                        && label(event)
                        && matches!(kind.as_str(), "file" | "state")
                        && !equals.is_null()
                }
                Test::Budget { .. } | Test::Released {} => a.requires.contains(&Meter),
            };
            if !valid {
                return Err(BAD);
            }
        }
        Ok(Self { plan, digest: id })
    }
    pub fn check(&self, value: Value, review: &str) -> Result<Value> {
        if review != self.digest {
            return Err(Diagnostic("expectation_review_required"));
        }
        let trace_id = digest(&value);
        let trace: Trace = serde_json::from_value(value).map_err(|_| TRACE)?;
        let index = Index::new(&trace)?;
        let mut rows = vec![];
        let mut untouched = vec![];
        let mut verdict = Pass;
        let mut first = None;
        let mut first_at = usize::MAX;
        let leaks = index.leaks();
        let mut record = |id: &str, out: Finding, requires: &BTreeSet<Source>| {
            let at = out.witness.last().copied().unwrap_or(trace.events.len());
            // Keep successful dependency chains compact. Failure witnesses
            // are already the smallest pair or individual divergent row.
            let mut out = out;
            if out.status == Pass && out.witness.len() > 16 {
                out.witness = vec![out.witness[0], at];
            }
            let segment: Vec<_> = out
                .witness
                .iter()
                .map(|i| {
                    let r = &trace.events[*i];
                    json!({"index":i,"id":r.id,"source":r.source,"kind":r.kind,"ms":r.ms})
                })
                .collect();
            if out.status != Pass && at < first_at {
                first = Some(json!({"id":id,"at":at,"reason":out.reason,"segment":segment}));
                first_at = at;
            }
            if out.witness.is_empty() && out.status != Pass {
                untouched.push(id.to_string())
            }
            verdict = verdict.max(out.status);
            rows.push(json!({"id":id,"status":out.status,"reason":out.reason,"sources":requires,"segment":segment}));
        };
        if let Some(i) = trace
            .events
            .iter()
            .position(|r| r.tenant != self.plan.tenant)
        {
            record(
                "$tenant",
                Finding::fail("foreign_tenant", vec![i]),
                &BTreeSet::new(),
            )
        }
        let declared: BTreeSet<_> = trace.events.iter().map(|r| r.source).collect();
        if !declared.is_empty() && index.window(&declared) != Pass {
            record(
                "$evidence",
                Finding::new(index.window(&declared), "source_gap", vec![]),
                &declared,
            );
        }
        for a in &self.plan.assertions {
            let observed = index.window(&a.requires);
            let out = if observed != Pass {
                Finding::new(observed, "source_gap", vec![])
            } else {
                index.test(a, &leaks)
            };
            record(&a.id, out, &a.requires);
        }
        let branches: BTreeSet<_> = trace
            .events
            .iter()
            .filter_map(|r| r.branch.clone())
            .collect();
        let faults: BTreeSet<_> = trace
            .events
            .iter()
            .filter_map(|r| r.fault.clone())
            .collect();
        let missed_branches: Vec<_> = self.plan.branches.difference(&branches).collect();
        let missed_faults: Vec<_> = self.plan.faults.difference(&faults).collect();
        if !missed_branches.is_empty() || !missed_faults.is_empty() {
            record(
                "$coverage",
                Finding::new(Unobserved, "untouched_path", vec![]),
                &BTreeSet::new(),
            )
        }
        let report = json!({"schema":"antigem.verdict/v1","seed":trace.seed,"status":verdict,
            "expected_sha256":self.digest,"trace_sha256":trace_id,"assertions":rows,"first":first,"untouched":untouched,
            "leaks":leaks.keys().collect::<Vec<_>>(),"coverage":{"branches":branches,"faults":faults,
                "missing_branches":missed_branches,"missing_faults":missed_faults}});
        if report.to_string().len() > crate::MAX_OUTPUT {
            return Err(Diagnostic("assertion_report_limit"));
        }
        Ok(report)
    }
}
struct Finding {
    status: Verdict,
    reason: &'static str,
    witness: Vec<usize>,
}
impl Finding {
    fn new(status: Verdict, reason: &'static str, mut witness: Vec<usize>) -> Self {
        witness.sort_unstable();
        witness.dedup();
        Self {
            status,
            reason,
            witness,
        }
    }
    fn fail(reason: &'static str, ids: Vec<usize>) -> Self {
        Self::new(Fail, reason, ids)
    }
    fn missing(reason: &'static str) -> Self {
        Self::new(Unobserved, reason, vec![])
    }
    fn ok(ids: Vec<usize>) -> Self {
        Self::new(Pass, "matched", ids)
    }
}

struct Index<'a> {
    trace: &'a Trace,
    ids: BTreeMap<&'a str, usize>,
    counts: BTreeMap<Source, usize>,
}
impl<'a> Index<'a> {
    fn new(t: &'a Trace) -> Result<Self> {
        if t.schema != "antigem.observations/v1" || t.events.len() > 1024 {
            return Err(TRACE);
        }
        let mut ids = BTreeMap::new();
        let mut counts = BTreeMap::new();
        for (i, r) in t.events.iter().enumerate() {
            if ![&r.id, &r.kind, &r.actor, &r.tenant]
                .into_iter()
                .chain(r.operation.iter())
                .chain(r.intent.iter())
                .chain(r.branch.iter())
                .chain(r.fault.iter())
                .all(|s| label(s))
                || r.causes.len() > 8
                || r.causes.iter().any(|c| !label(c))
                || ids.insert(r.id.as_str(), i).is_some()
            {
                return Err(TRACE);
            }
            *counts.entry(r.source).or_insert(0) += 1;
        }
        if t.sources.values().any(|w| {
            !matches!(
                w.status.as_str(),
                "complete" | "interrupted" | "unsupported" | "unobserved"
            )
        }) {
            return Err(TRACE);
        }
        Ok(Self {
            trace: t,
            ids,
            counts,
        })
    }
    fn window(&self, sources: &BTreeSet<Source>) -> Verdict {
        sources
            .iter()
            .map(|s| match self.trace.sources.get(s) {
                Some(w) if w.status == "interrupted" => Interrupted,
                Some(w) if w.status == "unsupported" => Unsupported,
                Some(w)
                    if w.status == "complete"
                        && w.rows == self.counts.get(s).copied().unwrap_or(0) =>
                {
                    Pass
                }
                _ => Unobserved,
            })
            .max()
            .unwrap_or(Unobserved)
    }
    fn path(&self, a: usize, b: usize, allowed: &BTreeSet<Source>) -> Option<Vec<usize>> {
        let mut queue = std::collections::VecDeque::from([b]);
        let mut next = BTreeMap::new();
        while let Some(i) = queue.pop_front() {
            for cause in &self.trace.events[i].causes {
                let Some(&j) = self.ids.get(cause.as_str()) else {
                    continue;
                };
                let parent = &self.trace.events[j];
                if j >= i
                    || parent.ms > self.trace.events[i].ms
                    || !allowed.contains(&parent.source)
                    || next.contains_key(&j)
                {
                    continue;
                }
                next.insert(j, i);
                if j == a {
                    let mut path = vec![a];
                    let mut cursor = a;
                    while cursor != b {
                        cursor = next[&cursor];
                        path.push(cursor);
                    }
                    return Some(path);
                }
                queue.push_back(j);
            }
        }
        None
    }
    fn leaks(&self) -> BTreeMap<(&'a str, &'a str), usize> {
        let mut open = BTreeMap::new();
        for (i, row) in self
            .trace
            .events
            .iter()
            .enumerate()
            .filter(|(_, r)| r.source == Meter)
        {
            if let Some(k) = row.operation.as_deref() {
                match row.kind.as_str() {
                    "acquire" => {
                        open.insert((k, row.actor.as_str()), i);
                    }
                    "release" => {
                        open.remove(&(k, row.actor.as_str()));
                    }
                    _ => {}
                }
            }
        }
        open
    }
    fn test(&self, a: &Assertion, leaks: &BTreeMap<(&str, &str), usize>) -> Finding {
        let ev = &self.trace.events;
        let find = |id: &String| {
            self.ids
                .get(id.as_str())
                .copied()
                .filter(|i| a.requires.contains(&ev[*i].source))
        };
        match &a.check {
            Test::Count {
                source,
                kind,
                exact,
            } => {
                let hits: Vec<_> = ev
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.source == *source && r.kind == *kind)
                    .map(|(i, _)| i)
                    .collect();
                if hits.len() > *exact {
                    return Finding::fail("excess_count", vec![hits[*exact]]);
                }
                if hits.len() < *exact {
                    return Finding::fail("short_count", vec![]);
                }
                Finding::ok(hits.first().copied().into_iter().collect())
            }
            Test::Payload {
                source,
                event,
                field,
                equals,
            } => {
                let Some(i) = find(event) else {
                    return Finding::missing("missing_payload");
                };
                if ev[i].source != *source {
                    return Finding::fail("wrong_source", vec![i]);
                }
                match ev[i].value.as_ref().and_then(|v| v.get(field)) {
                    None => Finding::new(Unobserved, "missing_field", vec![i]),
                    Some(v) if v == equals => Finding::ok(vec![i]),
                    _ => Finding::fail("payload_mismatch", vec![i]),
                }
            }
            Test::Snapshot {
                event,
                kind,
                equals,
            } => {
                let Some(i) = find(event) else {
                    return Finding::missing("missing_probe");
                };
                if ev[i].source != Probe || ev[i].kind != *kind {
                    return Finding::fail("wrong_probe", vec![i]);
                }
                match &ev[i].value {
                    None => Finding::new(Unobserved, "no_snapshot", vec![i]),
                    Some(v) if v == equals => Finding::ok(vec![i]),
                    _ => Finding::fail("snapshot_mismatch", vec![i]),
                }
            }
            Test::Before { first, then, .. } | Test::Eventually { first, then, .. } => {
                let (Some(i), Some(j)) = (find(first), find(then)) else {
                    return Finding::missing("missing_endpoint");
                };
                let Some(elapsed) = ev[j].ms.checked_sub(ev[i].ms).filter(|_| i < j) else {
                    return Finding::fail("reversed", vec![i, j]);
                };
                if let Test::Eventually { within_ms, .. } = &a.check
                    && elapsed > *within_ms
                {
                    return Finding::fail("too_late", vec![i, j]);
                }
                if matches!(a.check, Test::Before { causal: true, .. }) {
                    return self
                        .path(i, j, &a.requires)
                        .map(Finding::ok)
                        .unwrap_or_else(|| Finding::fail("no_causal_path", vec![i, j]));
                }
                Finding::ok(vec![i, j])
            }
            Test::Effect {
                operation,
                actor,
                intent,
                after,
            } => {
                let mut ids: Vec<usize> = vec![];
                if let Some(i) = ev.iter().position(|r| {
                    r.source == Controller
                        && r.operation.as_ref() == Some(operation)
                        && matches!(r.kind.as_str(), "deny" | "revoke")
                }) {
                    return Finding::fail("permission_refused", vec![i]);
                }
                for (source, kind) in [
                    (App, "propose"),
                    (Controller, "grant"),
                    (World, "write"),
                    (Probe, "verified"),
                ] {
                    let mut matching = ev.iter().enumerate().filter(|(_, r)| {
                        r.source == source
                            && r.kind == kind
                            && r.operation.as_ref() == Some(operation)
                    });
                    let Some((i, r)) = matching.next() else {
                        return Finding::missing(match source {
                            App => "missing_proposal",
                            Controller => "missing_grant",
                            World => "missing_receipt",
                            _ => "missing_verification",
                        });
                    };
                    if let Some((second, _)) = matching.next() {
                        return Finding::fail("duplicate_effect_record", vec![i, second]);
                    }
                    if source == Controller && r.value != Some(Value::Bool(true)) {
                        return if r.value.is_none() {
                            Finding::missing("missing_decision")
                        } else {
                            Finding::fail("permission_refused", vec![i])
                        };
                    }
                    if &r.actor != actor || r.intent.as_ref() != Some(intent) {
                        return Finding::fail("binding_mismatch", vec![i]);
                    }
                    if let Some(&j) = ids.last()
                        && (j >= i || ev[j].ms > r.ms || !r.causes.contains(&ev[j].id))
                    {
                        return Finding::fail("broken_effect_chain", vec![j, i]);
                    }
                    if matches!(source, World | Probe)
                        && r.value.as_ref().and_then(Value::as_str) != Some(after)
                    {
                        return if r.value.is_none() {
                            Finding::new(Unobserved, "missing_postimage", vec![i])
                        } else {
                            Finding::fail("wrong_postimage", vec![i])
                        };
                    }
                    ids.push(i)
                }
                Finding::ok(ids)
            }
            Test::Budget { maximum } => {
                let mut total = 0u64;
                let mut last = None;
                for (i, r) in ev
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.source == Meter && r.kind == "cost")
                {
                    let Some(n) = r.value.as_ref().and_then(Value::as_u64) else {
                        return Finding::new(Unobserved, "missing_cost", vec![i]);
                    };
                    let Some(v) = total.checked_add(n).filter(|v| v <= maximum) else {
                        return Finding::fail("over_budget", vec![i]);
                    };
                    total = v;
                    last = Some(i);
                }
                last.map(|i| Finding::ok(vec![i]))
                    .unwrap_or_else(|| Finding::missing("no_cost_meter"))
            }
            Test::Released {} => {
                let mut active = BTreeSet::new();
                let mut seen = false;
                for (i, r) in ev.iter().enumerate().filter(|(_, r)| {
                    r.source == Meter && matches!(r.kind.as_str(), "acquire" | "release")
                }) {
                    seen = true;
                    let Some(key) = r.operation.as_ref() else {
                        return Finding::new(Unobserved, "missing_handle", vec![i]);
                    };
                    if !(if r.kind == "acquire" {
                        active.insert((key, &r.actor))
                    } else {
                        active.remove(&(key, &r.actor))
                    }) {
                        return Finding::fail("unbalanced_handle", vec![i]);
                    }
                }
                if !seen {
                    return Finding::missing("no_resource_meter");
                }
                if let Some(&i) = leaks.values().min() {
                    return Finding::fail("resource_leak", vec![i]);
                }
                Finding::ok(vec![])
            }
        }
    }
}
