//! A repeatable test suite over the actual collection transport. Every matrix
//! row gets independent state. Only bounded verification data leaves the job.
use super::*;
mod check;
mod measure;
mod report;
mod run;
use check::{Expect, missing};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;
const VERSION: &str = "antigem.api-suite/v1";
const BUDGET: Diagnostic = Diagnostic("suite_budget");
const WRONG: Diagnostic = Diagnostic("suite_invalid");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    schema: String,
    id: String,
    environment: String,
    seed: u64,
    cases: Vec<Test>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Test {
    id: String,
    service: Option<String>,
    collection: Option<Value>,
    #[serde(default)]
    setup: Vec<Value>,
    #[serde(default)]
    steps: Vec<Value>,
    #[serde(default)]
    teardown: Vec<Value>,
    #[serde(default)]
    variables: Variables,
    #[serde(default)]
    assertions: BTreeMap<String, Expect>,
    matrix: Option<Value>,
    negative: Option<Negative>,
    #[serde(default)]
    retries: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Negative {
    step: String,
    code: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Shard {
    index: usize,
    total: usize,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    suite: Value,
    expected: u64,
    profile: Option<measure::Profile>,
    only: Option<String>,
    shard: Option<Shard>,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
}
struct Task {
    plan: Arc<Plan>,
    assertions: BTreeMap<String, Expect>,
    negative: Option<Negative>,
    retries: u8,
}
#[derive(Clone)]
struct Unit {
    id: String,
    index: usize,
    task: Arc<Task>,
}
struct Schedule {
    source: Value,
    pin: Value,
    view: Value,
    units: Vec<Unit>,
    profile: Option<measure::Profile>,
}

fn scenario(t: &Test, environment: &str) -> Result<Value> {
    if let Some(collection) = &t.collection {
        if t.service.is_some()
            || !t.steps.is_empty()
            || !t.setup.is_empty()
            || !t.teardown.is_empty()
            || !t.variables.is_empty()
        {
            return Err(WRONG);
        }
        return Ok(collection.clone());
    }
    if t.steps.is_empty() {
        return Err(WRONG);
    }
    let service = t.service.as_deref().ok_or(WRONG)?;
    let mut steps = vec![];
    for part in [&t.setup, &t.steps, &t.teardown] {
        for step in part {
            if !step.is_object()
                || step.get("next").is_some()
                || step.get("branch").is_some()
                || step["status"].is_null()
            {
                return Err(WRONG);
            }
        }
    }
    let names = |group: &[Value]| group.iter().map(|v| v["id"].clone()).collect::<Vec<_>>();
    steps.extend_from_slice(&t.setup);
    for (index, step) in t.steps.iter().enumerate() {
        let mut v = step.clone();
        if let Some(next) = t.steps.get(index + 1) {
            v["next"] = next["id"].clone()
        }
        steps.push(v)
    }
    steps.extend_from_slice(&t.teardown);
    Ok(
        json!({"schema":"antigem.collection/v1","id":t.id,"service":service,"start":t.steps[0]["id"],
        "environments":{(environment):{}},"variables":t.variables,"setup":names(&t.setup),"teardown":names(&t.teardown),"steps":steps}),
    )
}
fn schedule(s: &State, lab: &Lab, selection: Selection) -> Result<Schedule> {
    let Selection {
        suite,
        expected,
        only,
        shard,
        profile,
        bindings,
    } = selection;
    if suite.to_string().len() > 196608 {
        return Err(LIMIT);
    }
    let pin = client_runs::pin(s)?;
    if pin["revision"] != expected {
        return Err(STALE);
    }
    let spec: Definition = serde_json::from_value(suite.clone()).map_err(|_| WRONG)?;
    if spec.schema != VERSION
        || !identifier(&spec.id)
        || !identifier(&spec.environment)
        || spec.cases.is_empty()
        || spec.cases.len() > 48
        || only.is_some() && shard.is_some()
        || bindings.len() > 16
    {
        return Err(WRONG);
    }
    let part = shard.unwrap_or(Shard { index: 1, total: 1 });
    if !(1..=16).contains(&part.total) || !(1..=part.total).contains(&part.index) {
        return Err(WRONG);
    }
    let mut ids = BTreeSet::new();
    let mut all = vec![];
    let mut steps = 0;
    let mut writes = 0;
    let mut desk = lab.collections.lock().unwrap();
    desk.sweep();
    for t in spec.cases {
        if !identifier(&t.id) || !ids.insert(t.id.clone()) || t.retries > 2 {
            return Err(WRONG);
        }
        let collection = scenario(&t, &spec.environment)?;
        let handle = collection["binding"]
            .as_str()
            .and_then(|a| bindings.get(a))
            .cloned();
        let plan = prepare(
            s,
            &desk,
            Batch {
                collection,
                environment: spec.environment.clone(),
                expected,
                rows: t.matrix,
                csv: None,
                handle,
                keep_runs: false,
                fork: None,
                interrupt_after: None,
                select: vec![],
            },
        )?;
        for (id, v) in &t.assertions {
            v.check(plan.collection.step(id)?)?
        }
        if let Some(n) = &t.negative {
            plan.collection.step(&n.step)?;
            if !matches!(
                n.code.as_str(),
                "status"
                    | "header"
                    | "privacy"
                    | "min_ms"
                    | "max_ms"
                    | "bytes"
                    | "chunks"
                    | "digest"
                    | "frames"
                    | "stream_incomplete"
                    | "json"
                    | "body"
                    | "absence"
                    | "schema"
                    | "data"
                    | "receipt"
                    | "receipt_mismatch"
                    | "unexpected_write"
                    | "assertion"
            ) {
                return Err(WRONG);
            }
        }
        let mutating = plan
            .collection
            .steps
            .iter()
            .filter(|s| !matches!(s.request.method.as_str(), "GET" | "HEAD" | "OPTIONS"))
            .count();
        if mutating > 0 && t.retries > 0 {
            return Err(WRONG);
        }
        let count = plan.indices.len();
        steps += plan.collection.steps.len() * count;
        writes += mutating * count;
        if count + all.len() > 64 || steps > 256 {
            return Err(LIMIT);
        }
        let task = Arc::new(Task {
            plan: Arc::new(plan),
            assertions: t.assertions,
            negative: t.negative,
            retries: t.retries,
        });
        for index in 0..count {
            let id = format!("{}-{index}", t.id);
            let ticket = digest(&json!([spec.seed, id]));
            all.push((
                ticket,
                Unit {
                    id,
                    index,
                    task: task.clone(),
                },
            ))
        }
    }
    drop(desk);
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let total = all.len();
    let mut units = vec![];
    for (i, (_, row)) in all.into_iter().enumerate() {
        if only.as_ref().is_some_and(|id| id != &row.id) || i % part.total + 1 != part.index {
            continue;
        }
        units.push(row)
    }
    if units.is_empty() {
        return Err(WRONG);
    }
    let order = units.iter().map(|u| &u.id).collect::<Vec<_>>();
    let profiles = units
        .iter()
        .map(|u| &u.task.plan.fingerprint)
        .collect::<Vec<_>>();
    let suite_hash = digest(&suite);
    let review = digest(&json!([suite_hash, pin, profiles, order, part, profile]));
    if let Some(p) = &profile {
        p.check(&units, s)?
    }
    let filter = only
        .as_ref()
        .map(|v| format!("--only {v}"))
        .unwrap_or_else(|| format!("--shard {}/{}", part.index, part.total));
    let mut command =
        format!("antigem-mock suite READY SUITE.json --expected {expected} {filter} --format json");
    if profile.is_some() {
        command.push_str(" --profile PROFILE.json")
    }
    let factor = profile.as_ref().map_or(1, |p| p.lanes * p.waves);
    let view = json!({"schema":VERSION,"suite":spec.id,"digest":suite_hash,"review":review,"order":order,
        "selected":units.len()*factor,"available":total,"profile":profile,"environment":spec.environment,"seed":spec.seed,
        "revision":expected,"pin":pin,"writes_in_suite":writes,"steps_in_suite":steps,"shard":part,
        "only":only,"reset":"new run per attempt","command":command});
    Ok(Schedule {
        source: suite,
        pin,
        view,
        units,
        profile,
    })
}
#[derive(Default)]
pub(in crate::server::client) struct Desk {
    serial: u64,
    jobs: BTreeMap<u64, Job>,
}
struct Signal {
    stopped: AtomicBool,
    wake: Notify,
}
impl Signal {
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wake.notify_waiters();
        self.wake.notify_one()
    }
}
struct Job {
    source: Value,
    report: Value,
    signal: Arc<Signal>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.signal.stop()
    }
}
impl Desk {
    pub fn clear(&mut self) {
        self.jobs.clear()
    }
    fn start(&mut self, s: &Arc<State>, lab: &Arc<Lab>, plan: Schedule) -> Result<Value> {
        if self
            .jobs
            .values()
            .filter(|v| v.report["state"] == "running")
            .count()
            >= 2
        {
            return Err(LIMIT);
        }
        if self.jobs.len() >= 8 {
            let id = *self
                .jobs
                .iter()
                .find(|(_, v)| v.report["state"] != "running")
                .ok_or(LIMIT)?
                .0;
            self.jobs.remove(&id);
        }
        self.serial += 1;
        let id = self.serial;
        let mut report = plan.view.clone();
        let signal = Arc::new(Signal {
            stopped: AtomicBool::new(false),
            wake: Notify::new(),
        });
        report["state"] = json!("running");
        report["id"] = json!(id);
        report["completed"] = json!(0);
        report["results"] = json!([]);
        report["passed"] = json!(false);
        self.jobs.insert(
            id,
            Job {
                source: plan.source.clone(),
                report: report.clone(),
                signal: signal.clone(),
            },
        );
        tokio::spawn(run::launch(s.clone(), lab.clone(), plan, id, signal));
        Ok(report)
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "client_suite_template")]
    Template { name: String },
    #[serde(rename = "client_suite_boundary")]
    Boundary {
        service: String,
        path: String,
        schema: Value,
        sample: Value,
    },
    #[serde(rename = "client_suite_validate")]
    Validate { batch: Selection },
    #[serde(rename = "client_suite_run")]
    Run { batch: Selection, reviewed: String },
    #[serde(rename = "client_suite_status")]
    Status { id: u64 },
    #[serde(rename = "client_suite_restore")]
    Restore { id: u64 },
    #[serde(rename = "client_suite_cancel")]
    Cancel { id: u64 },
    #[serde(rename = "client_suite_compare")]
    Compare { first: u64, second: u64 },
    #[serde(rename = "client_suite_report")]
    Report { id: u64, format: String },
}
pub(in crate::server::client) fn proposal(s: &State, lab: &Lab, op: &Value) -> Result<Value> {
    let batch = serde_json::from_value(op["batch"].clone()).map_err(|_| WRONG)?;
    let plan = schedule(s, lab, batch)?;
    if op["reviewed"] != plan.view["review"] {
        return Err(STALE);
    }
    Ok(json!({"action":"client_suite_run","plan":plan.view}))
}
pub(in crate::server::client) fn command(
    s: &Arc<State>,
    lab: &Arc<Lab>,
    input: Value,
) -> Result<Value> {
    let command: Action = serde_json::from_value(input).map_err(|_| WRONG)?;
    match command {
        Action::Template { name } => {
            let bytes: &[u8] = match name.as_str() {
                "shop" => include_bytes!("../../../../../../../../examples/service-suite.json"),
                "inventory" => {
                    include_bytes!("../../../../../../../../examples/service-suite-inventory.json")
                }
                _ => return Err(WRONG),
            };
            Ok(json!({"suite":mock_core::decode(bytes,Format::Json)?}))
        }
        Action::Boundary {
            service,
            path,
            schema,
            sample,
        } => {
            if !identifier(&service)
                || !path.starts_with('/')
                || path.len() > 256
                || !path[1..].split('/').all(identifier)
            {
                return Err(WRONG);
            }
            plan::literal(&sample)?;
            plan::literal(&schema)?;
            let mut generated = client_runs::boundary(&schema, sample)?;
            let mut cases = vec![];
            for (i, row) in generated["cases"]
                .as_array_mut()
                .ok_or(WRONG)?
                .iter_mut()
                .enumerate()
            {
                cases.push(json!({"id":format!("boundary{i}"),"service":service,"steps":[{"id":"post","status":null,
                    "request":{"method":"POST","url":path,"body":{"kind":"json","value":row["value"].take()}}}]}))
            }
            Ok(json!({"review_required":true,"variants":generated["cases"],
                "suite":{"schema":VERSION,"environment":"local","id":"boundaries","seed":137,"cases":cases}}))
        }
        Action::Validate { batch } => Ok(schedule(s, lab, batch)?.view),
        Action::Run { batch, reviewed } => {
            let plan = schedule(s, lab, batch)?;
            if plan.view["review"] != reviewed {
                return Err(STALE);
            }
            lab.suites.lock().unwrap().start(s, lab, plan)
        }
        Action::Compare { first, second } => {
            let desk = lab.suites.lock().unwrap();
            measure::compare(
                &desk.jobs.get(&first).ok_or(MISSING)?.report,
                &desk.jobs.get(&second).ok_or(MISSING)?.report,
            )
        }
        Action::Status { id }
        | Action::Restore { id }
        | Action::Cancel { id }
        | Action::Report { id, .. } => {
            let desk = lab.suites.lock().unwrap();
            let job = desk.jobs.get(&id).ok_or(MISSING)?;
            match command {
                Action::Restore { .. } => Ok(
                    json!({"suite":job.source,"digest":job.report["digest"],"profile":job.report["profile"],"enabled":false}),
                ),
                Action::Cancel { .. } => {
                    if job.report["state"] != "running" {
                        return Err(STALE);
                    }
                    job.signal.stop();
                    Ok(json!({"id":id,"stopping":true}))
                }
                Action::Report { format, .. } => report::render(&job.report, &format),
                _ => Ok(job.report.clone()),
            }
        }
    }
}
