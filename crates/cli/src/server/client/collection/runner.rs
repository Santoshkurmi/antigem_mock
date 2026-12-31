use super::*;
use request::Auth;
use serde_json::json;
use tokio::time::sleep;

const PAUSE: Diagnostic = Diagnostic("collection_pause");
const FAILED: Diagnostic = Diagnostic("collection_assertion");
const DEPENDENCY: Diagnostic = Diagnostic("collection_dependency");
const DEADLINE: Diagnostic = Diagnostic("collection_deadline");

#[derive(Default)]
struct Jar {
    cookies: BTreeMap<String, String>,
    access: Option<String>,
    refresh: Option<String>,
}
impl Jar {
    fn observe(&mut self, step: &Step, answer: &Answer) -> Result<()> {
        if !(200..=299).contains(&answer.status) {
            return Ok(());
        }
        for (k, v) in &answer.jar {
            if v.is_empty() {
                self.cookies.remove(k);
            } else if self.cookies.len() < 16 || self.cookies.contains_key(k) {
                self.cookies.insert(k.clone(), v.clone());
            } else {
                return Err(LIMIT);
            }
        }
        match step.request.url.as_str() {
            "/_auth/login" | "/_auth/refresh" => {
                self.access = Some(
                    answer.json["access_token"]
                        .as_str()
                        .ok_or(MISSING_VALUE)?
                        .into(),
                );
                self.refresh = Some(
                    answer.json["refresh_token"]
                        .as_str()
                        .ok_or(MISSING_VALUE)?
                        .into(),
                );
            }
            "/_auth/logout" => {
                self.cookies.clear();
                self.access = None;
                self.refresh = None;
            }
            _ => (),
        }
        Ok(())
    }
    fn apply(&self, spec: &mut Spec, scheme: Scheme, run: &CaseRun) -> Result<()> {
        let get = |field: &str| {
            run.credentials
                .as_ref()
                .and_then(|v| v[field].as_str())
                .map(str::to_owned)
                .ok_or(MISSING_VALUE)
        };
        spec.auth = match scheme {
            Scheme::None => Auth::None,
            Scheme::Basic => Auth::Basic {
                username: get("username")?,
                password: get("password")?,
            },
            Scheme::Key => Auth::ApiKey {
                value: get("api_key")?,
            },
            Scheme::Cookie => {
                if self.cookies.is_empty() {
                    return Err(MISSING_VALUE);
                }
                spec.cookies = self
                    .cookies
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                Auth::None
            }
            Scheme::Bearer => Auth::Bearer {
                value: self.access.clone().ok_or(MISSING_VALUE)?,
            },
            Scheme::Refresh => Auth::Bearer {
                value: self.refresh.clone().ok_or(MISSING_VALUE)?,
            },
        };
        Ok(())
    }
}

struct Answer {
    status: u16,
    json: Value,
    headers: Vec<(String, String)>,
    events: Vec<Value>,
    jar: Vec<(String, String)>,
    recovered: bool,
}
fn events(bytes: &[u8]) -> Vec<Value> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return vec![];
    };
    let text = text.replace("\r\n", "\n");
    text.split("\n\n")
        .filter_map(|record| {
            let lines = record
                .lines()
                .filter_map(|s| s.strip_prefix("data:").map(str::trim_start))
                .collect::<Vec<_>>();
            if lines.is_empty() {
                return None;
            }
            let joined = lines.join("\n");
            Some(serde_json::from_str(&joined).unwrap_or(Value::String(joined)))
        })
        .take(64)
        .collect()
}
impl Answer {
    fn from_wire(reply: Transfer) -> Self {
        let stream = reply
            .headers
            .iter()
            .any(|(k, v)| k == "content-type" && v.starts_with("text/event-stream"));
        Self {
            status: reply.status,
            json: serde_json::from_slice(&reply.data).unwrap_or(Value::Null),
            events: if stream { events(&reply.data) } else { vec![] },
            headers: reply.headers,
            jar: reply.jar,
            recovered: false,
        }
    }
    fn from_receipt(row: Value) -> Result<Self> {
        let mut headers = vec![("content-type".into(), "application/json".into())];
        if let Some(tag) = row["etag"].as_str() {
            headers.push(("etag".into(), tag.to_owned()))
        }
        Ok(Self {
            status: row["status"].as_u64().ok_or(UNKNOWN)? as u16,
            json: row["body"].clone(),
            events: vec![],
            headers,
            jar: vec![],
            recovered: true,
        })
    }
    fn select(&self, source: &Selector, vars: &Variables) -> Result<Value> {
        let field = source.field.as_str();
        let value = match source.source.as_str() {
            "status" => json!(self.status),
            "variable" => json!(vars.get(field).ok_or(MISSING_VALUE)?),
            "header" => {
                let mut found = self
                    .headers
                    .iter()
                    .filter(|(name, _)| name.eq_ignore_ascii_case(field));
                let value = &found.next().ok_or(MISSING_VALUE)?.1;
                if found.next().is_some() || value == "[redacted]" {
                    return Err(MISSING_VALUE);
                }
                json!(value)
            }
            "event" | "json" => {
                let mut item = if source.source == "json" {
                    &self.json
                } else {
                    self.events.get(source.index).ok_or(MISSING_VALUE)?
                };
                if !field.is_empty() {
                    for key in field.split('.') {
                        item = if item.is_array() {
                            item.get(key.parse::<usize>().map_err(|_| MISSING_VALUE)?)
                        } else {
                            item.get(key)
                        }
                        .ok_or(MISSING_VALUE)?;
                    }
                }
                item.clone()
            }
            _ => return Err(BAD),
        };
        if value.is_array()
            || value.is_object()
            || value.to_string().len() > 512
            || hidden(&value)
            || value.as_str().is_some_and(mock_core::pack::sensitive)
        {
            return Err(MISSING_VALUE);
        }
        Ok(value)
    }
    fn test(&self, check: &Check, vars: &Variables) -> Result<(bool, Value)> {
        let value = self.select(&check.select, vars)?;
        let passed = value == check.equals;
        Ok((
            passed,
            json!({"source":check.select.source,"field":check.select.field,"expected":check.equals,"actual":value,"passed":passed}),
        ))
    }
}

