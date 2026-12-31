use super::*;
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "action_status")]
    Status {},
    #[serde(rename = "action_define")]
    Define {
        expected: u64,
        profile: Box<Profile>,
    },
    #[serde(rename = "action_review")]
    Review {
        expected: u64,
        scope: Subject,
        request: Request,
        via: String,
    },
    #[serde(rename = "action_decide")]
    Decide {
        expected: u64,
        receipt: String,
        reviewed: String,
        approve: bool,
    },
    #[serde(rename = "action_revoke")]
    Revoke { expected: u64, receipt: String },
    #[serde(rename = "action_invoke")]
    Invoke {
        expected: u64,
        scope: Subject,
        request: Request,
    },
    #[serde(rename = "action_result")]
    Result { receipt: String },
    #[serde(rename = "action_answer")]
    Answer {
        expected: u64,
        receipt: String,
        value: Value,
    },
    #[serde(rename = "action_cancel")]
    Cancel { expected: u64, receipt: String },
    #[serde(rename = "action_reconcile")]
    Reconcile {
        expected: u64,
        receipt: String,
        outcome: String,
    },
    #[serde(rename = "action_disable")]
    Disable {},
}
fn failure(e: Diagnostic) -> Reply {
    let status = match e {
        IO | ISOLATION | UNSUPPORTED => 503,
        STALE | UNCERTAIN => 409,
        DENIED => 403,
        LIMIT => 413,
        _ => 400,
    };
    error(status, e.0)
}
fn apply(
    s: &Arc<State>,
    action: Action,
    owner: bool,
    operator: &str,
    lease: Option<Lease>,
) -> Result<Value> {
    let grant = match &action {
        Action::Review { scope, .. } | Action::Invoke { scope, .. } => {
            Some(s.keys.lock().unwrap().by_id(scope.key_id).ok_or(DENIED)?)
        }
        _ => None,
    };
    let mut book = s.services.as_ref().ok_or(DENIED)?.lock().unwrap();
    let Registry {
        active,
        revision,
        actions: desk,
        ..
    } = &mut *book;
    let revision = *revision;
    let active = active.as_ref();
    let project = active.map(|p| p.source.id.as_str()).unwrap_or_default();
    desk.permits
        .retain(|_, p| p.until > Instant::now() && !expired(&p.lease));
    match action {
        Action::Status {} => (),
        Action::Define { expected, profile } if expected == revision => {
            if desk.get(&profile.id).is_ok() || desk.temporary.len() >= 16 {
                return Err(STALE);
            }
            if project != profile.project
                || active.and_then(|v| v.lookup(&profile.service)).is_none()
            {
                return Err(INVALID);
            }
            profile.check(false)?;
            if desk.log.is_none() {
                desk.log = Some(log::Ledger::open(None)?)
            }
            desk.temporary
                .insert(profile.id.clone(), Arc::from(profile));
        }
        Action::Review {
            expected,
            scope,
            request,
            via,
        } if expected == revision => {
            let actor = match via.as_str() {
                "service" => "service".to_owned(),
                "collection" if scope.actor == "collection" => "collection".to_owned(),
                "operator" => format!("operator/{operator}"),
                _ => return Err(INVALID),
            };
            let job = desk.prepare(
                active.ok_or(STALE)?,
                revision,
                scope,
                request,
                grant.as_ref().ok_or(DENIED)?,
            )?;
            return desk.review(job, &actor, lease);
        }
        Action::Decide {
            expected,
            receipt,
            reviewed,
            approve,
        } if expected == revision => {
            if !owner {
                return Err(DENIED);
            }
            let p = desk
                .permits
                .get_mut(&receipt)
                .filter(|p| p.digest == reviewed && !p.approved)
                .ok_or(STALE)?;
            if approve {
                p.approved = true
            } else {
                desk.permits.remove(&receipt);
            }
        }
        Action::Revoke { expected, receipt } if expected == revision => {
            if desk.permits.remove(&receipt).is_none() {
                desk.running.get(&receipt).ok_or(STALE)?.stop();
            }
        }
        Action::Invoke {
            expected,
            scope,
            request,
        } if expected == revision => {
            let job = desk.prepare(
                active.ok_or(STALE)?,
                revision,
                scope,
                request,
                grant.as_ref().ok_or(DENIED)?,
            )?;
            return desk.start(s, job, &format!("operator/{operator}"));
        }
        Action::Result { receipt } => return desk.result(project, &receipt),
        Action::Answer {
            expected,
            receipt,
            value,
        } if expected == revision => return desk.answer(project, &receipt, &value),
        Action::Cancel { expected, receipt } if expected == revision => {
            desk.running.get(&receipt).ok_or(STALE)?.stop();
            return desk.result(project, &receipt);
        }
        Action::Reconcile {
            expected,
            receipt,
            outcome,
        } if expected == revision => {
            if !owner {
                return Err(DENIED);
            }
            if !matches!(outcome.as_str(), "confirmed" | "rejected") {
                return Err(INVALID);
            }
            let mut item = desk.result(project, &receipt)?;
            if item["state"] != "unknown" {
                return Err(STALE);
            }
            item["state"] = json!("reconciled");
            item["observed"] = json!(outcome);
            desk.log.as_ref().ok_or(IO)?.put(&item, false)?;
            return Ok(item);
        }
        Action::Disable {} => {
            if !owner {
                return Err(DENIED);
            }
            desk.disabled = true;
            desk.permits.clear();
            for running in desk.running.values() {
                running.stop()
            }
        }
        _ => return Err(STALE),
    }
    let mut result = desk.status(project, owner)?;
    result["revision"] = json!(revision);
    Ok(result)
}
pub(in crate::server) fn manage(
    s: &Arc<State>,
    bytes: &[u8],
    owner: bool,
    operator: &str,
    lease: Option<Lease>,
) -> Reply {
    parse(bytes, Format::Json)
        .and_then(|v| apply(s, v, owner, operator, lease))
        .map_or_else(failure, |v| json_reply(200, v))
}
fn begin(
    s: &Arc<State>,
    g: &Grant,
    service: &str,
    tail: &str,
    parts: &Parts,
    body: &[u8],
) -> Result<(u64, Value)> {
    let mut book = s.services.as_ref().ok_or(DENIED)?.lock().unwrap();
    #[cfg(feature = "realtime")]
    if !book.journeys.can_read(g) {
        return Err(DENIED);
    }
    let Registry {
        active,
        revision,
        actions: desk,
        runs,
        ..
    } = &mut *book;
    let plan = active.as_ref().ok_or(STALE)?;
    let scope = Subject {
        service: service.into(),
        tenant: g.hints.account.clone().ok_or(DENIED)?,
        actor: g.hints.actor.clone().unwrap_or_else(|| "default".into()),
        run: g.hints.run.clone().unwrap_or_else(|| "main".into()),
        key_id: g.id,
    };
    scope.valid(plan, g)?;
    if g.expected.is_some_and(|n| n != *revision)
        || runs
            .get(&(g.id, scope.run.clone()))
            .is_some_and(|r| r != revision)
    {
        return Err(STALE);
    }
    if parts.uri.query().is_some() || parts.headers.contains_key("content-encoding") {
        return Err(INVALID);
    }
    if parts.method == "GET" && body.is_empty() {
        let (name, id) = tail
            .split_once('/')
            .filter(|(name, id)| safe(name) && safe(id))
            .ok_or(INVALID)?;
        let row = desk.result(&plan.source.id, &identifier(&plan.source.id, &scope, id))?;
        if row["name"] != name || row["profile"] != desk.get(name)?.digest() {
            return Err(DENIED);
        }
        return Ok((*revision, row));
    }
    if !safe(tail)
        || parts.method != "POST"
        || parts.headers.get_all("content-type").iter().count() != 1
        || parts
            .headers
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_none_or(|s| s.split(';').next() != Some("application/json"))
    {
        return Err(INVALID);
    }
    let mut value = decode(body, Format::Json)?;
    if !value.is_object() || value.get("name").is_some() {
        return Err(INVALID);
    }
    value["name"] = json!(tail);
    let request = serde_json::from_value(value).map_err(|_| INVALID)?;
    let job = desk.prepare(plan, *revision, scope, request, g)?;
    Ok((*revision, desk.start(s, job, "service")?))
}
// Only a registered profile can occupy this endpoint. Unknown names never
// reach external adapters. The service credential and run determine scope.
pub(in crate::server) async fn route(
    s: &Arc<State>,
    g: &Grant,
    parts: &Parts,
    body: &[u8],
) -> Option<Reply> {
    let (service, path) = parts.uri.path().strip_prefix(PREFIX)?.split_once('/')?;
    if !safe(service) {
        return None;
    }
    let book = s.services.as_ref()?;
    let alias = if let Some(tail) = path.strip_prefix("_actions/") {
        if book
            .lock()
            .unwrap()
            .actions
            .get(tail.split('/').next()?)
            .is_err()
        {
            return None;
        }
        None
    } else {
        if parts.method != "POST" || !safe(path) {
            return None;
        }
        let registry = book.lock().unwrap();
        let plan = registry.active.as_ref()?;
        let profile = registry.actions.fixed.values().find(|p| {
            p.project == plan.source.id
                && p.service == service
                && p.post_path.as_deref() == Some(path)
        })?;
        // A host shortcut cannot replace a protected route, generated mount
        // or existing declarative endpoint.
        let Some(Service::Http {
            identity: None,
            document,
            ..
        }) = plan.lookup(service)
        else {
            return Some(failure(DENIED));
        };
        if plan.models.get(service).is_some_and(|m| m.mount == path)
            || document.routes.iter().any(|r| {
                r.method == "POST"
                    && r.path
                        .strip_prefix('/')
                        .is_some_and(|v| v == path || !v.contains('/') && v.starts_with('{'))
            })
        {
            return Some(failure(STALE));
        }
        Some(profile.clone())
    };
    let wrapped;
    let (tail, body) = if let Some(profile) = &alias {
        let Some(id) = parts
            .headers
            .get("idempotency-key")
            .and_then(|h| h.to_str().ok())
            .filter(|v| safe(v))
        else {
            return Some(failure(INVALID));
        };
        if parts.headers.get_all("idempotency-key").iter().count() != 1 {
            return Some(failure(INVALID));
        }
        let Ok(input) = decode(body, Format::Json) else {
            return Some(failure(INVALID));
        };
        let mode = match &profile.adapter {
            Adapter::Fixture => "fixture",
            Adapter::Manual => "manual",
            _ => "live",
        };
        wrapped = json!({"id":id,"input":input,"mode":mode})
            .to_string()
            .into_bytes();
        (profile.id.as_str(), wrapped.as_slice())
    } else {
        (path.strip_prefix("_actions/")?, body)
    };
    let (revision, mut row) = match begin(s, g, service, tail, parts, body) {
        Ok(v) => v,
        Err(e) => return Some(failure(e)),
    };
    if parts.method == "POST" {
        let until = Instant::now() + Duration::from_millis(5300);
        while row["state"] == "pending" && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(10)).await;
            if !s.keys.lock().unwrap().is_live(g.id) {
                return Some(failure(DENIED));
            }
            let book = book.lock().unwrap();
            if book.revision != revision {
                return Some(failure(STALE));
            }
            row = match book
                .actions
                .result(row["project"].as_str()?, row["receipt"].as_str()?)
            {
                Ok(v) => v,
                Err(e) => return Some(failure(e)),
            };
        }
    }
    let code = if parts.method == "GET" {
        200
    } else {
        row["status"].as_u64().unwrap_or(500) as u16
    };
    if alias.is_some() && row["state"] == "complete" && row.get("result").is_some() {
        let mut reply = json_reply(code, row["result"].take());
        reply
            .headers_mut()
            .insert("x-action-receipt", row["receipt"].as_str()?.parse().ok()?);
        return Some(reply);
    }
    Some(json_reply(code, row))
}
