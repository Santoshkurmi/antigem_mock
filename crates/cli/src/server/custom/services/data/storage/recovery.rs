//! Private run backups and deliberately separate synthetic seed exchange.
use super::*;
use std::io::{Read, Write};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    schema: String,
    project: String,
    service: String,
    tenant: String,
    model: String,
    run: String,
    records: Records,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    digest: String,
    payload: Backup,
}
struct Staging(std::path::PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn digest_for(backup: &Backup) -> Result<String> {
    Ok(hash(&serde_json::to_vec(backup).map_err(|_| STORE)?))
}
fn backup_path(
    project: &str,
    service: &str,
    tenant: &str,
    name: &str,
) -> Result<std::path::PathBuf> {
    if !safe(name) {
        return Err(INVALID_DATA);
    }
    let root = crate::local_session::prepare()?;
    let id = hash(
        json!([project, service, tenant, name])
            .to_string()
            .as_bytes(),
    );
    Ok(root.join(format!("restore-{id}.json")))
}

fn write_backup(backup: Backup, name: &str) -> Result<String> {
    let destination = backup_path(&backup.project, &backup.service, &backup.tenant, name)?;
    if destination.symlink_metadata().is_ok() {
        return Err(CONFLICT);
    }
    let parent = destination.parent().ok_or(STORE)?;
    let mut count = 0;
    for item in std::fs::read_dir(parent).map_err(|_| STORE)? {
        if item
            .map_err(|_| STORE)?
            .file_name()
            .to_string_lossy()
            .starts_with("restore-")
        {
            count += 1;
        }
    }
    if count >= 64 {
        return Err(QUOTA);
    }
    let digest = digest_for(&backup)?;
    let envelope = Envelope {
        digest: digest.clone(),
        payload: backup,
    };
    let mut opts = std::fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let temp = parent.join(crate::server::auth::random_id(".restore-")?);
    let mut file = opts.open(&temp).map_err(|_| STORE)?;
    let guard = Staging(temp);
    let bytes = serde_json::to_vec(&envelope).map_err(|_| STORE)?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| STORE)?;
    drop(file);
    std::fs::hard_link(&guard.0, &destination).map_err(|_| STORE)?;
    drop(guard);
    #[cfg(unix)]
    File::open(parent)
        .and_then(|f| f.sync_all())
        .map_err(|_| STORE)?;
    Ok(digest)
}
fn read_backup(project: &str, key: Key<'_>, model: &Model, name: &str) -> Result<Envelope> {
    let path = backup_path(project, key.service, key.tenant, name)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|_| STORE)?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 + 4096 {
        return Err(STORE);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 || meta.nlink() != 1 {
            return Err(STORE);
        }
    }
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| STORE)?
        .take(MAX_BYTES as u64 + 4097)
        .read_to_end(&mut bytes)
        .map_err(|_| STORE)?;
    let packet: Envelope = serde_json::from_slice(&bytes).map_err(|_| STORE)?;
    let v = &packet.payload;
    if v.schema != "antigem.restore/v1"
        || v.service != key.service
        || v.tenant != key.tenant
        || v.project != project
        || v.model != model.digest
        || packet.digest != digest_for(v)?
    {
        return Err(STORE);
    }
    v.records.verify_links(true)?;
    model.check(&v.records)?;
    Ok(packet)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Task {
    Backup {
        name: String,
    },
    Restore {
        name: String,
        target: String,
    },
    Compare {
        snapshot: String,
    },
    Purge {},
    Retain {
        events: usize,
        finished_jobs: bool,
    },
    Job {
        id: String,
        kind: String,
        delay_ms: u64,
    },
    Transition {
        id: String,
        state: String,
    },
    Attach {
        name: String,
        table: String,
        row: String,
        mime: String,
        sha256: String,
        base64: String,
    },
    Detach {
        name: String,
    },
    Import {
        collection: String,
        rows: Vec<Value>,
        mapping: BTreeMap<String, String>,
    },
    Seed {
        selected: BTreeMap<String, Vec<String>>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    service: String,
    tenant: String,
    run: String,
    version: String,
    task: Task,
}

fn summary(r: &Records) -> Value {
    json!({"version":r.version(),"rows":r.rows.values().map(BTreeMap::len).sum::<usize>(),
           "bytes":serde_json::to_vec(r).map(|v|v.len()).unwrap_or_default(),"receipts":r.receipts.len(),
           "jobs":r.jobs.len(),"assets":r.assets.len(),"events":r.events.len()})
}
fn difference(current: &Records, other: &Records) -> Value {
    let mut tables = BTreeMap::new();
    for name in current.rows.keys().chain(other.rows.keys()) {
        let a = current.rows.get(name);
        let b = other.rows.get(name);
        let list = a
            .into_iter()
            .flat_map(|r| r.keys())
            .chain(b.into_iter().flat_map(|r| r.keys()))
            .collect::<BTreeSet<_>>();
        let changed = list
            .iter()
            .filter(|id| {
                a.and_then(|t| t.get(**id)).map(|r| &r.data)
                    != b.and_then(|t| t.get(**id)).map(|r| &r.data)
            })
            .count();
        tables.insert(name,json!({"changed":changed,"live":a.map_or(0,BTreeMap::len),"snapshot":b.map_or(0,BTreeMap::len)}));
    }
    json!({"live":summary(current),"snapshot":summary(other),"tables":tables})
}

fn seed(
    model: &Model,
    tenant: &str,
    records: &Records,
    selected: BTreeMap<String, Vec<String>>,
) -> Result<Value> {
    if selected.is_empty() {
        return Err(BAD);
    }
    let mut out = json!({});
    let mut bytes = 262144usize;
    for (name, ids) in selected {
        let table = model.collections.get(&name).ok_or(EMPTY)?;
        if table.visibility != Visibility::Tenant {
            return Err(DENIED);
        }
        let rows = records.rows.get(&name).ok_or(EMPTY)?;
        let unique = ids.iter().collect::<BTreeSet<_>>();
        if ids.len() != unique.len() {
            return Err(CONFLICT);
        }
        let mut export = vec![];
        for (key, row) in rows {
            if !unique.is_empty() && !unique.contains(key) {
                continue;
            }
            let mut item = table.display(key, row);
            if let Some(fields) = item.as_object_mut() {
                fields.retain(|k, _| !table.computed.contains_key(k));
            }
            validate_value(&item)?;
            bytes = bytes.checked_sub(item.to_string().len()).ok_or(QUOTA)?;
            export.push(item)
        }
        if !unique.is_empty() && export.len() != unique.len() {
            return Err(EMPTY);
        }
        out[&name] = json!(export);
    }
    Ok(json!({"schema":"antigem.seed/v1","seeds":{(tenant):out},
        "excluded":["hidden_columns","private_assets","jobs","grants","events","receipts","owned_rows"]}))
}

impl Store {
    pub(in crate::server::custom::services) fn maintain(
        &mut self,
        plan: &Plan,
        input: Value,
        approval: Option<String>,
        export_only: bool,
        now: u64,
    ) -> Result<Value> {
        let requested = hash(input.to_string().as_bytes());
        let Request {
            service,
            tenant,
            run,
            version,
            task,
        } = serde_json::from_value(input).map_err(|_| INVALID_DATA)?;
        if !safe(&tenant) || !safe(&run) || export_only != matches!(task, Task::Seed { .. }) {
            return Err(DENIED);
        }
        if self.readonly && !matches!(task, Task::Seed { .. } | Task::Compare { .. }) {
            return Err(DENIED);
        }
        let model = plan.models.get(&service).ok_or(EMPTY)?;
        let project = &plan.source.id;
        let now = self.epoch.saturating_add(now);
        let mut key = Key {
            service: &service,
            tenant: &tenant,
            run: &run,
            snapshot: "",
        };
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(if self.readonly {
                TransactionBehavior::Deferred
            } else {
                TransactionBehavior::Immediate
            })
            .map_err(|_| STORE)?;
        let mut state = load(&tx, model, key)?.unwrap_or(model.seed(&tenant, now)?);
        if state.expire(now)? {
            model.refresh(&mut state)?
        }
        if state.version() != version {
            return Err(CONFLICT);
        }
        let before = summary(&state);
        let mut extra = Value::Null;
        let mut restored = None;
        let mut backup = None;
        let mut selected = None;
        let mut destructive = false;
        let mut changes = vec![];
        let mut attached = None;
        match task {
            Task::Backup { name } => {
                backup_path(project, &service, &tenant, &name)?;
                state.verify_links(true)?;
                backup = Some(name)
            }
            Task::Restore { name, target } => {
                if !safe(&target) || target == run {
                    return Err(CONFLICT);
                }
                let packet = read_backup(project, key, model, &name)?;
                extra = json!({"backup_digest":packet.digest,"source":packet.payload.run,"target":target});
                state = packet.payload.records;
                if state.receipt_run.is_none() {
                    state.receipt_run = Some(packet.payload.run);
                }
                state.generation = state.generation.checked_add(1).ok_or(QUOTA)?;
                state.recover_jobs();
                state.scheduler.recover(now, true);
                state.expire(now)?;
                restored = Some(target);
            }
            Task::Compare { snapshot } => {
                if !safe(&snapshot) {
                    return Err(INVALID_DATA);
                }
                let other = load(
                    &tx,
                    model,
                    Key {
                        snapshot: &snapshot,
                        ..key
                    },
                )?
                .ok_or(EMPTY)?;
                return Ok(difference(&state, &other));
            }
            Task::Purge {} => {
                let generation = state.generation.checked_add(1).ok_or(QUOTA)?;
                state = Records {
                    generation,
                    clock: now,
                    ..Default::default()
                };
                destructive = true;
            }
            Task::Retain {
                events,
                finished_jobs,
            } => {
                if events > EVENTS {
                    return Err(QUOTA);
                }
                while state.events.len() > events {
                    state.events.pop_front();
                }
                if finished_jobs {
                    state
                        .jobs
                        .retain(|_, j| !matches!(j.state.as_str(), "complete" | "cancelled"))
                }
                destructive = true;
            }
            Task::Job { id, kind, delay_ms } => {
                if !safe(&id)
                    || !safe(&kind)
                    || delay_ms > 86_400_000
                    || state.jobs.contains_key(&id)
                {
                    return Err(INVALID_DATA);
                }
                state.jobs.insert(
                    id,
                    columns::Job {
                        kind,
                        state: "pending".into(),
                        due: now.saturating_add(delay_ms),
                    },
                );
            }
            Task::Transition { id, state: next } => {
                let job = state.jobs.get_mut(&id).ok_or(EMPTY)?;
                if !matches!(
                    (job.state.as_str(), next.as_str()),
                    ("pending", "running" | "cancelled")
                        | ("running" | "reconcile", "complete" | "cancelled")
                ) || next == "running" && now < job.due
                {
                    return Err(CONFLICT);
                }
                job.state = next;
            }
            Task::Attach {
                name,
                table,
                row,
                mime,
                sha256,
                base64,
            } => {
                if !safe(&name) || state.assets.contains_key(&name) {
                    return Err(CONFLICT);
                }
                let asset = columns::Asset {
                    table,
                    row,
                    mime,
                    sha256,
                    base64,
                };
                let size = asset.verify(&state, true)?;
                if model.scheduler.is_some() {
                    attached = Some(
                        json!({"name":"upload_attached","data":{"asset":name,"table":asset.table,"row":asset.row,"bytes":size}}),
                    );
                }
                state.assets.insert(name, asset);
            }
            Task::Detach { name } => {
                state.assets.remove(&name).ok_or(EMPTY)?;
                destructive = true;
            }
            Task::Import {
                collection,
                rows,
                mapping,
            } => {
                if !(1..=64).contains(&rows.len()) || mapping.len() > 64 {
                    return Err(QUOTA);
                }
                let actor = Actor {
                    service: service.clone(),
                    tenant: tenant.clone(),
                    run: run.clone(),
                    name: "import".into(),
                    subject: None,
                    scopes: BTreeSet::new(),
                    preview: false,
                };
                if model
                    .collections
                    .get(&collection)
                    .is_none_or(|c| c.visibility != Visibility::Tenant || c.checkout.is_some())
                {
                    return Err(DENIED);
                }
                for row in rows {
                    let mut value = json!({});
                    for (name, v) in row.as_object().ok_or(BAD)? {
                        let dest = mapping.get(name).unwrap_or(name);
                        if value.get(dest).is_some() {
                            return Err(CONFLICT);
                        }
                        value[dest] = v.clone();
                    }
                    let op = serde_json::from_value(
                        json!({"op":"create","collection":collection,"value":value}),
                    )
                    .map_err(|_| BAD)?;
                    model.change(&mut state, &actor, op, &mut changes)?;
                }
            }
            Task::Seed { selected: include } => {
                let data = seed(model, &tenant, &state, include)?;
                extra = json!({"seed_digest":hash(data.to_string().as_bytes()),"excluded":data["excluded"]});
                selected = Some(data);
            }
        }
        if let Some(ref target) = restored {
            key.run = target;
            if load(&tx, model, key)?.is_some() {
                return Err(CONFLICT);
            }
        } else if backup.is_none() && selected.is_none() {
            state.revision = state.revision.checked_add(1).ok_or(QUOTA)?;
            if let Some(message) = attached {
                state.event("attach", &[]);
                if let Some(v) = state.events.back_mut() {
                    v["messages"] = json!([message]);
                }
            } else if !changes.is_empty() {
                state.event("import", &changes);
            }
        }
        model.refresh(&mut state)?;
        model.check(&state)?;
        if serde_json::to_vec(&state).map_err(|_| STORE)?.len() > MAX_BYTES {
            return Err(QUOTA);
        }
        let after = summary(&state);
        let review = hash(
            json!([project, model.digest, requested, version, extra])
                .to_string()
                .as_bytes(),
        );
        let mut response = json!({"review":review,"before":before,"after":after,"details":extra,
            "destructive":destructive,"applied":false});
        let Some(token) = approval else {
            return Ok(response);
        };
        if token != review {
            return Err(REVIEW);
        }
        if let Some(seed) = selected {
            response["export"] = seed;
        } else if let Some(name) = backup {
            response["backup_digest"] = json!(write_backup(
                Backup {
                    schema: "antigem.restore/v1".into(),
                    project: project.clone(),
                    service,
                    tenant,
                    model: model.digest.clone(),
                    run,
                    records: state
                },
                &name
            )?);
        } else {
            save(&tx, model, key, &state)?;
        }
        tx.commit().map_err(|_| STORE)?;
        response["applied"] = json!(true);
        Ok(response)
    }
}
