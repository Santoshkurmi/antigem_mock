use super::*;
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    #[serde(rename = "journey_status")]
    Status { run: Option<String> },
    #[serde(rename = "journey_begin")]
    Begin {
        expected: u64,
        request: Start,
        #[serde(default)]
        recover: bool,
    },
    #[serde(rename = "journey_compare")]
    Compare { first: String, second: String },
    #[serde(rename = "journey_control")]
    Control { expected: u64, request: Control },
    #[serde(rename = "journey_fork")]
    Fork {
        expected: u64,
        run: String,
        target: String,
        fault: Option<String>,
        #[serde(default)]
        paused: bool,
    },
    #[serde(rename = "journey_execute")]
    Execute { expected: u64, run: String },
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Pause { run: String },
    Resume { run: String },
    Revoke { run: String },
    Reconcile { run: String },
    Release { run: String, status: String },
    Adapter { adapter: String, enabled: bool },
}
impl Desk {
    fn begin(
        &mut self,
        request: Start,
        parent: Option<String>,
        link: &Link,
        keys: &auth::Keys,
        now: u64,
    ) -> Result<Value> {
        if self.runs.len() >= 32 {
            return Err(LIMIT);
        }
        if self.runs.contains_key(&request.run) {
            return Err(STALE);
        }
        if request.project != link.config.project
            || request.tenant != link.auth
            || request.run == "main"
            || !safe(&request.run)
            || !safe(&request.actor)
            || !matches!(
                request.fault.as_str(),
                "" | "http" | "socket" | "chat" | "hold"
            )
        {
            return Err(DENIED);
        }
        if request.order.to_string().len() > 8192 || !request.order.is_object() {
            return Err(INVALID_LINK);
        }
        files::screen(&request.order)?;
        let key = keys.by_id(request.key_id).ok_or(DENIED)?;
        if key.scopes != Some([Scope::Service].into())
            || key.provider.is_some()
            || key.models.is_some()
            || key.hints.account.as_ref() != Some(&request.tenant)
        {
            return Err(DENIED);
        }
        if let Some(id) = request.chat_key_id {
            let chat = keys.by_id(id).ok_or(DENIED)?;
            if chat.provider != Some(Provider::Openai)
                || chat.scopes != Some([Scope::Generate].into())
                || chat.hints.account.as_ref() != Some(&request.tenant)
                || !chat
                    .models
                    .is_some_and(|v| v.len() == 1 && v.contains(&link.config.model))
            {
                return Err(DENIED);
            }
        }
        let correlation = format!(
            "case-{}",
            &hash(
                json!([
                    request.project,
                    request.tenant,
                    request.actor,
                    request.run,
                    request.order
                ])
                .to_string()
                .as_bytes()
            )[..32]
        );
        let mut row = Run {
            paused: request.paused,
            fault: request.fault.clone(),
            start: request,
            parent,
            correlation,
            revoked: false,
            executing: false,
            order: None,
            total: None,
            event: None,
            state: "confirmed".into(),
            notified: vec![],
            acked: false,
            chat: false,
            message: None,
            missing: false,
            history: VecDeque::new(),
            serial: 0,
            changes: vec![],
        };
        row.record(
            now,
            "host",
            if row.parent.is_some() {
                "forked"
            } else {
                "started"
            },
        );
        let view = row.summary();
        self.runs.insert(row.start.run.clone(), row);
        Ok(view)
    }
    fn status(&mut self, link: Option<&Link>, hub: &socket::Hub, now: u64) -> Value {
        for r in self.runs.values_mut() {
            r.observe(hub, now)
        }
        let mut result = self
            .runs
            .values()
            .map(|v| {
                let mut s = v.summary();
                s.as_object_mut().unwrap().remove("timeline");
                s.as_object_mut().unwrap().remove("changes");
                s
            })
            .collect::<Vec<_>>();
        result.sort_by_key(|v| v["run"].as_str().map(String::from));
        json!({"link":link.map(Link::view),"disabled":self.disabled,"runs":result})
    }
    fn compare(&self, first: &str, second: &str) -> Result<Value> {
        let a = self.runs.get(first).ok_or(MISS)?;
        let b = self.runs.get(second).ok_or(MISS)?;
        let normalize = |r: &Run| {
            json!({"total_cents":r.total,"order":r.order,"status":r.state,"acknowledged":r.acked,
            "missing":r.missing,"chat":r.chat,"pending":r.pending(),"changes":r.changes})
        };
        let x = normalize(a);
        let y = normalize(b);
        let fields = x
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| x[*k] != y[*k])
            .collect::<Vec<_>>();
        Ok(
            json!({"same_input":a.start.order==b.start.order&&a.start.actor==b.start.actor&&a.start.tenant==b.start.tenant,
            "same_effects":fields.is_empty(),"changed":fields,"first":x,"second":y,"both_passed":a.pending().is_empty()&&b.pending().is_empty()}),
        )
    }
    fn act(&mut self, op: Control, link: &Link, hub: &mut socket::Hub, now: u64) -> Result<Value> {
        let target = match &op {
            Control::Adapter { adapter, enabled } => {
                if !matches!(adapter.as_str(), "socket" | "chat" | "http") {
                    return Err(INVALID_LINK);
                }
                if *enabled {
                    self.disabled.remove(adapter);
                } else {
                    self.disabled.insert(adapter.clone());
                }
                for r in self.runs.values_mut().filter(|r| !r.revoked) {
                    r.record(now, adapter, if *enabled { "enabled" } else { "disabled" })
                }
                return Ok(self.status(Some(link), hub, now));
            }
            Control::Pause { run }
            | Control::Resume { run }
            | Control::Revoke { run }
            | Control::Reconcile { run }
            | Control::Release { run, .. } => run,
        };
        let r = self
            .runs
            .get_mut(target)
            .filter(|r| !r.revoked)
            .ok_or(DENIED)?;
        r.observe(hub, now);
        match op {
            Control::Pause { .. } if !r.paused => {
                r.paused = true;
                r.record(now, "host", "paused")
            }
            Control::Resume { .. } if r.paused => {
                r.paused = false;
                r.record(now, "host", "resumed")
            }
            Control::Revoke { .. } => {
                r.revoked = true;
                hub.withdraw(&r.start.run, &r.start.actor, r.start.key_id);
                r.record(now, "host", "revoked");
            }
            Control::Release { status, .. }
                if r.fault == "hold"
                    && r.order.is_some()
                    && matches!(status.as_str(), "confirmed" | "packed" | "delayed") =>
            {
                r.state = status;
                r.fault.clear();
                r.record(now, "manual", "released")
            }
            Control::Reconcile { .. } if !r.paused && r.fault != "hold" => {
                if r.missing {
                    return Err(FAILED);
                }
                if !r.acked
                    && let Some(event) = &r.event
                    && !r
                        .notified
                        .iter()
                        .any(|id| hub.retained(id, event, now) && !hub.confirmed(id, event))
                {
                    r.notified.clear();
                }
                r.fault.clear();
                r.record(now, "host", "reconciled")
            }
            _ => return Err(STALE),
        }
        r.publish(link, hub, now, self.disabled.contains("socket"));
        Ok(r.summary())
    }
}
fn begin(
    book: &mut Registry,
    keys: &auth::Keys,
    request: Start,
    parent: Option<String>,
    recover: bool,
    now: u64,
) -> Result<Value> {
    let plan = book.active.as_ref().ok_or(MISS)?;
    let link = plan.link.as_deref().ok_or(MISS)?;
    let source = &link.config.source;
    let model = plan.models.get(source).ok_or(MISS)?;
    let run = request.run.clone();
    let actor = data::Actor::journey(source, &request.tenant, &run, &request.actor);
    let out = book.journeys.begin(request, parent, link, keys, now)?;
    let receipt =
        book.database
            .journey_receipt(model, &actor, &book.journeys.runs[&run].correlation, now);
    match (receipt, recover) {
        (Ok(None), false) => Ok(out),
        (Ok(Some(notice)), true) => {
            book.journeys.runs.get_mut(&run).unwrap().paused = true;
            committed(book, &run, notice, &mut json_reply(200, Value::Null), now);
            let row = book.journeys.runs.get_mut(&run).unwrap();
            row.record(now, "database", "receipt_recovered");
            Ok(row.summary())
        }
        _ => {
            book.journeys.runs.remove(&run);
            Err(STALE)
        }
    }
}
fn apply(s: &State, action: Action) -> Result<Value> {
    let keys = s.keys.lock().unwrap();
    let mut book = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
    let revision = book.revision;
    let now = s.clock.now();
    let Registry {
        active,
        journeys,
        sockets,
        ..
    } = &mut *book;
    let link = active.as_ref().and_then(|p| p.link.as_deref());
    journeys.sweep(sockets, now, &|id| keys.is_live(id));
    match action {
        Action::Status { run: None } => Ok(journeys.status(link, sockets, now)),
        Action::Status { run: Some(run) } => Ok(journeys.runs.get(&run).ok_or(MISS)?.summary()),
        Action::Compare { first, second } => journeys.compare(&first, &second),
        Action::Begin {
            expected,
            request,
            recover,
        } if expected == revision => begin(&mut book, &keys, request, None, recover, now),
        Action::Control { expected, request } if expected == revision => {
            journeys.act(request, link.ok_or(MISS)?, sockets, now)
        }
        Action::Fork {
            expected,
            run,
            target,
            fault,
            paused,
        } if expected == revision => {
            let previous = journeys
                .runs
                .get(&run)
                .filter(|r| !r.revoked)
                .ok_or(DENIED)?;
            let mut request = previous.start.clone();
            request.run = target;
            request.paused = paused;
            if let Some(fault) = fault {
                request.fault = fault
            }
            begin(&mut book, &keys, request, Some(run), false, now)
        }
        _ => Err(STALE),
    }
}
pub(in crate::server) async fn control(s: &Arc<State>, bytes: &[u8]) -> Reply {
    if s.services.is_none() {
        return error(404, "unknown_route");
    }
    let reply = match parse(bytes, Format::Json) {
        Ok(Action::Execute { expected, run }) => drive::execute(s, expected, run).await,
        Ok(v) => apply(s, v),
        Err(e) => Err(e),
    };
    reply.map_or_else(failure, |v| json_reply(200, v))
}
