//! A bounded closed-loop replay of a reviewed schedule. Separate warmup and
//! measured samples. Dispatch includes any deferred work before response headers.
use super::*;
use tokio::task::JoinSet;
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub waves: usize,
    pub lanes: usize,
    warmup: usize,
    deadline_ms: u64,
    min_rps: u64,
    p95_us: u64,
}
impl Profile {
    pub fn check(&self, units: &[Unit], s: &State) -> Result<()> {
        client_runs::measurable(s).map_err(|_| DENIED)?;
        if !(1..=4).contains(&self.lanes)
            || !(1..=16).contains(&self.waves)
            || !(1..=3).contains(&self.warmup)
            || !(50..=60000).contains(&self.deadline_ms)
            || self.min_rps > 1000000
            || self.p95_us > 60000000
        {
            return Err(WRONG);
        }
        let total = (self.warmup + self.waves) * self.lanes;
        let steps = units
            .iter()
            .map(|u| u.task.plan.collection.steps.len())
            .sum::<usize>();
        if total * units.len() > 160 || steps * total > 512 {
            return Err(LIMIT);
        }
        for u in units {
            if u.task.retries > 0
                || u.task.assertions.values().any(|v| v.eventually.is_some())
                || u.task.plan.collection.steps.iter().any(|step| {
                    step.branch.is_some()
                        || step.max_visits.is_some()
                        || step.request.url.starts_with("/_actions/")
                        || step.request.url.starts_with("/_callbacks/")
                        || step.request.url.starts_with("/_jobs/")
                })
            {
                return Err(WRONG);
            }
        }
        Ok(())
    }
}
fn distribution(mut values: Vec<u64>) -> Value {
    if values.is_empty() {
        return json!({"count":0});
    }
    values.sort_unstable();
    let at = |p: usize| values[(values.len() * p).div_ceil(100) - 1];
    json!({"count":values.len(),"p50":at(50),"p95":at(95),"p99":at(99),"max":at(100)})
}
struct Lane {
    executor: Arc<State>,
    lab: Arc<Lab>,
    signal: Arc<Signal>,
    unit: Unit,
    id: u64,
    pin: Value,
    deadline: Instant,
    number: usize,
}
impl Lane {
    async fn run(self) -> Result<Value> {
        let mut work = Work::new(self.id, self.unit.task.plan.clone());
        work.measured = true;
        if self.signal.stopped.load(Ordering::Acquire) {
            return Err(Diagnostic("cancelled"));
        }
        let result = tokio::select! {
            biased;
            _=self.signal.wake.notified()=>Err(Diagnostic("cancelled")),
            _=tokio::time::sleep_until(self.deadline.into())=>Err(DEADLINE),
            row=run::attempt(&self.executor,&self.lab,self.id,&self.unit,&self.pin,&mut work)=>row
        };
        let mut row=result.unwrap_or_else(|e|json!({"id":self.unit.id,"elapsed_us":0,"passed":false,"difference":missing(e.0),"steps":[]}));
        if let Some(mut case) = work.case.take() {
            if case.run.preserve {
                row["recovery"] = json!({"run":case.run.run,"operation":work.receipt});
                row["passed"] = json!(false)
            }
            case.run.retire()?;
        }
        row["lane"] = json!(self.number);
        row["attempt"] = json!(1);
        Ok(row)
    }
}
struct Metrics {
    start: Instant,
    warmup: usize,
    wanted: usize,
    bytes: u64,
    dispatch: Vec<u64>,
    requests: Vec<u64>,
    clients: BTreeMap<usize, usize>,
    first_bad: Option<Value>,
    retained: usize,
    failures: usize,
}
impl Metrics {
    fn add(&mut self, row: &Value, lane: usize) -> Result<()> {
        self.retained += row.to_string().len();
        if self.retained > 392000 {
            return Err(BUDGET);
        }
        if row["passed"] != true {
            self.failures += 1;
            if self.first_bad.is_none() {
                self.first_bad = Some(
                    json!({"only":row["case"],"wave":row["wave"],"lane":lane,"difference":row["difference"]}),
                );
            }
        }
        for step in row["steps"].as_array().ok_or(WRONG)? {
            if let Some(v) = step["request_us"].as_u64() {
                self.requests.push(v);
                *self.clients.entry(lane).or_insert(0) += 1;
                self.bytes += step["bytes"].as_u64().unwrap_or_default();
            }
            if let Some(v) = step["dispatch_us"].as_u64() {
                self.dispatch.push(v)
            }
        }
        Ok(())
    }
    fn view(&self, p: &Profile, complete: bool) -> Value {
        let elapsed = micros(self.start).max(1);
        let n = self.requests.len();
        let rate = n as f64 * 1_000_000.0 / elapsed as f64;
        let wire = distribution(self.requests.clone());
        let missing = self.wanted.saturating_sub(n);
        let mut failures = vec![];
        if !complete || n != self.wanted || self.dispatch.len() != n {
            failures.push("incomplete")
        }
        if rate < p.min_rps as f64 {
            failures.push("rate")
        }
        if wire["p95"].as_u64().is_none_or(|v| v > p.p95_us) {
            failures.push("latency")
        }
        if self.failures > 0 {
            failures.push("assertion")
        }
        json!({"requested":self.wanted,"received":n,"missing":missing,"client_us":wire,
          "dispatch_us":distribution(self.dispatch.clone()),"per_lane":self.clients,"elapsed_us":elapsed,
          "warmup_cases":self.warmup,"response_bytes":self.bytes,"rps":rate,"limits_failed":failures,
          "within_budget":failures.is_empty(),"first_failure":self.first_bad})
    }
}
pub(super) async fn run(
    s: &Arc<State>,
    lab: &Arc<Lab>,
    plan: &Schedule,
    p: &Profile,
    id: u64,
    signal: &Arc<Signal>,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_millis(p.deadline_ms);
    let wanted = p.lanes
        * p.waves
        * plan
            .units
            .iter()
            .map(|v| v.task.plan.collection.steps.len())
            .sum::<usize>();
    let mut metrics = Metrics {
        start: Instant::now(),
        wanted,
        warmup: 0,
        bytes: 0,
        dispatch: vec![],
        requests: vec![],
        clients: BTreeMap::new(),
        first_bad: None,
        retained: 0,
        failures: 0,
    };
    let result = async {
        for wave in 0..p.waves + p.warmup {
            let warm = wave < p.warmup;
            if wave == p.warmup {
                metrics.start = Instant::now()
            }
            for unit in &plan.units {
                if signal.stopped.load(Ordering::Acquire) {
                    return Err(Diagnostic("cancelled"));
                }
                if Instant::now() >= deadline {
                    return Err(DEADLINE);
                }
                if client_runs::pin(s)? != plan.pin {
                    return Err(STALE);
                }
                run::status(lab, id, |v| {
                    v["phase"] = json!(if warm { "warmup" } else { "measuring" })
                })?;
                let mut pool = JoinSet::new();
                for number in 1..=p.lanes {
                    let mut item = unit.clone();
                    item.id = format!(
                        "{}-w{}-l{number}",
                        unit.id,
                        wave.saturating_sub(p.warmup) + 1
                    );
                    let lane = Lane {
                        executor: s.clone(),
                        lab: lab.clone(),
                        unit: item,
                        signal: signal.clone(),
                        pin: plan.pin.clone(),
                        deadline,
                        id,
                        number,
                    };
                    pool.spawn(lane.run());
                }
                let mut finished = vec![];
                while let Some(row) = pool.join_next().await {
                    finished.push(row.map_err(|_| WRONG)??)
                }
                finished.sort_by_key(|row| row["lane"].as_u64());
                let mut error = None;
                for mut row in finished {
                    let lane = row["lane"].as_u64().ok_or(WRONG)? as usize;
                    row["case"] = json!(unit.id);
                    row["wave"] = json!(wave.saturating_sub(p.warmup) + 1);
                    if row["recovery"].is_object() {
                        error = Some(UNKNOWN)
                    }
                    if warm {
                        metrics.warmup += 1;
                        if row["passed"] != true && error.is_none() {
                            error = Some(Diagnostic("warmup_failed"))
                        }
                        if row["passed"] == true {
                            continue;
                        }
                        row["warmup"] = json!(true)
                    } else {
                        metrics.add(&row, lane)?
                    }
                    run::status(lab, id, |v| {
                        let rows = v["results"].as_array_mut().unwrap();
                        rows.push(row);
                        if !warm {
                            v["completed"] = json!(rows.len())
                        }
                        v["current"] = Value::Null
                    })?;
                }
                if error == Some(UNKNOWN) {
                    return Err(UNKNOWN);
                }
                if signal.stopped.load(Ordering::Acquire) {
                    return Err(Diagnostic("cancelled"));
                }
                if Instant::now() >= deadline {
                    return Err(DEADLINE);
                }
                if let Some(error) = error {
                    return Err(error);
                }
            }
        }
        Ok(())
    }
    .await;
    run::status(lab, id, |v| {
        v["measurement"] = metrics.view(p, result.is_ok())
    })?;
    result
}
pub(super) fn compare(first: &Value, second: &Value) -> Result<Value> {
    if first["digest"] != second["digest"]
        || first["order"] != second["order"]
        || first["pin"] != second["pin"]
        || [&first, &second]
            .iter()
            .any(|v| !v["measurement"].is_object())
    {
        return Err(STALE);
    }
    let keys = |v: &Value| {
        v["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["warmup"] != true)
            .filter_map(|v| v["id"].as_str().map(ToOwned::to_owned))
            .collect::<BTreeSet<_>>()
    };
    let left = keys(first);
    let right = keys(second);
    let metric = |v: &Value| v["measurement"]["rps"].as_f64().unwrap_or_default();
    let comparable = left == right
        && first["state"] == "done"
        && second["state"] == "done"
        && first["measurement"]["missing"] == 0
        && second["measurement"]["missing"] == 0
        && [first, second].iter().all(|v| {
            v["measurement"]["received"] == v["measurement"]["dispatch_us"]["count"]
                && v["measurement"]["received"] == v["measurement"]["requested"]
        });
    Ok(
        json!({"comparable":comparable,"missing":left.difference(&right).collect::<Vec<_>>(),
        "extra":right.difference(&left).collect::<Vec<_>>(),"first":first["measurement"],"second":second["measurement"],
        "rate_ratio":if comparable&&metric(first)>0.0{Some(metric(second)/metric(first))}else{None}}),
    )
}
