use super::*;

pub(super) fn select<'a>(
    history: &'a History,
    project: &str,
    ids: &[u64],
) -> Result<Vec<&'a Record>> {
    if ids.is_empty() || ids.len() > MAX || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(INVALID);
    }
    ids.iter()
        .map(|id| {
            let row = history.get(project, *id)?;
            row.full()?;
            Ok(row)
        })
        .collect()
}
fn changes(left: &Value, right: &Value) -> Vec<Value> {
    let keys = left
        .as_object()
        .into_iter()
        .chain(right.as_object())
        .flat_map(|s| s.keys())
        .collect::<BTreeSet<_>>();
    let mut out = vec![];
    for key in keys {
        let kind = match (left.get(key), right.get(key)) {
            (Some(_), None) => "removed",
            (None, Some(_)) => "added",
            (Some(a), Some(b)) if std::mem::discriminant(a) != std::mem::discriminant(b) => {
                "type_changed"
            }
            (Some(a), Some(b)) if a != b => "value_changed",
            _ => continue,
        };
        out.push(json!({"field":key,"kind":kind,"breaking_candidate":matches!(kind,"removed"|"type_changed")}))
    }
    out
}
fn paired(a: &Record, b: &Record) -> Result<()> {
    a.full()?;
    b.full()?;
    if a.project != b.project
        || a.route != b.route
        || a.service != b.service
        || a.allowed != b.allowed
        || a.observed != b.observed
    {
        return Err(STALE);
    }
    Ok(())
}
// Change one input group at a time. Do not attribute a timing effect merely
// because observations occurred at different timestamps.
fn explain(plan: &Plan, a: &Record, b: &Record) -> Result<Value> {
    let baseline = sample(a)?;
    let changed = sample(b)?;
    let outcome = dry(plan, a, &baseline)?;
    let current = dry(plan, b, &changed)?;
    let matches = |v: &Value, r: &Record| {
        v["status"] == r.status && v["response"] == r.response && v["codes"] == json!(r.codes)
    };
    let mut effects = json!({});
    for group in ["request", "clock", "history", "seed", "run"] {
        let mut trial = baseline.clone();
        match group {
            "request" => {
                trial = changed.clone();
                trial["timeline"] = baseline["timeline"].clone();
            }
            "clock" => trial["timeline"]["time_ms"] = b.timing["time_ms"].clone(),
            "history" => {
                for k in ["turn", "attempt", "last_rule"] {
                    trial["timeline"][k] = b.timing[k].clone()
                }
            }
            _ => trial["timeline"][group] = b.timing[group].clone(),
        }
        effects[group] = dry(plan, a, &trial)
            .map(|v| json!(v != outcome))
            .unwrap_or_default()
    }
    Ok(
        json!({"sent":false,"first_reproduced":matches(&outcome,a),"second_reproduced":matches(&current,b),
        "changed_when_varied_alone":effects,"under_active_definition":true}),
    )
}
pub(super) fn diff(plan: &Plan, a: &Record, b: &Record) -> Result<Value> {
    paired(a, b)?;
    let replay = explain(plan, a, b).unwrap_or_else(|_| json!({"unavailable":true}));
    Ok(
        json!({"replay":replay,"first":a.id,"second":b.id,"same_scope":a.scope==b.scope,"same_run":a.timing["run"]==b.timing["run"],
        "definition_changed":a.contract!=b.contract,"status_changed":a.status!=b.status,
        "statuses":[a.status,b.status],"branches":[a.branch,b.branch],"validation":[a.codes,b.codes],
        "stimulus":{"method_changed":a.method!=b.method,"path_changed":a.path!=b.path,
            "query_changed":a.query!=b.query,"headers_changed":a.headers!=b.headers,
            "input":changes(a.request.as_ref().unwrap_or(&Value::Null),b.request.as_ref().unwrap_or(&Value::Null)),
            "masked":a.masked_inputs+b.masked_inputs>0},
        "data":changes(&a.response,&b.response),"masked_outputs":a.masked_outputs+b.masked_outputs,
        "clock_changed":a.timing["time_ms"]!=b.timing["time_ms"],
        "history_changed":a.timing["turn"]!=b.timing["turn"]||a.timing["last_rule"]!=b.timing["last_rule"],
        "seed_changed":a.timing["seed"]!=b.timing["seed"],"timelines":[a.timing,b.timing],
        "elapsed_us":[a.elapsed_us,b.elapsed_us],"changed":a.status!=b.status||a.response!=b.response||a.codes!=b.codes}),
    )
}
fn sample(row: &Record) -> Result<Value> {
    row.full()?;
    if row.masked_inputs > 0 {
        return Err(INCOMPLETE);
    }
    let mut url = format!("{PREFIX}{}{}", row.service, row.path);
    if !row.query.is_empty() {
        url.push('?');
        url.push_str(
            &form_urlencoded::Serializer::new(String::new())
                .extend_pairs(&row.query)
                .finish(),
        )
    }
    let mut view = json!({"target":url,"method":row.method,"account":row.account,"headers":row.headers,"timeline":row.timing});
    if let Some(body) = &row.request {
        view["body"] = body.clone()
    }
    Ok(view)
}
fn dry(plan: &Plan, row: &Record, probe: &Value) -> Result<Value> {
    let sample: Sample = serde_json::from_value(probe.clone()).map_err(|_| INVALID)?;
    let decision = sample.evaluate(plan)?;
    if decision.route.id != row.route
        || decision.mime != "application/json"
        || decision.batch.is_some()
        || decision.action.as_ref().is_some_and(|v| v.timing.manual)
    {
        return Err(INCOMPLETE);
    }
    let (response, _) = if decision.invalid {
        (json!({}), 0)
    } else {
        super::observe::projection(&decode(&decision.payload, Format::Json)?, &row.allowed)?
    };
    let branch = decision
        .action
        .as_ref()
        .map(|a| a.branch.clone())
        .filter(|v| safe(v));
    Ok(
        json!({"status":decision.status,"response":response,"branch":branch,"codes":super::observe::validation_codes(&decision)}),
    )
}
pub(super) fn play(plan: &Plan, row: &Record) -> Result<Value> {
    let probe = sample(row)?;
    let replay = dry(plan, row, &probe)?;
    Ok(
        json!({"schema":"antigem.trace-play/v1","sample":row.id,"sent":false,"preview":true,
        "same":replay["status"]==row.status&&replay["response"]==row.response&&replay["branch"]==json!(row.branch)&&replay["codes"]==json!(row.codes),
        "recorded":{"status":row.status,"response":row.response,"branch":row.branch},"replay":replay,
        "stimulus":probe,"verdict_digest":hash(replay.to_string().as_bytes())}),
    )
}
fn minimize(plan: &Plan, row: &Record) -> Result<(Value, Vec<String>)> {
    let mut probe = sample(row)?;
    let observed = dry(plan, row, &probe)?;
    if observed["status"] != row.status || observed["response"] != row.response {
        return Err(STALE);
    }
    let mut removed = vec![];
    let mut trials = 0;
    for key in row
        .request
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|obj| obj.keys())
        .take(24)
    {
        let mut smaller = probe.clone();
        smaller["body"].as_object_mut().ok_or(INVALID)?.remove(key);
        trials += 1;
        if dry(plan, row, &smaller).is_ok_and(|v| v == observed) {
            removed.push(format!("body.{key}"));
            probe = smaller
        }
    }
    let mut position = row.query.len();
    let mut query = row.query.clone();
    while position > 0 && trials < 24 {
        position -= 1;
        let mut reduced = query.clone();
        let (name, _) = reduced.remove(position);
        let mut smaller = probe.clone();
        let mut path = format!("{PREFIX}{}{}", row.service, row.path);
        if !reduced.is_empty() {
            path.push('?');
            path.push_str(
                &form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(&reduced)
                    .finish(),
            )
        }
        smaller["target"] = json!(path);
        trials += 1;
        if dry(plan, row, &smaller).is_ok_and(|v| v == observed) {
            removed.push(format!("query.{name}"));
            query = reduced;
            probe = smaller
        }
    }
    Ok((probe, removed))
}
pub(super) fn extract(
    plan: &Plan,
    revision: u64,
    a: &Record,
    b: &Record,
    reduce: bool,
    reviewed: Option<String>,
) -> Result<Value> {
    paired(a, b)?;
    if a.masked_inputs > 0
        || b.masked_inputs > 0
        || a.scope != b.scope
        || a.method != b.method
        || a.status == b.status && a.response == b.response && a.codes == b.codes
    {
        return Err(INCOMPLETE);
    }
    let (probe, removed) = if reduce {
        minimize(plan, b)?
    } else {
        (sample(b)?, vec![])
    };
    let path = probe["target"]
        .as_str()
        .and_then(|v| v.strip_prefix(&format!("{PREFIX}{}", b.service)))
        .ok_or(INVALID)?;
    let mut req = json!({"method":b.method,"url":path,"headers":b.headers});
    if let Some(body) = probe.get("body") {
        req["body"] = json!({"kind":"json","value":body})
    }
    let mut fields = a
        .response
        .as_object()
        .ok_or(INCOMPLETE)?
        .iter()
        .map(|(key, v)| (format!("/{key}"), v.clone()))
        .collect::<serde_json::Map<String, Value>>();
    if a.status >= 400 {
        for (i, code) in a.codes.iter().enumerate() {
            fields.insert(format!("/error/issues/{i}/code"), json!(code));
        }
    }
    let suite = json!({"schema":"antigem.api-suite/v1","id":"drift","environment":"local","seed":137,
        "cases":[{"id":"regression","service":b.service,"steps":[{"id":"check","status":a.status,"request":req}],
        "assertions":{"check":{"json":fields}}}]});
    let digest = hash(
        json!([a.id, b.id, revision, suite, removed])
            .to_string()
            .as_bytes(),
    );
    if reviewed.as_ref().is_some_and(|v| v != &digest) {
        return Err(STALE);
    }
    let mut result = json!({"sent":false,"enabled":false,"review":digest,"removed":removed,"review_required":reviewed.is_none(),
         "request":req,"oracle":{"status":a.status,"fields":fields},"comparison":diff(plan,a,b)?});
    if reviewed.is_some() {
        result["suite"] = suite
    }
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    schema: String,
    project: String,
    records: Vec<Record>,
}
/// Detached playback is stateless. Validate the entire packet even if only
/// one record was requested. A digest is an integrity check, never a grant.
pub(super) fn detached(plan: &Plan, bundle: Value, digest: &str, id: u64) -> Result<Value> {
    let bytes = bundle.to_string();
    if bytes.len() > 412000 || digest != hash(bytes.as_bytes()) {
        return Err(STALE);
    }
    let data: Bundle = serde_json::from_value(bundle).map_err(|_| INVALID)?;
    if data.schema != "antigem.synthetic-traces/v1"
        || data.project != plan.source.id
        || data.records.is_empty()
        || data.records.len() > MAX
    {
        return Err(INVALID);
    }
    let mut ids = BTreeSet::new();
    for row in &data.records {
        row.full()?;
        if row.project != data.project
            || !ids.insert(row.id)
            || !row.path.starts_with('/')
            || !row.path[1..].split('/').all(safe)
            || !safe(&row.route)
            || !safe(&row.service)
            || !safe(&row.account)
            || row.query.len() > 32
            || row.headers.len() > 16
            || row
                .headers
                .iter()
                .any(|(k, _)| !field(k) || !(k.starts_with("x-fixture-") || k == "x-client-locale"))
            || row.query.iter().any(|(k, _)| !field(k))
            || row.allowed.iter().chain(&row.observed).any(|n| !field(n))
        {
            return Err(ACCESS);
        }
        let mut public = json!(row);
        public["path"] = json!(&row.path[1..]);
        if public.to_string().len() > 8500
            || files::screen(&public).is_err()
            || scripts::screen(&public).is_err()
            || crate::server::client::credentials_in(&public.to_string())
        {
            return Err(ACCESS);
        }
    }
    let row = data.records.iter().find(|v| v.id == id).ok_or(MISS)?;
    http_service(plan, &row.service)?;
    play(plan, row)
}
