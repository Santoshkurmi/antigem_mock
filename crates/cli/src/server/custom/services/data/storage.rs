use super::*;
mod migrate;
mod recovery;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    fs::File,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const APP: i64 = 0x41475331;
const MAX_RUNS: usize = 128;
struct Db {
    sql: Connection,
    project: String,
    _lock: Option<File>,
}
#[derive(Default)]
pub(in crate::server::custom::services) struct Store {
    location: Option<String>,
    db: Option<Db>,
    epoch: u64,
    seeded: bool,
    readonly: bool,
    queue_cursor: usize,
}

fn private_file(key: &str, readonly: bool) -> Result<(Connection, File)> {
    let folder = crate::local_session::prepare()?;
    let path = folder.join(format!("services-{key}.sqlite3"));
    let mut options = File::options();
    options
        .read(true)
        .write(!readonly)
        .create(!readonly)
        .truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        options.mode(0o600);
        if path
            .symlink_metadata()
            .is_ok_and(|m| !m.is_file() || m.nlink() != 1 || m.mode() & 0o077 != 0)
        {
            return Err(STORE);
        }
    }
    if path
        .symlink_metadata()
        .is_ok_and(|m| !m.is_file() || m.len() == 0)
    {
        return Err(STORE);
    }
    let lock = options.open(&path).map_err(|_| STORE)?;
    lock.try_lock()
        .map_err(|_| Diagnostic("service_database_busy"))?;
    let db = Connection::open_with_flags(
        &path,
        (if readonly {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
        }) | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(|_| STORE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let saved = lock.metadata().map_err(|_| STORE)?;
        let current = path.symlink_metadata().map_err(|_| STORE)?;
        if (saved.dev(), saved.ino()) != (current.dev(), current.ino())
            || current.nlink() != 1
            || current.mode() & 0o077 != 0
        {
            return Err(STORE);
        }
    }
    Ok((db, lock))
}

