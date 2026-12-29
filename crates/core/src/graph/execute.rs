use super::*;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub behavior: String,
    pub prefix: String,
    pub steps: usize,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Controls {
    pub checkpoint: Option<Checkpoint>,
    pub fork: bool,
    pub single_step: bool,
    pub ignore_breakpoints: bool,
}

#[derive(Serialize, Debug)]
pub struct Run {
    pub disposition: &'static str,
    pub result: Option<Value>,
    pub checkpoint: Checkpoint,
    pub events: Vec<Value>,
    pub covered: BTreeMap<String, u64>,
    pub next: Option<String>,
    pub clock_ms: u64,
}
impl Run {
    pub fn compare(&self, other: &Self) -> Value {
        let first = self
            .events
            .iter()
            .zip(&other.events)
            .position(|(a, b)| a != b)
            .or_else(|| {
                (self.events.len() != other.events.len())
                    .then_some(self.events.len().min(other.events.len()))
            });
        json!({"same_behavior":self.checkpoint.behavior==other.checkpoint.behavior,
            "same_events":self.checkpoint.prefix==other.checkpoint.prefix,"first":first,
            "left":first.and_then(|n|self.events.get(n)),"right":first.and_then(|n|other.events.get(n))})
    }
}

fn resolve(env: &Values, expr: &Value) -> Result<Value> {
    if let Some(k) = reference(expr) {
        env.get(k).cloned().ok_or(Diagnostic("unbound_value"))
    } else {
        Ok(expr.clone())
    }
}
fn bind(env: &Values, named: &Values) -> Result<Values> {
    named
        .iter()
        .map(|(k, expr)| Ok((k.clone(), resolve(env, expr)?)))
        .collect()
}

