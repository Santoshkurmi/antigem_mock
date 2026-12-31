use super::*;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    RenameTable {
        from: String,
        to: String,
    },
    Rename {
        table: String,
        from: String,
        to: String,
    },
    Add {
        table: String,
        field: String,
        value: Value,
    },
    Drop {
        table: String,
        field: String,
    },
    DropTable {
        table: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    service: String,
    database: Value,
    edits: Vec<Edit>,
}

fn replace_database(source: &mut Value, service: &str, database: &Value) -> Result<()> {
    let row = source["services"]
        .as_array_mut()
        .ok_or(STORE)?
        .iter_mut()
        .find(|v| v["id"] == service)
        .ok_or(EMPTY)?;
    row["database"] = database.clone();
    Ok(())
}

fn read_keys(sql: &Connection, service: &str) -> Result<Vec<(String, String, String)>> {
    let mut query = sql
        .prepare(
            "SELECT tenant,run,snapshot FROM datasets WHERE service=? ORDER BY tenant,run,snapshot",
        )
        .map_err(|_| STORE)?;
    query
        .query_map([service], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| STORE)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| STORE)
}

fn transform(state: &mut Records, edits: &[Edit], next: &Model) -> Result<usize> {
    let mut changed = 0;
    for edit in edits {
        match edit {
            Edit::RenameTable { from, to } => {
                if !safe(from)
                    || !safe(to)
                    || state.rows.contains_key(to)
                    || !next.collections.contains_key(to)
                {
                    return Err(CONFLICT);
                }
                if let Some(rows) = state.rows.remove(from) {
                    changed += rows.len();
                    state.rows.insert(to.clone(), rows);
                    for asset in state.assets.values_mut().filter(|item| item.table == *from) {
                        asset.table = to.clone();
                    }
                }
            }
            Edit::DropTable { table } => {
                if next.collections.contains_key(table) {
                    return Err(CONFLICT);
                }
                changed += state.rows.remove(table).map_or(0, |rows| rows.len());
            }
            Edit::Rename { table, from, to } => {
                if !column(from) || !column(to) {
                    return Err(BAD);
                }
                for row in state
                    .rows
                    .get_mut(table)
                    .into_iter()
                    .flat_map(|rows| rows.values_mut())
                {
                    let values = row.data.as_object_mut().ok_or(STORE)?;
                    if values.contains_key(to) {
                        return Err(CONFLICT);
                    }
                    if let Some(v) = values.remove(from) {
                        values.insert(to.clone(), v);
                        changed += 1;
                    }
                }
            }
            Edit::Add {
                table,
                field,
                value,
            } => {
                if !column(field) {
                    return Err(BAD);
                }
                validate_value(value)?;
                for row in state
                    .rows
                    .get_mut(table)
                    .into_iter()
                    .flat_map(|rows| rows.values_mut())
                {
                    if row.data.get(field).is_none() {
                        row.data[field] = value.clone();
                        changed += 1
                    }
                }
            }
            Edit::Drop { table, field } => {
                if !column(field) {
                    return Err(BAD);
                }
                for row in state
                    .rows
                    .get_mut(table)
                    .into_iter()
                    .flat_map(|rows| rows.values_mut())
                {
                    changed += usize::from(
                        row.data
                            .as_object_mut()
                            .ok_or(STORE)?
                            .remove(field)
                            .is_some(),
                    );
                }
            }
        }
    }
    state.generation = state.generation.checked_add(1).ok_or(QUOTA)?;
    // Keep evidence of a committed operation, but never serve an old payload
    // under a changed field-visibility contract.
    for receipt in state.receipts.values_mut() {
        receipt.digest.clear();
        receipt.result = Answer::new(409, json!({"error":{"code":"migrated_receipt"}}));
    }
    next.refresh(state)?;
    next.check(state)?;
    for rows in state.rows.values() {
        for row in rows.values() {
            validate_value(&row.data)?;
        }
    }
    state.verify_links(true)?;
    Ok(changed)
}

impl Records {
    pub(in crate::server::custom::services::data) fn recover_jobs(&mut self) -> bool {
        let mut changed = self.scheduler.recover(self.clock, false);
        for job in self.jobs.values_mut().filter(|j| j.state == "running") {
            job.state = "reconcile".into();
            changed = true;
        }
        changed
    }
}