impl Store {
    // This sidecar does not belong to a dataset. Restoring a project snapshot
    // must never erase an external delivery intent or re-enable a grant.
    pub(in crate::server::custom::services) fn action_journal(
        &self,
    ) -> Result<(Connection, Option<File>)> {
        if self.readonly {
            return Err(DENIED);
        }
        if let Some(id) = &self.location {
            let (db, lock) = private_file(&format!("actions-{id}"), false)?;
            Ok((db, Some(lock)))
        } else {
            Ok((Connection::open_in_memory().map_err(|_| STORE)?, None))
        }
    }
    pub fn configure(&mut self, root: Option<&Path>, slot: Option<&str>, mode: &str) -> Result<()> {
        self.seeded = mode == "seeded";
        self.readonly = mode == "readonly";
        if mode == "persistent" || self.readonly {
            let root = root
                .unwrap_or(Path::new("."))
                .canonicalize()
                .map_err(|_| STORE)?;
            self.location = Some(hash(
                json!([root.to_str().ok_or(STORE)?, slot])
                    .to_string()
                    .as_bytes(),
            ));
            self.epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| STORE)?
                .as_millis() as u64;
        }
        Ok(())
    }
    pub fn mode(&self) -> &'static str {
        if self.readonly {
            "readonly"
        } else if self.location.is_some() {
            "persistent"
        } else if self.seeded {
            "seeded"
        } else {
            "memory"
        }
    }
    pub fn bind(&mut self, plan: &Plan) -> Result<()> {
        if plan.models.is_empty() {
            return Ok(());
        }
        let project = &plan.source.id;
        if self.db.as_ref().is_none_or(|db| db.project != *project) || self.seeded {
            let (sql, lock) = if let Some(ref location) = self.location {
                let id = hash(json!([location, project]).to_string().as_bytes());
                let (conn, lock) = private_file(&id, self.readonly)?;
                (conn, Some(lock))
            } else {
                (Connection::open_in_memory().map_err(|_| STORE)?, None)
            };
            if self.readonly {
                sql.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
                    .map_err(|_| STORE)?;
            } else {
                sql.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA max_page_count=16384;").map_err(|_|STORE)?;
            }
            let version: i64 = sql
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .map_err(|_| STORE)?;
            let app: i64 = sql
                .query_row("PRAGMA application_id", [], |r| r.get(0))
                .map_err(|_| STORE)?;
            if !self.readonly && version == 0 && app == 0 {
                let tables: i64 = sql
                    .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
                    .map_err(|_| STORE)?;
                if tables != 0 {
                    return Err(STORE);
                }
                sql.execute_batch(&format!("BEGIN IMMEDIATE;
                    CREATE TABLE datasets(service TEXT, tenant TEXT, run TEXT, snapshot TEXT,
                    model TEXT NOT NULL, payload BLOB NOT NULL, PRIMARY KEY(service,tenant,run,snapshot)) WITHOUT ROWID;
                    PRAGMA application_id={APP}; PRAGMA user_version=1; COMMIT;")).map_err(|_|STORE)?;
            } else if !matches!(version, 1 | 2) || app != APP {
                return Err(Diagnostic("service_database_version"));
            }
            let integrity: String = sql
                .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
                .map_err(|_| STORE)?;
            if integrity != "ok" {
                return Err(STORE);
            }
            self.db = Some(Db {
                sql,
                project: project.clone(),
                _lock: lock,
            });
        }
        let db = self.db.as_ref().ok_or(STORE)?;
        let latest: i64 = db
            .sql
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|_| STORE)?;
        for (name, model) in &plan.models {
            if latest == 2
                && db
                    .sql
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM migrations WHERE service=? AND before_hash=?)",
                        params![name, model.digest],
                        |r| r.get::<_, bool>(0),
                    )
                    .map_err(|_| STORE)?
            {
                return Err(Diagnostic("service_migration_required"));
            }
            let changed: bool = db
                .sql
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM datasets WHERE service=? AND model<>?)",
                    params![name, model.digest],
                    |r| r.get(0),
                )
                .map_err(|_| STORE)?;
            if changed {
                return Err(Diagnostic("service_migration_required"));
            }
        }
        Ok(())
    }
    pub fn request(
        &mut self,
        model: &Model,
        actor: &Actor,
        path: &str,
        request: &Parts,
        data: &[u8],
        now: u64,
    ) -> Result<Answer> {
        if self.readonly && request.method != "GET" {
            return Err(DENIED);
        }
        let now = self.epoch.saturating_add(now);
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(if self.readonly {
                TransactionBehavior::Deferred
            } else {
                TransactionBehavior::Immediate
            })
            .map_err(|_| STORE)?;
        let key = Key {
            service: &actor.service,
            tenant: &actor.tenant,
            run: &actor.run,
            snapshot: "",
        };
        let existing = load(&tx, model, key)?;
        let new = existing.is_none();
        let mut state = match existing {
            Some(v) => v,
            None => model.seed(&actor.tenant, now)?,
        };
        let first = state.revision;
        let changed = state.expire(now)?;
        if changed {
            model.refresh(&mut state)?;
        }
        let result = model.dispatch(&mut state, actor, path, request, data)?;
        if !self.readonly && (changed || new || first != state.revision) {
            save(&tx, model, key, &state)?
        }
        if actor.preview {
            tx.rollback().map_err(|_| STORE)?;
        } else {
            tx.commit().map_err(|_| STORE)?;
        }
        Ok(result)
    }
    pub fn admin(
        &mut self,
        models: &BTreeMap<String, Model>,
        op: Manage,
        now: u64,
    ) -> Result<Value> {
        let Manage {
            service,
            tenant,
            run,
            command,
            expected,
            snapshot,
            target,
        } = op;
        if !safe(&service)
            || !safe(&tenant)
            || !safe(&run)
            || snapshot.as_deref().is_some_and(|v| !safe(v))
            || target.as_deref().is_some_and(|v| !safe(v))
        {
            return Err(INVALID_DATA);
        }
        let model = models.get(&service).ok_or(EMPTY)?;
        if self.readonly && command != "status" {
            return Err(DENIED);
        }
        let mode = self.mode();
        let now = self.epoch.saturating_add(now);
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(if self.readonly {
                TransactionBehavior::Deferred
            } else {
                TransactionBehavior::Immediate
            })
            .map_err(|_| STORE)?;
        let live = Key {
            service: &service,
            tenant: &tenant,
            run: &run,
            snapshot: "",
        };
        let mut state = load(&tx, model, live)?.unwrap_or(model.seed(&tenant, now)?);
        if state.expire(now)? {
            model.refresh(&mut state)?;
            if !self.readonly {
                save(&tx, model, live, &state)?
            }
        }
        if command != "status" && expected.as_deref() != Some(&state.version()) {
            return Err(CONFLICT);
        }
        let mut slot = live;
        match command.as_str() {
            "status" => (),
            "snapshot" => {
                slot.snapshot = snapshot.as_deref().ok_or(INVALID_DATA)?;
                if load(&tx, model, slot)?.is_some() {
                    return Err(CONFLICT);
                }
                save(&tx, model, slot, &state)?;
            }
            "fork" => {
                slot.run = target.as_deref().ok_or(INVALID_DATA)?;
                if slot.run == live.run || load(&tx, model, slot)?.is_some() {
                    return Err(CONFLICT);
                }
                if let Some(label) = snapshot.as_deref() {
                    state = load(
                        &tx,
                        model,
                        Key {
                            snapshot: label,
                            ..live
                        },
                    )?
                    .ok_or(EMPTY)?;
                }
                state.generation = state.generation.checked_add(1).ok_or(LIMIT)?;
                state.receipts.clear();
                state.events.clear();
                state.scheduler.recover(now, true);
                state.expire(now)?;
                model.refresh(&mut state)?;
                save(&tx, model, slot, &state)?;
            }
            "reset" => {
                let next = state.generation.checked_add(1).ok_or(LIMIT)?;
                state = model.seed(&tenant, now)?;
                state.generation = next;
                save(&tx, model, slot, &state)?;
            }
            "drop_snapshot" => {
                let label = snapshot.as_deref().ok_or(INVALID_DATA)?;
                if tx.execute("DELETE FROM datasets WHERE service=? AND tenant=? AND run=? AND snapshot=?",params![service,tenant,run,label]).map_err(|_|STORE)?!=1{return Err(EMPTY)}
            }
            _ => return Err(INVALID_DATA),
        }
        tx.commit().map_err(|_| STORE)?;
        let counts = model
            .collections
            .keys()
            .map(|name| (name, state.rows.get(name).map_or(0, BTreeMap::len)))
            .collect::<BTreeMap<_, _>>();
        Ok(
            json!({"mode":mode,"service":service,"tenant":tenant,"run":slot.run,"snapshot":slot.snapshot,
            "version":state.version(),"counts":counts,"schema_version":model.version,"jobs":state.jobs,"assets":state.assets.len(),"events":state.events.len(),"receipts":state.receipts.len(),"routes":model.routes()}),
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::server::custom::services) struct Manage {
    pub service: String,
    pub tenant: String,
    pub run: String,
    pub command: String,
    pub expected: Option<String>,
    pub snapshot: Option<String>,
    pub target: Option<String>,
}

#[derive(Clone, Copy)]
struct Key<'a> {
    service: &'a str,
    tenant: &'a str,
    run: &'a str,
    snapshot: &'a str,
}

