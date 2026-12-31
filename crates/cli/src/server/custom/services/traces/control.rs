use super::*;
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "trace_status")]
    Status {},
    #[serde(rename = "trace_review")]
    Review { expected: u64, policy: Policy },
    #[serde(rename = "trace_decide")]
    Decide {
        expected: u64,
        reviewed: String,
        approve: bool,
    },
    #[serde(rename = "trace_stop")]
    Stop { expected: u64 },
    #[serde(rename = "trace_purge")]
    Purge { expected: u64 },
    #[serde(rename = "trace_inspect")]
    Inspect { id: u64 },
    #[serde(rename = "trace_summary")]
    Summary {
        service: String,
        revision: Option<u64>,
    },
    #[serde(rename = "trace_infer")]
    Infer { ids: Vec<u64> },
    #[serde(rename = "trace_compare")]
    Compare { first: u64, second: u64 },
    #[serde(rename = "trace_play")]
    Play { id: u64 },
    #[serde(rename = "trace_play_bundle")]
    Detached {
        bundle: Value,
        digest: String,
        id: u64,
    },
    #[serde(rename = "trace_extract")]
    Extract {
        expected: u64,
        first: u64,
        second: u64,
        reduce: bool,
        reviewed: Option<String>,
    },
    #[serde(rename = "trace_export")]
    Export { ids: Vec<u64> },
    #[serde(rename = "trace_next")]
    Next { ticket: String, cursor: usize },
    #[serde(rename = "trace_cancel")]
    Cancel { ticket: String },
}
fn apply(s: &State, action: Action, owner: bool) -> Result<Value> {
    let keys = s.keys.lock().unwrap();
    let mut book = s.services.as_ref().ok_or(ACCESS)?.lock().unwrap();
    let Registry {
        active,
        revision,
        traces: desk,
        ..
    } = &mut *book;
    desk.sweep(&|id| keys.is_live(id));
    let revision = *revision;
    let project = active
        .as_ref()
        .map(|p| p.source.id.as_str())
        .unwrap_or_default();
    let plan = || active.as_ref().ok_or(STALE);
    match action {
        Action::Status {} => (),
        Action::Review { expected, policy } if expected == revision => {
            let key = keys.by_id(policy.key_id).ok_or(ACCESS)?;
            policy.validate(plan()?, &key)?;
            let review = hash(
                json!([
                    project,
                    expected,
                    policy,
                    crate::server::auth::random_id("review-")?
                ])
                .to_string()
                .as_bytes(),
            );
            desk.pending = Some(Pending {
                policy,
                review,
                revision,
                until: Instant::now() + Duration::from_secs(120),
            })
        }
        Action::Decide {
            expected,
            reviewed,
            approve,
        } if expected == revision => {
            if !owner {
                return Err(ACCESS);
            }
            if !desk
                .pending
                .as_ref()
                .is_some_and(|p| p.review == reviewed && p.revision == revision)
            {
                return Err(STALE);
            }
            let p = desk.pending.take().ok_or(STALE)?;
            if approve {
                desk.stop();
                desk.session = Some(Session {
                    revision,
                    remaining: p.policy.limit,
                    until: Instant::now() + Duration::from_millis(p.policy.ttl_ms),
                    policy: p.policy,
                })
            }
        }
        Action::Stop { expected } if expected == revision => desk.stop(),
        Action::Purge { expected } if expected == revision => {
            desk.stop();
            let mut h = desk.history.lock().unwrap();
            h.rows.retain(|v| v.project != project);
            h.rejected = 0;
            h.evicted = 0;
        }
        Action::Inspect { id } => {
            let h = desk.history.lock().unwrap();
            let row = h.get(project, id)?;
            row.full()?;
            return Ok(json!(row));
        }
        Action::Summary {
            service,
            revision: from,
        } => {
            return infer::summary(
                plan()?,
                &desk.history.lock().unwrap(),
                &service,
                from.unwrap_or(revision),
            );
        }
        Action::Infer { ids } => return infer::infer(plan()?, &desk.history.lock().unwrap(), &ids),
        Action::Compare { first, second } => {
            let h = desk.history.lock().unwrap();
            return compare::diff(plan()?, h.get(project, first)?, h.get(project, second)?);
        }
        Action::Detached { bundle, digest, id } => {
            return compare::detached(plan()?, bundle, &digest, id);
        }
        Action::Play { id } => {
            let h = desk.history.lock().unwrap();
            return compare::play(plan()?, h.get(project, id)?);
        }
        Action::Extract {
            first,
            second,
            expected,
            reduce,
            reviewed,
        } if expected == revision => {
            let h = desk.history.lock().unwrap();
            return compare::extract(
                plan()?,
                revision,
                h.get(project, first)?,
                h.get(project, second)?,
                reduce,
                reviewed,
            );
        }
        Action::Export { ids } => {
            if desk.export.is_some() {
                return Err(STALE);
            }
            compare::select(&desk.history.lock().unwrap(), project, &ids)?;
            let token = crate::server::auth::random_id("export-")?;
            let result = json!({"ticket":token,"cursor":0,"total":ids.len()});
            desk.export = Some(Export {
                token,
                ids,
                cursor: 0,
            });
            return Ok(result);
        }
        Action::Next { ticket, cursor } => {
            let job = desk
                .export
                .as_mut()
                .filter(|j| j.token == ticket && j.cursor == cursor)
                .ok_or(STALE)?;
            let records = desk.history.lock().unwrap();
            let rows = compare::select(&records, project, &job.ids)?;
            job.cursor = (cursor + 4).min(job.ids.len());
            if job.cursor < job.ids.len() {
                return Ok(json!({"ticket":ticket,"cursor":job.cursor,"total":job.ids.len()}));
            }
            let bundle =
                json!({"schema":"antigem.synthetic-traces/v1","project":project,"records":rows});
            let result = json!({"cursor":job.cursor,"total":job.ids.len(),"bundle":bundle,"digest":hash(bundle.to_string().as_bytes())});
            desk.export = None;
            return Ok(result);
        }
        Action::Cancel { ticket } if desk.export.as_ref().is_some_and(|v| v.token == ticket) => {
            desk.export = None;
            return Ok(json!({"cancelled":true}));
        }
        _ => return Err(STALE),
    }
    Ok(desk.status(project, revision))
}
pub(in crate::server) fn manage(s: &State, raw: &[u8], owner: bool) -> Reply {
    match parse(raw, Format::Json).and_then(|v| apply(s, v, owner)) {
        Ok(v) => json_reply(200, v),
        Err(e) => error(
            match e {
                ACCESS => 403,
                MISS => 404,
                INCOMPLETE | STALE => 409,
                LIMIT => 413,
                _ => 400,
            },
            e.0,
        ),
    }
}