impl Store {
    pub(in crate::server::custom::services) fn reconcile(&mut self, plan: &Plan) -> Result<()> {
        if plan.models.is_empty() {
            return Ok(());
        }
        let conn = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = conn.transaction().map_err(|_| STORE)?;
        for (service, model) in &plan.models {
            for (tenant, run, snapshot) in read_keys(&tx, service)? {
                let key = Key {
                    service,
                    tenant: &tenant,
                    run: &run,
                    snapshot: &snapshot,
                };
                let mut state = load(&tx, model, key)?.ok_or(STORE)?;
                state.verify_links(true)?;
                if snapshot.is_empty()
                    && model
                        .scheduler
                        .as_ref()
                        .is_some_and(|rules| !state.scheduler.compatible(rules))
                {
                    return Err(CONFLICT);
                }
                let before = state.indexes.clone();
                let values = hash(&serde_json::to_vec(&state.rows).map_err(|_| STORE)?);
                model.refresh(&mut state)?;
                if before != state.indexes
                    || values != hash(&serde_json::to_vec(&state.rows).map_err(|_| STORE)?)
                {
                    return Err(STORE);
                }
                if !self.readonly && snapshot.is_empty() && state.recover_jobs() {
                    state.revision = state.revision.checked_add(1).ok_or(STORE)?;
                    save(&tx, model, key, &state)?;
                }
            }
        }
        tx.commit().map_err(|_| STORE)?;
        Ok(())
    }