fn load(sql: &Connection, model: &Model, key: Key<'_>) -> Result<Option<Records>> {
    let read=sql.query_row("SELECT model,payload FROM datasets WHERE service=? AND tenant=? AND run=? AND snapshot=? AND length(payload)<=?",
        params![key.service,key.tenant,key.run,key.snapshot,MAX_BYTES],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Vec<u8>>(1)?))).optional().map_err(|_|STORE)?;
    let Some((digest, bytes)) = read else {
        let exists:bool=sql.query_row("SELECT EXISTS(SELECT 1 FROM datasets WHERE service=? AND tenant=? AND run=? AND snapshot=?)",params![key.service,key.tenant,key.run,key.snapshot],|r|r.get(0)).map_err(|_|STORE)?;
        if exists {
            return Err(STORE);
        }
        return Ok(None);
    };
    if digest != model.digest {
        return Err(CONFLICT);
    }
    let state: Records = serde_json::from_slice(&bytes).map_err(|_| STORE)?;
    model.check(&state)?;
    Ok(Some(state))
}
fn save(sql: &Connection, model: &Model, key: Key<'_>, records: &Records) -> Result<()> {
    let mut linked;
    let records = if let Some(rules) = &model.scheduler
        && key.snapshot.is_empty()
        && key.tenant == rules.tenant
        && let Some(group) = records
            .events
            .back()
            .filter(|g| g["sequence"] == records.revision && g.get("messages").is_some())
    {
        linked = records.clone();
        let scope = scheduler::ScopeId {
            service: key.service.into(),
            tenant: key.tenant.into(),
            run: key.run.into(),
        };
        linked
            .scheduler
            .capture(rules, &scope, group, records.generation, records.clock)?;
        &linked
    } else {
        records
    };
    model.check(records)?;
    let bytes = serde_json::to_vec(records).map_err(|_| STORE)?;
    if bytes.len() > MAX_BYTES {
        return Err(QUOTA);
    }
    sql.execute("INSERT INTO datasets(service,tenant,run,snapshot,model,payload) VALUES (?,?,?,?,?,?)
       ON CONFLICT(service,tenant,run,snapshot) DO UPDATE SET model=excluded.model,payload=excluded.payload",
       params![key.service,key.tenant,key.run,key.snapshot,model.digest,bytes]).map_err(|_|STORE)?;
    let n: usize = sql
        .query_row("SELECT count(*) FROM datasets", [], |r| r.get(0))
        .map_err(|_| STORE)?;
    if n > MAX_RUNS {
        return Err(QUOTA);
    }
    Ok(())
}