struct Cursor<'a> {
    program: &'a Program,
    control: Controls,
    run: Run,
    bytes: usize,
    fixtures: BTreeMap<String, usize>,
}
struct Lane {
    actor: String,
    vars: Values,
    time: u64,
    depth: usize,
    deadline: Option<u64>,
}
enum Stop {
    End(Value),
    Pause,
    Join,
    Expired,
    Failed,
}
impl Cursor<'_> {
    fn emit(&mut self, event: Value) -> Result<()> {
        self.bytes += event.to_string().len();
        if self.bytes > 512 * 1024 {
            return Err(Diagnostic("graph_log_limit"));
        }
        self.run.clock_ms = self.run.clock_ms.max(event["ms"].as_u64().unwrap_or(0));
        self.run.checkpoint.prefix = hash(&json!([self.run.checkpoint.prefix, event]));
        self.run.events.push(event);
        self.run.checkpoint.steps += 1;
        if let Some(guard) = &self.control.checkpoint
            && self.run.events.len() == guard.steps
            && self.run.checkpoint.prefix != guard.prefix
        {
            return Err(Diagnostic("checkpoint_diverged"));
        }
        Ok(())
    }
    fn advance(&self, lane: &mut Lane, ms: u64) -> Result<bool> {
        let at = lane.time.checked_add(ms).ok_or(BAD)?;
        if let Some(limit) = lane.deadline
            && at >= limit
        {
            lane.time = limit;
            return Ok(false);
        }
        if at > self.program.graph.budget.ms {
            return Err(Diagnostic("time_budget"));
        }
        lane.time = at;
        Ok(true)
    }
    fn path(
        &mut self,
        scope: &str,
        start: &str,
        lane: &mut Lane,
        join: Option<&str>,
    ) -> Result<Stop> {
        if lane.depth > 12 {
            return Err(Diagnostic("graph_depth_limit"));
        }
        let graph = &self.program.graph;
        let flow = &graph.flows[scope];
        let mut here = start.to_owned();
        let mut repeats: BTreeMap<String, u32> = BTreeMap::new();
        let mut joined = None;
        loop {
            if join == Some(here.as_str()) {
                return Ok(Stop::Join);
            }
            let step = self.run.events.len();
            if step >= graph.budget.steps {
                return Err(Diagnostic("step_budget"));
            }
            let path = address(scope, &here);
            let restored = self.control.checkpoint.as_ref().map(|c| c.steps);
            let stop = self.control.single_step && step > restored.unwrap_or(0)
                || !self.control.single_step
                    && !self.control.ignore_breakpoints
                    && restored.is_none_or(|n| step > n)
                    && graph.breakpoints.contains(&path);
            if stop {
                self.run.next = Some(path);
                return Ok(Stop::Pause);
            }
            let node = &flow.nodes[&here];
            let mut port = "next";
            let mut payload = Value::Null;
            let initial = lane.time;
            let mut fail = false;
            match &node.op {
                Op::Request { into, value } => {
                    let v = resolve(&lane.vars, value)?;
                    lane.vars.insert(into.clone(), v.clone());
                    payload = json!({"into":into,"value":v})
                }
                Op::Condition { field, equals } | Op::Assert { field, equals } => {
                    let got = lane.vars.get(field).ok_or(Diagnostic("unbound_value"))?;
                    let want = resolve(&lane.vars, equals)?;
                    if matches!(node.op, Op::Condition { .. }) {
                        port = if got == &want { "yes" } else { "no" }
                    } else if got != &want {
                        fail = true;
                        port = "failed"
                    }
                    payload = json!({"field":field,"actual":got,"expected":want});
                }
                Op::Choose { field, cases } => {
                    let got = lane.vars.get(field).ok_or(Diagnostic("unbound_value"))?;
                    port = cases
                        .iter()
                        .find(|c| c.equals == *got)
                        .map_or("otherwise", |c| &c.port);
                    payload = got.clone();
                }
                Op::Reply { value } => payload = resolve(&lane.vars, value)?,
                Op::Wait { ms } => {
                    if !self.advance(lane, *ms)? {
                        return Ok(Stop::Expired);
                    }
                }
                Op::Manual { into, timeout_ms }
                | Op::Tool {
                    into, timeout_ms, ..
                } => {
                    let invocation = if let Op::Tool { args, .. } = &node.op {
                        Some(bind(&lane.vars, args)?)
                    } else {
                        None
                    };
                    let cursor = self.fixtures.entry(path.clone()).or_default();
                    let ordinal = *cursor;
                    let reply = graph
                        .fixtures
                        .get(&path)
                        .and_then(|records| records.get(ordinal));
                    *cursor += 1;
                    let duration = reply.map_or(*timeout_ms, |r| r.ms.min(*timeout_ms));
                    if !self.advance(lane, duration)? {
                        return Ok(Stop::Expired);
                    }
                    if let Some(f) = reply.filter(|f| f.ms < *timeout_ms) {
                        lane.vars.insert(into.clone(), f.value.clone());
                        payload = json!({"fixture":ordinal,"into":into,"value":f.value})
                    } else {
                        port = "timeout";
                        payload = json!({"fixture":ordinal,"timed_out":true})
                    }
                    if let Op::Tool { name, .. } = &node.op {
                        payload["tool"] = json!(name);
                        payload["args"] = json!(invocation)
                    }
                }
                Op::Loop { limit } => {
                    let n = repeats.entry(here.clone()).or_default();
                    if *n < *limit {
                        *n += 1;
                        port = "body"
                    } else {
                        port = "done"
                    }
                    payload = json!({"iteration":n,"limit":limit})
                }
                Op::Parallel { .. } => {
                    port = "branches";
                    payload = json!(node.links);
                    for branch in node.links.keys() {
                        *self
                            .run
                            .covered
                            .entry(format!("{path}:{branch}"))
                            .or_default() += 1
                    }
                }
                Op::Join { .. } => {
                    let (timed, finished) = joined.take().ok_or(JOIN)?;
                    port = if timed { "timeout" } else { "next" };
                    payload = json!(finished)
                }
                Op::Subflow { bind: args, .. } => payload = json!(bind(&lane.vars, args)?),
                Op::End { value } => {
                    port = "end";
                    payload = resolve(&lane.vars, value)?
                }
                Op::Timeout | Op::Jump => {}
            }
            if let Some(n) = self.run.covered.get_mut(&format!("{path}:{port}")) {
                *n += 1;
            }
            self.emit(json!({"index":step,"path":path,"actor":lane.actor,"kind":node.op.kind(),"port":port,
                "start_ms":initial,"ms":lane.time,"value":payload}))?;
            if fail {
                return Ok(Stop::Failed);
            }
            match &node.op {
                Op::End { .. } => return Ok(Stop::End(payload)),
                Op::Subflow {
                    flow: callee,
                    bind: args,
                    into,
                } => {
                    let mut nested = Lane {
                        actor: lane.actor.clone(),
                        vars: bind(&lane.vars, args)?,
                        time: lane.time,
                        depth: lane.depth + 1,
                        deadline: lane.deadline,
                    };
                    let out = self.path(callee, &graph.flows[callee].entry, &mut nested, None)?;
                    lane.time = nested.time;
                    if let Stop::End(v) = out {
                        lane.vars.insert(into.clone(), v);
                    } else {
                        return Ok(out);
                    }
                }
                Op::Parallel { join: target } => {
                    let Op::Join { timeout_ms, take } = &flow.nodes[target].op else {
                        return Err(JOIN);
                    };
                    let deadline = initial.saturating_add(*timeout_ms);
                    let bound = lane.deadline.map_or(deadline, |t| deadline.min(t));
                    let mut arrivals = BTreeMap::new();
                    let mut merged = Values::new();
                    let mut timed_out = false;
                    for (actor, head) in &node.links {
                        let mut branch = Lane {
                            actor: format!("{}/{}", lane.actor, actor),
                            vars: lane.vars.clone(),
                            time: initial,
                            depth: lane.depth + 1,
                            deadline: Some(bound),
                        };
                        match self.path(scope, head, &mut branch, Some(target))? {
                            Stop::Join => {
                                for (dest, _) in take.iter().filter(|(_, from)| *from == actor) {
                                    merged.insert(
                                        dest.clone(),
                                        branch
                                            .vars
                                            .get(dest)
                                            .ok_or(Diagnostic("missing_branch_output"))?
                                            .clone(),
                                    );
                                }
                            }
                            Stop::End(_) => return Err(JOIN),
                            Stop::Expired => timed_out = true,
                            other => return Ok(other),
                        }
                        arrivals.insert(actor.clone(), branch.time);
                        lane.time = lane.time.max(branch.time)
                    }
                    if lane.deadline.is_some_and(|d| lane.time >= d) {
                        return Ok(Stop::Expired);
                    }
                    if lane.time > graph.budget.ms {
                        return Err(Diagnostic("time_budget"));
                    }
                    if !timed_out {
                        lane.vars.extend(merged)
                    }
                    joined = Some((timed_out, arrivals));
                    here = target.clone();
                    continue;
                }
                _ => {}
            }
            here = node.links.get(port).ok_or(MISSING)?.clone();
        }
    }
}