    pub(in crate::server::custom::services) fn recover_plan(&self, plan: &Plan) -> Result<Plan> {
        let db = &self.db.as_ref().ok_or(STORE)?.sql;
        let mut source = json!(plan.source);
        let mut recovered = false;
        for (service, model) in &plan.models {
            let mut current = model.digest.clone();
            for _ in 0..32 {
                let row=db.query_row("SELECT after_hash,definition FROM migrations WHERE service=? AND before_hash=?",
                    params![service,current],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))
                    .optional().map_err(|_|CONFLICT)?;
                let Some((next, raw)) = row else { break };
                let definition = decode(raw.as_bytes(), Format::Json)?;
                if hash(definition.to_string().as_bytes()) != next {
                    return Err(STORE);
                }
                replace_database(&mut source, service, &definition)?;
                current = next;
                recovered = true;
            }
        }
        if !recovered {
            return Err(CONFLICT);
        }
        Plan::compile(serde_json::from_value(source).map_err(|_| STORE)?)
    }

    pub(in crate::server::custom::services) fn migrate(
        &mut self,
        plan: &Plan,
        input: Value,
        approval: Option<String>,
    ) -> Result<(Value, Option<Plan>)> {
        self.migrate_with(plan, input, approval, |_| Ok(()))
    }
    fn migrate_with(
        &mut self,
        plan: &Plan,
        input: Value,
        approval: Option<String>,
        mut checkpoint: impl FnMut(&str) -> Result<()>,
    ) -> Result<(Value, Option<Plan>)> {
        if self.readonly {
            return Err(DENIED);
        }
        let digest = hash(input.to_string().as_bytes());
        let Request {
            service,
            database,
            edits,
        } = serde_json::from_value(input).map_err(|_| BAD)?;
        if edits.len() > 64 {
            return Err(QUOTA);
        }
        let old = plan.models.get(&service).ok_or(EMPTY)?;
        let mut source = json!(plan.source);
        replace_database(&mut source, &service, &database)?;
        let next = Plan::compile(serde_json::from_value(source).map_err(|_| BAD)?)?;
        let model = next.models.get(&service).ok_or(EMPTY)?;
        if old.version.checked_add(1) != Some(model.version) {
            return Err(CONFLICT);
        }
        let mut dropped = vec![];
        for (name, prior) in &old.collections {
            let dest = edits
                .iter()
                .find_map(|e| match e {
                    Edit::RenameTable { from, to } if from == name => Some(to),
                    _ => None,
                })
                .unwrap_or(name);
            if let Some(after) = model.collections.get(dest) {
                if prior.visibility != after.visibility {
                    return Err(DENIED);
                }
                for field in prior.schema["properties"].as_object().ok_or(STORE)?.keys() {
                    if !after.has(field) {
                        dropped.push(format!("{name}.{field}"))
                    }
                }
            } else {
                if !edits
                    .iter()
                    .any(|e| matches!(e,Edit::DropTable{table} if table==name))
                {
                    return Err(CONFLICT);
                }
                dropped.push(name.clone());
            }
        }
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| STORE)?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS migrations(service TEXT,before_hash TEXT,after_hash TEXT,definition TEXT,PRIMARY KEY(service,before_hash)) WITHOUT ROWID;").map_err(|_|STORE)?;
        let count: usize = tx
            .query_row(
                "SELECT count(*) FROM migrations WHERE service=?",
                [&service],
                |r| r.get(0),
            )
            .map_err(|_| STORE)?;
        if count >= 32 {
            return Err(QUOTA);
        }
        checkpoint("begin")?;
        let mut prior = vec![];
        let mut total = 0;
        let mut changed = 0;
        let mut blobs = 0;
        for (tenant, run, snapshot) in read_keys(&tx, &service)? {
            let key = Key {
                service: &service,
                tenant: &tenant,
                run: &run,
                snapshot: &snapshot,
            };
            let mut data = load(&tx, old, key)?.ok_or(STORE)?;
            prior.push(hash(&serde_json::to_vec(&data).map_err(|_| STORE)?));
            total += data.rows.values().map(BTreeMap::len).sum::<usize>();
            changed += transform(&mut data, &edits, model)?;
            blobs += data.assets.len();
            save(&tx, model, key, &data)?;
            checkpoint("dataset")?;
        }
        let review = hash(json!([old.digest, digest, prior]).to_string().as_bytes());
        let mut result = json!({"review":review,"from":old.version,"to":model.version,"datasets":prior.len(),
            "rows":total,"field_changes":changed,"retained_assets":blobs,"removed":dropped,
            "destructive":!dropped.is_empty()||edits.iter().any(|x|matches!(x,Edit::Drop{..}|Edit::DropTable{..})),"applied":false});
        let Some(value) = approval else {
            return Ok((result, None));
        };
        if value != review {
            return Err(REVIEW);
        }
        tx.execute(
            "INSERT INTO migrations VALUES (?,?,?,?)",
            params![service, old.digest, model.digest, database.to_string()],
        )
        .map_err(|_| STORE)?;
        tx.execute_batch("PRAGMA user_version=2")
            .map_err(|_| STORE)?;
        checkpoint("before_commit")?;
        tx.commit().map_err(|_| STORE)?;
        checkpoint("after_commit")?;
        result["applied"] = json!(true);
        Ok((result, Some(next)))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::process::Command;

    // Use a second process so the SQLite journal, not Rust unwinding, decides
    // recovery. The isolated child inherits no application credentials.
    #[test]
    fn process_loss_at_migration_boundaries() {
        const MODE: &str = "ANTIGEM_PRIVATE_MIGRATION_PROBE";
        if let Ok(stage) = std::env::var(MODE) {
            let req: Value = serde_json::from_str(include_str!(
                "../../../../../../../../examples/service-data.json"
            ))
            .unwrap();
            let mut plan = Plan::compile(serde_json::from_value(req.clone()).unwrap()).unwrap();
            let mut store = Store::default();
            store.configure(None, Some("case"), "persistent").unwrap();
            if let Err(d) = store.bind(&plan) {
                assert_eq!(d, Diagnostic("service_migration_required"));
                plan = store.recover_plan(&plan).unwrap();
                store.bind(&plan).unwrap();
            }
            store.reconcile(&plan).unwrap();
            let key = Key {
                service: "shop",
                tenant: "default",
                run: "main",
                snapshot: "",
            };
            let model = &plan.models["shop"];
            if let Some(expected) = stage.strip_prefix("check-") {
                assert_eq!(model.version.to_string(), expected);
                let state = load(&store.db.as_ref().unwrap().sql, model, key)
                    .unwrap()
                    .unwrap();
                assert_eq!(state.rows["products"]["p1"].data["name"], "Blue mug");
                assert_eq!(state.generation, model.version as u64);
                assert_eq!(state.assets["chart"].row, "p1");
                assert_eq!(state.jobs["invoice"].state, "pending");
                state.verify_links(true).unwrap();
                return;
            }
            let mut state = model.seed("default", 0).unwrap();
            let image = include_bytes!("../../../../../../../../fixtures/media/chart-16x12.png");
            state.assets.insert(
                "chart".into(),
                columns::Asset {
                    table: "products".into(),
                    row: "p1".into(),
                    mime: "image/png".into(),
                    sha256: hash(image),
                    base64: STANDARD.encode(image),
                },
            );
            state.jobs.insert(
                "invoice".into(),
                columns::Job {
                    kind: "invoice".into(),
                    state: "pending".into(),
                    due: 1000,
                },
            );
            save(&store.db.as_ref().unwrap().sql, model, key, &state).unwrap();
            let mut database = req["services"][0]["database"].clone();
            database["version"] = json!(2);
            let input = json!({"service":"shop","database":database,"edits":[]});
            let review = store.migrate(&plan, input.clone(), None).unwrap().0["review"]
                .as_str()
                .unwrap()
                .to_owned();
            let _ = store.migrate_with(&plan, input, Some(review), |place| {
                if stage == place {
                    std::process::exit(78)
                }
                Ok(())
            });
            panic!("fault point not reached")
        }
        for (stage, check) in [
            ("begin", "check-1"),
            ("dataset", "check-1"),
            ("before_commit", "check-1"),
            ("after_commit", "check-2"),
        ] {
            let root =
                std::env::temp_dir().join(crate::server::auth::random_id("migration-").unwrap());
            std::fs::create_dir(&root).unwrap();
            let run = |name: &str| {
                Command::new(std::env::current_exe().unwrap())
                    .arg("--exact")
                    .arg(std::thread::current().name().unwrap())
                    .env_clear()
                    .env(MODE, name)
                    .env("HOME", &root)
                    .current_dir(&root)
                    .output()
                    .unwrap()
            };
            let interrupted = run(stage);
            assert_eq!(
                interrupted.status.code(),
                Some(78),
                "{stage} {}",
                String::from_utf8_lossy(&interrupted.stdout)
            );
            let checked = run(check);
            assert!(
                checked.status.success(),
                "{stage} {}",
                String::from_utf8_lossy(&checked.stdout)
            );
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
