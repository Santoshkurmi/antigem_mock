//! Local collection runs. Public definitions are reusable, all job and grant
//! state belongs to exactly one client and one server instance.
use super::*;
use crate::server::{
    auth::random_id,
    services::client_runs::{self, CaseRun, Source},
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
mod dataset;
mod exchange;
mod plan;
mod runner;
use dataset::Variables;
use plan::{BAD, Check, Collection, MISSING_VALUE, Scheme, Selector, Step, compile, identifier};
use runner::Work;
pub(super) use runner::suite;

pub(super) const STALE: Diagnostic = Diagnostic("collection_stale");
const BUSY: Diagnostic = Diagnostic("collection_busy");
const UNKNOWN: Diagnostic = Diagnostic("collection_receipt_unknown");
const MAX_JOBS: usize = 8;

pub(super) fn screen_target(bytes: &[u8]) -> Result<()> {
    plan::check_content(bytes).map_err(|_| DENIED)
}
pub(in crate::server) fn portable(v: &Value) -> Result<()> {
    compile(v).map(|_| ())
}
fn digest(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string().as_bytes()))
}
#[derive(Clone)]
struct Binding {
    service: String,
    alias: String,
    subject: String,
    expected: u64,
    key_id: u64,
    until: Instant,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    collection: Value,
    environment: String,
    expected: u64,
    rows: Option<Value>,
    csv: Option<String>,
    handle: Option<String>,
    #[serde(default)]
    keep_runs: bool,
    fork: Option<Source>,
    interrupt_after: Option<String>,
    #[serde(default)]
    select: Vec<usize>,
}
struct Plan {
    collection: Collection,
    batch: Batch,
    rows: Vec<Variables>,
    indices: Vec<usize>,
    binding: Option<Binding>,
    fingerprint: String,
}
struct Job {
    plan: Arc<Plan>,
    status: Value,
    cancel: Option<oneshot::Sender<()>>,
    paused: Option<Box<Work>>,
}
#[derive(Default)]
pub(super) struct Desk {
    next: u64,
    imports: exchange::Imports,
    bindings: BTreeMap<String, Binding>,
    jobs: BTreeMap<u64, Job>,
}
impl Desk {
    pub fn clear(&mut self) {
        self.imports.clear();
        self.jobs.clear();
        self.bindings.clear()
    }
    fn revoke(&mut self, handle: &str) -> Result<()> {
        self.bindings.remove(handle).ok_or(MISSING)?;
        self.jobs
            .retain(|_, j| j.plan.batch.handle.as_deref() != Some(handle));
        Ok(())
    }
    pub(super) fn sweep(&mut self) {
        let now = Instant::now();
        self.bindings.retain(|_, b| b.until > now);
        self.jobs.retain(|_, j| {
            j.plan
                .batch
                .handle
                .as_ref()
                .is_none_or(|h| self.bindings.contains_key(h))
        });
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "client_collection_template")]
    Template { name: String },
    #[serde(rename = "client_collection_validate")]
    Validate {
        collection: Value,
        environment: String,
        rows: Option<Value>,
        csv: Option<String>,
    },
    #[serde(rename = "client_collection_export")]
    Export { collection: Value },
    #[serde(rename = "client_collection_bind")]
    Bind {
        expected: u64,
        alias: String,
        service: String,
        subject: String,
        key_id: Option<u64>,
        ttl_seconds: u64,
    },
    #[serde(rename = "client_collection_unbind")]
    Unbind { handle: String },
    #[serde(rename = "client_collection_run")]
    Run { batch: Box<Batch> },
    #[serde(rename = "client_collection_status")]
    Status { id: u64 },
    #[serde(rename = "client_collection_list")]
    List {},
    #[serde(rename = "client_collection_cancel")]
    Cancel { id: u64 },
    #[serde(rename = "client_collection_resume")]
    Resume {
        id: u64,
        checkpoint: String,
        #[serde(default)]
        reconcile: bool,
    },
    #[serde(rename = "client_collection_rerun")]
    Rerun { id: u64, select: Vec<usize> },
    #[serde(rename = "client_collection_compare")]
    Compare { first: u64, second: u64 },
}
fn resolve(c: &Collection, environment: &str, rows: &[Variables]) -> Result<Value> {
    let mut sources = vec![];
    for row in rows {
        sources.push(c.resolved(environment, row)?.1)
    }
    let overrides = c
        .steps
        .iter()
        .filter(|s| !s.request.variables.is_empty())
        .map(|s| (&s.id, s.request.variables.keys().collect::<Vec<_>>()))
        .collect::<BTreeMap<_, _>>();
    Ok(
        json!({"id":c.id,"service":c.service,"rows":rows.len(),"sources":sources,"request_overrides":overrides,
        "environment":environment,"steps":c.steps.len(),"binding":c.binding,"order":["collection","environment","iteration","request","capture"]}),
    )
}
fn prepare(s: &State, desk: &Desk, batch: Batch) -> Result<Plan> {
    let collection = compile(&batch.collection)?;
    let rows = dataset::read(batch.rows.clone(), batch.csv.clone())?;
    resolve(&collection, &batch.environment, &rows)?;
    let binding = match (&batch.handle, &collection.binding) {
        (Some(handle), Some(alias)) => Some(
            desk.bindings
                .get(handle)
                .filter(|binding| {
                    binding.alias == *alias
                        && binding.service == collection.service
                        && binding.expected == batch.expected
                        && binding.until > Instant::now()
                })
                .ok_or(DENIED)?
                .clone(),
        ),
        (None, None) => None,
        _ => return Err(DENIED),
    };
    client_runs::check(
        s,
        &collection.service,
        batch.expected,
        binding.as_ref().map_or(1, |v| v.key_id),
        binding.as_ref().map(|v| v.subject.as_str()),
    )?;
    let indices: Vec<usize> = if batch.select.is_empty() {
        (0..rows.len()).collect()
    } else {
        let selected = batch.select.iter().copied().collect::<BTreeSet<_>>();
        if selected.len() != batch.select.len() || selected.iter().any(|n| *n >= rows.len()) {
            return Err(BAD);
        }
        selected.into_iter().collect()
    };
    if let Some(id) = &batch.interrupt_after {
        collection.step(id)?;
    }
    let fingerprint = digest(&json!([
        batch.collection,
        batch.environment,
        rows,
        indices,
        batch
            .fork
            .as_ref()
            .map(|f| (&f.run, &f.expected, &f.snapshot)),
        binding.as_ref().map(|b| (b.key_id, &b.subject)),
        batch.expected
    ]));
    Ok(Plan {
        collection,
        batch,
        rows,
        indices,
        binding,
        fingerprint,
    })
}
fn start(s: &Arc<State>, lab: &Arc<Lab>, desk: &mut Desk, plan: Plan) -> Result<Value> {
    if desk.jobs.len() >= MAX_JOBS {
        let id = desk
            .jobs
            .iter()
            .find(|(_, j)| {
                matches!(
                    j.status["state"].as_str(),
                    Some("done" | "failed" | "abandoned")
                )
            })
            .map(|(id, _)| *id)
            .ok_or(LIMIT)?;
        desk.jobs.remove(&id);
    }
    desk.next += 1;
    let id = desk.next;
    let plan = Arc::new(plan);
    let work = Work::new(id, plan.clone());
    let result = work.status("running");
    let mut job = Job {
        plan,
        status: result.clone(),
        cancel: None,
        paused: None,
    };
    runner::launch(s, lab, &mut job, Box::new(work));
    desk.jobs.insert(id, job);
    Ok(result)
}
fn compare(a: &Value, b: &Value) -> Result<Value> {
    if a["state"] != "done" || b["state"] != "done" {
        return Err(BUSY);
    }
    let rows = |row: &Value| {
        row["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                json!([
                    v["iteration"],
                    v["step"],
                    v["status"],
                    v["passed"],
                    v["assertions"],
                    v["observed"],
                    v["error"]
                ])
            })
            .collect::<Vec<_>>()
    };
    let x = rows(a);
    let y = rows(b);
    let first = (0..x.len().max(y.len())).find(|n| x.get(*n) != y.get(*n));
    Ok(
        json!({"identical":first.is_none(),"first_difference":first,"same_inputs":a["digest"]==b["digest"],
        "counts":[x.len(),y.len()],"passed":[a["passed"],b["passed"]]}),
    )
}
pub(super) fn proposal(op: &Value) -> Result<Value> {
    let mut view = json!({"action":op["action"],"id":op["id"].as_u64(),"payload":"[private]"});
    match op["action"].as_str() {
        Some("client_collection_run" | "client_collection_export") => {
            let v = if op["action"] == "client_collection_run" {
                &op["batch"]["collection"]
            } else {
                &op["collection"]
            };
            let c = compile(v)?;
            view["collection"] = json!(c.id);
            view["service"] = json!(c.service);
            view["steps"] = json!(c.steps.len());
            view["writes"] = json!(
                c.steps
                    .iter()
                    .filter(|s| !matches!(s.request.method.as_str(), "GET" | "HEAD" | "OPTIONS"))
                    .count()
            );
            view["keep_runs"] = json!(op["batch"]["keep_runs"] == true);
        }
        Some("client_collection_bind") => {
            for key in ["alias", "subject", "service"] {
                view[key] = json!(op[key].as_str().filter(|s| identifier(s)).ok_or(BAD)?)
            }
        }
        _ => (),
    }
    Ok(view)
}
pub(super) fn command(s: &Arc<State>, lab: &Arc<Lab>, input: Value) -> Result<Value> {
    if input["action"]
        .as_str()
        .is_some_and(|name| name.starts_with("client_exchange_"))
    {
        return exchange::command(s, &mut lab.collections.lock().unwrap().imports, input);
    }
    let command: Action = serde_json::from_value(input).map_err(|_| BAD)?;
    let mut desk = lab.collections.lock().unwrap();
    desk.sweep();
    match command {
        Action::Template { name } => {
            let bytes: &[u8] = match name.as_str() {
                "shop" => include_bytes!("../../../../../../examples/service-collection.json"),
                "inventory" => {
                    include_bytes!("../../../../../../examples/service-collection-inventory.json")
                }
                _ => return Err(BAD),
            };
            let v = mock_core::decode(bytes, Format::Json)?;
            portable(&v)?;
            Ok(json!({"collection":v}))
        }
        Action::Validate {
            collection,
            environment,
            rows,
            csv,
        } => {
            let plan = compile(&collection)?;
            let data = dataset::read(rows, csv)?;
            let mut v = resolve(&plan, &environment, &data)?;
            v["digest"] = json!(digest(&collection));
            Ok(v)
        }
        Action::Export { collection } => {
            portable(&collection)?;
            Ok(
                json!({"digest":digest(&collection),"collection":collection,"excluded":["bindings","runs","cookies","captures","credentials"]}),
            )
        }
        Action::Bind {
            expected,
            alias,
            service,
            subject,
            key_id,
            ttl_seconds,
        } => {
            if !identifier(&alias)
                || !identifier(&subject)
                || !identifier(&service)
                || !(1..=3600).contains(&ttl_seconds)
                || desk.bindings.len() >= 16
            {
                return Err(BAD);
            }
            let key_id = key_id.unwrap_or(1);
            client_runs::check(s, &service, expected, key_id, Some(&subject))?;
            let handle = random_id("local-")?;
            desk.bindings.insert(
                handle.clone(),
                Binding {
                    expected,
                    key_id,
                    alias: alias.clone(),
                    service,
                    subject,
                    until: Instant::now() + Duration::from_secs(ttl_seconds),
                },
            );
            Ok(json!({"handle":handle,"alias":alias,"ttl_seconds":ttl_seconds,"revision":expected}))
        }
        Action::Unbind { handle } => {
            desk.revoke(&handle)?;
            Ok(json!({"revoked":true}))
        }
        Action::Run { batch } => {
            let plan = prepare(s, &desk, *batch)?;
            start(s, lab, &mut desk, plan)
        }
        Action::Status { id } => Ok(desk.jobs.get(&id).ok_or(MISSING)?.status.clone()),
        Action::List {} => Ok(
            json!({"jobs":desk.jobs.iter().map(|(id,j)|json!({"id":id,"collection":j.plan.collection.id,"state":j.status["state"],"passed":j.status["passed"]})).collect::<Vec<_>>()}),
        ),
        Action::Cancel { id } => {
            let job = desk.jobs.get_mut(&id).ok_or(MISSING)?;
            if let Some(signal) = job.cancel.take() {
                let _ = signal.send(());
                job.status["state"] = json!("stopping");
            } else if job.paused.take().is_some() {
                job.status["state"] = json!("abandoned");
                job.status["checkpoint"] = Value::Null;
            } else {
                return Err(BUSY);
            }
            Ok(job.status.clone())
        }
        Action::Resume {
            id,
            checkpoint,
            reconcile,
        } => {
            let job = desk.jobs.get_mut(&id).ok_or(MISSING)?;
            if job.status["checkpoint"] != checkpoint {
                return Err(STALE);
            }
            let work = job.paused.as_ref().ok_or(BUSY)?;
            if work.recovering() != reconcile {
                return Err(DENIED);
            }
            let binding = job.plan.binding.as_ref();
            client_runs::check(
                s,
                &job.plan.collection.service,
                job.plan.batch.expected,
                binding.map_or(1, |v| v.key_id),
                binding.map(|v| v.subject.as_str()),
            )?;
            let mut work = job.paused.take().unwrap();
            if let Err(e) = work.reconcile() {
                job.paused = Some(work);
                return Err(e);
            }
            job.status = work.status("running");
            runner::launch(s, lab, job, work);
            Ok(job.status.clone())
        }
        Action::Rerun { id, select } => {
            let prior = desk.jobs.get(&id).ok_or(MISSING)?;
            if prior.status["state"] != "done" || select.is_empty() {
                return Err(BUSY);
            }
            let mut batch = prior.plan.batch.clone();
            batch.select = select;
            batch.interrupt_after = None;
            let plan = prepare(s, &desk, batch)?;
            start(s, lab, &mut desk, plan)
        }
        Action::Compare { first, second } => compare(
            &desk.jobs.get(&first).ok_or(MISSING)?.status,
            &desk.jobs.get(&second).ok_or(MISSING)?.status,
        ),
    }
}