enum Phase {
    Setup(usize),
    Main(String),
    Teardown(usize),
}
impl Phase {
    fn begin(c: &Collection) -> Self {
        if c.setup.is_empty() {
            Self::Main(c.start.clone())
        } else {
            Self::Setup(0)
        }
    }
    fn current<'a>(&'a self, c: &'a Collection) -> Option<&'a str> {
        match self {
            Self::Setup(n) => c.setup.get(*n).map(String::as_str),
            Self::Main(s) => Some(s),
            Self::Teardown(n) => c.teardown.get(*n).map(String::as_str),
        }
    }
    fn label(&self) -> &'static str {
        match self {
            Self::Setup(_) => "setup",
            Self::Main(_) => "main",
            Self::Teardown(_) => "teardown",
        }
    }
    fn advance(&mut self, c: &Collection, ok: bool, next: Option<String>) {
        *self = match self {
            Self::Teardown(n) => Self::Teardown(*n + 1),
            _ if !ok => Self::Teardown(0),
            Self::Setup(n) if *n + 1 < c.setup.len() => Self::Setup(*n + 1),
            Self::Setup(_) => Self::Main(c.start.clone()),
            Self::Main(_) => next.map_or(Self::Teardown(0), Self::Main),
        }
    }
}
mod javascript;
pub(in crate::server::client) mod suite;
struct Case {
    run: CaseRun,
    jar: Jar,
    phase: Phase,
    variables: Variables,
    completed: BTreeSet<String>,
    visits: BTreeMap<String, u8>,
}
pub(super) struct Work {
    id: u64,
    plan: Arc<Plan>,
    position: usize,
    case: Option<Case>,
    results: Vec<Value>,
    runs: Vec<String>,
    size: usize,
    receipt: Option<String>,
    measured: bool,
    interrupted: bool,
    failed: bool,
}
impl Work {
    pub fn new(id: u64, plan: Arc<Plan>) -> Self {
        Self {
            id,
            plan,
            position: 0,
            case: None,
            results: vec![],
            runs: vec![],
            size: 0,
            receipt: None,
            measured: false,
            interrupted: false,
            failed: false,
        }
    }
    pub fn status(&self, state: &str) -> Value {
        let plan = &self.plan;
        let current = self
            .case
            .as_ref()
            .and_then(|c| c.phase.current(&plan.collection));
        json!({"id":self.id,"state":state,"collection":plan.collection.id,"environment":plan.batch.environment,
            "service":plan.collection.service,"digest":plan.fingerprint,"completed":self.position,"rows":plan.indices.len(),
            "iteration":plan.indices.get(self.position),"step":current,"results":self.results,"runs":self.runs,
            "keep_runs":plan.batch.keep_runs,"passed":state=="done"&&!self.failed,"reconcile":self.recovering()})
    }
    pub fn recovering(&self) -> bool {
        self.receipt.is_some()
    }
    pub fn reconcile(&mut self) -> Result<()> {
        let Some(id) = self.receipt.as_deref() else {
            return Ok(());
        };
        let row = self
            .case
            .as_ref()
            .ok_or(UNKNOWN)?
            .run
            .receipt(id)
            .map_err(|_| UNKNOWN)?;
        let answer = Answer::from_receipt(row)?;
        self.consume(answer)
    }
    fn begin(&mut self, s: &Arc<State>) -> Result<()> {
        let plan = &self.plan;
        let index = plan.indices[self.position];
        let binding = plan.binding.as_ref();
        let c = &plan.collection;
        let run = CaseRun::begin(
            s,
            client_runs::Launch {
                service: &c.service,
                collection: &c.id,
                expected: plan.batch.expected,
                key_id: binding.map_or(1, |v| v.key_id),
                subject: binding.map(|v| v.subject.as_str()),
                source: plan.batch.fork.as_ref(),
                keep: plan.batch.keep_runs,
            },
        )?;
        let variables = c.resolved(&plan.batch.environment, &plan.rows[index])?.0;
        self.runs.push(run.run.clone());
        self.case = Some(Case {
            run,
            jar: Jar::default(),
            phase: Phase::begin(c),
            variables,
            completed: BTreeSet::new(),
            visits: BTreeMap::new(),
        });
        Ok(())
    }
    fn prepare(&mut self, s: &State) -> Result<(Prepared, Option<String>)> {
        let case = self.case.as_mut().ok_or(BAD)?;
        let c = &self.plan.collection;
        let step = c.step(case.phase.current(c).ok_or(BAD)?)?;
        if !step.depends.iter().all(|id| case.completed.contains(id)) {
            return Err(DEPENDENCY);
        }
        let count = case.visits.get(&step.id).copied().unwrap_or_default();
        if count >= step.max_visits.unwrap_or(1) {
            return Err(plan::CYCLE);
        }
        let mut spec = step.request.clone();
        let overrides = std::mem::replace(&mut spec.variables, case.variables.clone());
        spec.variables.extend(overrides);
        spec.url = format!("/services/v1/{}{}", c.service, spec.url);
        spec.key_id = Some(case.run.key_id);
        case.jar.apply(&mut spec, c.auth(step)?, &case.run)?;
        spec.headers.extend([
            ("x-mock-run".into(), case.run.run.clone()),
            ("x-mock-actor".into(), "collection".into()),
            (
                "x-mock-version".into(),
                self.plan.batch.expected.to_string(),
            ),
        ]);
        let key = if matches!(spec.method.as_str(), "GET" | "HEAD" | "OPTIONS") {
            None
        } else {
            let k = format!("c{}", &digest(&json!([case.run.run, step.id, count]))[..48]);
            spec.headers.push(("idempotency-key".into(), k.clone()));
            Some(k)
        };
        let mut prepared = spec.prepare(s, false, None)?;
        case.before(c, step, &mut prepared)?;
        Ok((prepared, key))
    }
    fn save(&mut self, mut row: Value, next: Option<String>) -> Result<()> {
        let case = self.case.as_mut().ok_or(BAD)?;
        let c = &self.plan.collection;
        let id = case.phase.current(c).ok_or(BAD)?.to_owned();
        let count = case.visits.entry(id.clone()).or_default();
        *count += 1;
        row["step"] = json!(id);
        row["iteration"] = json!(self.plan.indices[self.position]);
        row["visit"] = json!(count);
        row["phase"] = json!(case.phase.label());
        let ok = row["passed"] == true;
        if ok {
            case.completed.insert(id);
        } else {
            self.failed = true;
        }
        case.phase.advance(c, ok, next);
        self.size += row.to_string().len();
        if self.size > 262144 {
            return Err(LIMIT);
        }
        self.results.push(row);
        Ok(())
    }
    fn consume(&mut self, answer: Answer) -> Result<()> {
        let case = self.case.as_mut().ok_or(BAD)?;
        let c = &self.plan.collection;
        let step = c.step(case.phase.current(c).ok_or(BAD)?)?;
        case.run.preserve = false;
        self.receipt = None;
        let mut assertions = vec![];
        let mut captured = BTreeMap::new();
        let mut next = step.next.clone();
        let evaluated = (|| {
            case.jar.observe(step, &answer)?;
            case.after(c, step, &answer, &mut assertions)?;
            if answer.status != step.status {
                return Err(FAILED);
            }
            let mut vars = case.variables.clone();
            vars.extend(step.request.variables.clone());
            for (k, source) in &step.capture {
                let value = answer.select(source, &vars)?;
                if value.is_null() {
                    return Err(MISSING_VALUE);
                }
                let text = value
                    .as_str()
                    .map_or_else(|| value.to_string(), String::from);
                if text.contains("{{") {
                    return Err(BAD);
                }
                captured.insert(k.clone(), text);
            }
            vars.extend(captured.clone());
            for check in &step.checks {
                let (passed, observed) = answer.test(check, &vars)?;
                assertions.push(observed);
                if !passed {
                    return Err(FAILED);
                }
            }
            if let Some(branch) = &step.branch
                && answer.test(&branch.when, &vars)?.0
            {
                next = Some(branch.next.clone())
            }
            case.variables.extend(captured.clone());
            Ok(())
        })();
        let visible = captured
            .iter()
            .filter(|(key, _)| step.capture[*key].source != "header")
            .collect::<BTreeMap<_, _>>();
        let row = json!({"passed":evaluated.is_ok(),"expected":step.status,"status":answer.status,
            "assertions":assertions,"observed":visible,"captured":captured.keys().collect::<Vec<_>>(),
            "cookies":case.jar.cookies.keys().collect::<Vec<_>>(),"recovered":answer.recovered,
            "error":evaluated.err().map(|e|e.0)});
        self.save(row, next)
    }
    async fn tick(&mut self, s: &Arc<State>) -> Result<()> {
        if self
            .plan
            .binding
            .as_ref()
            .is_some_and(|b| Instant::now() >= b.until)
        {
            return Err(DENIED);
        }
        if self.case.is_none() {
            self.begin(s)?;
            return Ok(());
        }
        let case = self.case.as_ref().unwrap();
        let c = &self.plan.collection;
        let Some(id) = case.phase.current(c) else {
            self.case.take().unwrap().run.retire()?;
            self.position += 1;
            return Ok(());
        };
        if self.results.len() >= 128 {
            return Err(LIMIT);
        }
        let step = c.step(id)?;
        let interrupt = !self.interrupted && self.plan.batch.interrupt_after.as_deref() == Some(id);
        if step.wait_ms > 0 {
            sleep(Duration::from_millis(step.wait_ms)).await
        }
        if self
            .plan
            .binding
            .as_ref()
            .is_some_and(|b| Instant::now() >= b.until)
        {
            return Err(DENIED);
        }
        let (prepared, key) = match self.prepare(s) {
            Ok(v) => v,
            Err(e) => return self.save(json!({"passed":false,"error":e.0}), None),
        };
        self.receipt = key;
        self.case.as_mut().unwrap().run.preserve = self.receipt.is_some();
        let progress = Mutex::new(Value::Null);
        let result = timeout(
            prepared.deadline,
            exchange(&prepared, Instant::now(), &progress),
        )
        .await
        .unwrap_or(Err(Diagnostic("timeout")));
        if interrupt {
            self.interrupted = true;
            return Err(PAUSE);
        }
        match result {
            Ok(reply) if reply.outcome == "complete" => self.consume(Answer::from_wire(reply)),
            Ok(_) if self.recovering() => Err(UNKNOWN),
            Err(_) if self.recovering() => Err(UNKNOWN),
            Ok(v) => Err(Diagnostic(v.outcome)),
            Err(e) => Err(e),
        }
    }
    async fn run(&mut self, s: &Arc<State>, lab: &Lab) -> Result<()> {
        while self.position < self.plan.indices.len() {
            {
                let mut desk = lab.collections.lock().unwrap();
                let job = desk.jobs.get_mut(&self.id).ok_or(MISSING)?;
                job.status = self.status("running")
            }
            self.tick(s).await?;
            tokio::task::yield_now().await
        }
        Ok(())
    }
}
pub(super) fn launch(s: &Arc<State>, lab: &Arc<Lab>, job: &mut Job, mut work: Box<Work>) {
    let (tx, mut rx) = oneshot::channel();
    job.cancel = Some(tx);
    let (state, lab) = (s.clone(), lab.clone());
    tokio::spawn(async move {
        let result = tokio::select! {
            biased;
            _=&mut rx=>Err(Diagnostic("cancelled")),
            r=timeout(Duration::from_secs(120),work.run(&state,&lab))=>r.unwrap_or(Err(DEADLINE))
        };
        let mut desk = lab.collections.lock().unwrap();
        let Some(row) = desk.jobs.get_mut(&work.id) else {
            return;
        };
        row.cancel = None;
        if let Err(e) = result {
            let can_resume = !matches!(
                e,
                DENIED | BAD | STALE | LIMIT | Diagnostic("service_revision")
            );
            let mut status = work.status(if !can_resume {
                "failed"
            } else if work.recovering() {
                "reconcile"
            } else {
                "paused"
            });
            status["error"] = json!(e.0);
            if can_resume && let Ok(checkpoint) = random_id("step-") {
                status["checkpoint"] = json!(checkpoint);
                row.paused = Some(work)
            }
            row.status = status;
        } else {
            row.status = work.status("done")
        }
    });
}