pub fn run(program: &Program, control: Controls) -> Result<Run> {
    let graph = &program.graph;
    let prefix = hash(&json!(["graph-replay-v1", graph.id]));
    if let Some(cp) = &control.checkpoint {
        if !control.fork && cp.behavior != program.fingerprint {
            return Err(Diagnostic("checkpoint_revision"));
        }
        if cp.steps > graph.budget.steps || cp.steps == 0 && cp.prefix != prefix {
            return Err(Diagnostic("checkpoint_diverged"));
        }
    } else if control.fork {
        return Err(Diagnostic("missing_checkpoint"));
    }
    let mut covered = BTreeMap::new();
    for (k, f) in &graph.flows {
        for (id, node) in &f.nodes {
            for port in node.links.keys() {
                covered.insert(format!("{k}/{id}:{port}"), 0);
            }
        }
    }
    let mut cursor = Cursor {
        program,
        control,
        fixtures: BTreeMap::new(),
        bytes: 0,
        run: Run {
            disposition: "complete",
            result: None,
            events: vec![],
            checkpoint: Checkpoint {
                behavior: program.fingerprint.clone(),
                prefix,
                steps: 0,
            },
            covered,
            next: None,
            clock_ms: 0,
        },
    };
    let mut lane = Lane {
        actor: "main".to_string(),
        vars: graph.inputs.clone(),
        time: 0,
        depth: 0,
        deadline: None,
    };
    let stop = cursor.path("main", &graph.flows["main"].entry, &mut lane, None)?;
    if cursor
        .control
        .checkpoint
        .as_ref()
        .is_some_and(|c| cursor.run.events.len() < c.steps)
    {
        return Err(Diagnostic("checkpoint_diverged"));
    }
    match stop {
        Stop::End(v) => cursor.run.result = Some(v),
        Stop::Pause => cursor.run.disposition = "paused",
        Stop::Failed => cursor.run.disposition = "assertion_failed",
        _ => return Err(BAD),
    }
    Ok(cursor.run)
}