impl Store {
    // Recovery is a lookup only. An absent or expired receipt never runs the operation.
    pub fn receipt(&self, model: &Model, actor: &Actor, key: &str, now: u64) -> Result<Value> {
        let db = &self.db.as_ref().ok_or(STORE)?.sql;
        let slot = Key {
            service: &actor.service,
            tenant: &actor.tenant,
            run: &actor.run,
            snapshot: "",
        };
        let state = load(db, model, slot)?.ok_or(EMPTY)?;
        let receipt = state
            .receipts
            .get(&actor.receipt_key(&state, key))
            .filter(|v| v.expires > self.epoch.saturating_add(now).max(state.clock))
            .ok_or(EMPTY)?;
        Ok(json!(receipt.result))
    }
    pub fn remove_case(&mut self, actor: &Actor) -> Result<()> {
        if self.readonly {
            return Ok(());
        }
        if !actor.run.starts_with("case-") {
            return Err(DENIED);
        }
        self.db
            .as_mut()
            .ok_or(STORE)?
            .sql
            .execute(
                "DELETE FROM datasets WHERE service=? AND tenant=? AND run=? AND snapshot=''",
                params![actor.service, actor.tenant, actor.run],
            )
            .map_err(|_| STORE)?;
        Ok(())
    }
}

impl Store {
    pub fn workflow(
        &mut self,
        model: &Model,
        job: &flow::Job,
        now: u64,
        finish: bool,
    ) -> Result<flow::Outcome> {
        if self.readonly && job.program.mutates(&job.request) {
            return Err(DENIED);
        }
        let actor = &job.actor;
        let now = self.epoch.saturating_add(now);
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(if self.readonly {
                TransactionBehavior::Deferred
            } else {
                TransactionBehavior::Immediate
            })
            .map_err(|_| STORE)?;
        let key = Key {
            service: &actor.service,
            tenant: &actor.tenant,
            run: &actor.run,
            snapshot: "",
        };
        let mut state = match load(&tx, model, key)? {
            Some(v) => v,
            None => model.seed(&actor.tenant, now)?,
        };
        if state.expire(now)? {
            model.refresh(&mut state)?
        }
        let version = state.revision;
        let outcome = job
            .program
            .execute(model, &mut state, actor, &job.request, None)?;
        if state.revision != version && self.readonly {
            return Err(DENIED);
        }
        if (finish || outcome.elapsed == 0)
            && outcome.state == "complete"
            && !self.readonly
            && state.revision != version
        {
            save(&tx, model, key, &state)?;
            tx.commit().map_err(|_| STORE)?;
        } else {
            tx.rollback().map_err(|_| STORE)?
        }
        Ok(outcome)
    }
}

#[cfg(feature = "realtime")]
impl Store {
    pub fn journey_receipt(
        &self,
        model: &Model,
        actor: &Actor,
        correlation: &str,
        now: u64,
    ) -> Result<Option<journey::Notice>> {
        let db = &self.db.as_ref().ok_or(STORE)?.sql;
        let slot = Key {
            service: &actor.service,
            tenant: &actor.tenant,
            run: &actor.run,
            snapshot: "",
        };
        let Some(state) = load(db, model, slot)? else {
            return Ok(None);
        };
        if state.revision == 0 {
            return Ok(None);
        }
        let id = actor.receipt_key(&state, correlation);
        let receipt = state
            .receipts
            .get(&id)
            .filter(|v| v.expires > state.clock.max(self.epoch.saturating_add(now)))
            .ok_or(CONFLICT)?;
        let group = state
            .events
            .iter()
            .find(|e| e["receipt"] == id)
            .ok_or(CONFLICT)?;
        Ok(Some(journey::Notice {
            correlation: correlation.into(),
            body: receipt.result.body.clone(),
            replay: false,
            changes: group["changes"].as_array().cloned().ok_or(STORE)?,
            events: group["messages"].as_array().cloned().ok_or(STORE)?,
        }))
    }
}

impl Store {
    pub(super) fn scheduled(
        &mut self,
        model: &Model,
        scope: &scheduler::ScopeId,
        action: scheduler::Action,
        now: u64,
    ) -> Result<Value> {
        let rules = model.scheduler.as_ref().ok_or(EMPTY)?;
        scope.check(rules)?;
        let read = matches!(
            action,
            scheduler::Action::Poll | scheduler::Action::Replay { .. }
        );
        if self.readonly && !read {
            return Err(DENIED);
        }
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db.transaction().map_err(|_| STORE)?;
        let key = Key {
            service: &scope.service,
            tenant: &scope.tenant,
            run: &scope.run,
            snapshot: "",
        };
        let now = self.epoch.saturating_add(now);
        let mut state = load(&tx, model, key)?.unwrap_or(model.seed(&scope.tenant, now)?);
        let now = now.max(state.clock);
        let old = state.scheduler.version();
        let result = if self.readonly && matches!(action, scheduler::Action::Poll) {
            state.scheduler.view(now)
        } else {
            state.scheduler.apply(action, rules, now)?
        };
        if !self.readonly && old != state.scheduler.version() {
            state.clock = now;
            state.revision = state.revision.checked_add(1).ok_or(QUOTA)?;
            save(&tx, model, key, &state)?;
            tx.commit().map_err(|_| STORE)?;
        } else {
            tx.rollback().map_err(|_| STORE)?
        }
        Ok(result)
    }
    pub fn tick_schedules(&mut self, plan: &Plan, now: u64) -> Result<()> {
        if self.readonly {
            return Ok(());
        }
        let mut selected = Vec::new();
        for (name, model) in &plan.models {
            let Some(rules) = &model.scheduler else {
                continue;
            };
            let db = &self.db.as_ref().ok_or(STORE)?.sql;
            let mut stmt=db.prepare("SELECT run FROM datasets WHERE service=? AND tenant=? AND snapshot='' ORDER BY run LIMIT 128").map_err(|_|STORE)?;
            for run in stmt
                .query_map(params![name, rules.tenant], |r| r.get::<_, String>(0))
                .map_err(|_| STORE)?
            {
                selected.push((
                    model,
                    scheduler::ScopeId {
                        service: name.clone(),
                        tenant: rules.tenant.clone(),
                        run: run.map_err(|_| STORE)?,
                    },
                ));
            }
        }
        // Bound automatic work on the request thread. Explicit reads and ticks
        // still advance the selected run immediately.
        for _ in 0..selected.len().min(8) {
            let (model, scope) = &selected[self.queue_cursor % selected.len()];
            self.queue_cursor = (self.queue_cursor + 1) % selected.len();
            self.scheduled(model, scope, scheduler::Action::Poll, now)?;
        }
        Ok(())
    }
}

impl Store {
    pub(super) fn upload_job(
        &mut self,
        model: &Model,
        scope: &scheduler::ScopeId,
        name: &str,
        asset: columns::Asset,
        now: u64,
    ) -> Result<Value> {
        let rules = model.scheduler.as_ref().ok_or(EMPTY)?;
        scope.check(rules)?;
        let table = model.collections.get(&asset.table).ok_or(EMPTY)?;
        if self.readonly
            || table.visibility != Visibility::Tenant
            || !table.write_scopes.is_empty()
            || table.conditional
            || table.disabled.contains("patch")
            || !rules.uploads()
        {
            return Err(DENIED);
        }
        let db = &mut self.db.as_mut().ok_or(STORE)?.sql;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| STORE)?;
        let key = Key {
            service: &scope.service,
            tenant: &scope.tenant,
            run: &scope.run,
            snapshot: "",
        };
        let now = self.epoch.saturating_add(now);
        let mut state = load(&tx, model, key)?.unwrap_or(model.seed(&scope.tenant, now)?);
        if state.expire(now)? {
            model.refresh(&mut state)?
        }
        if state.scheduler.drained() {
            return Err(CONFLICT);
        }
        if let Some(old) = state.assets.get(name) {
            if old.table != asset.table
                || old.row != asset.row
                || old.sha256 != asset.sha256
                || old.mime != asset.mime
            {
                return Err(CONFLICT);
            }
            let id = state.scheduler.upload_id(name)?;
            return Ok(json!({"id":id,"duplicate":true}));
        }
        let amount = asset.verify(&state, true).map_err(|_| CONSTRAINT)?;
        let data = json!({"asset":name,"table":asset.table,"row":asset.row,"bytes":amount});
        state.assets.insert(name.into(), asset);
        state.revision = state.revision.checked_add(1).ok_or(QUOTA)?;
        state.event("attach", &[]);
        let group = state.events.back_mut().ok_or(STORE)?;
        group["messages"] = json!([{"name":"upload_attached","data":data}]);
        state
            .scheduler
            .capture(rules, scope, group, state.generation, state.clock)?;
        let id = state.scheduler.upload_id(name)?.to_owned();
        save(&tx, model, key, &state)?;
        tx.commit().map_err(|_| STORE)?;
        Ok(json!({"id":id,"duplicate":false}))
    }
}
