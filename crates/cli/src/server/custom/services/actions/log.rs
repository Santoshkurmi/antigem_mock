//! Private idempotency ledger. Commit intent before invoking a host action.
//! The database never contains grants, code, arguments or arbitrary stdout.
use super::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::fs::File;
pub(super) struct Ledger {
    db: Connection,
    _lock: Option<File>,
}
const ID: i64 = 0x41475431;
impl Ledger {
    pub fn open(store: Option<&data::Store>) -> Result<Self> {
        let (db, lock) = if let Some(store) = store {
            store.action_journal()?
        } else {
            (Connection::open_in_memory().map_err(|_| IO)?, None)
        };
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA max_page_count=8192;").map_err(|_|IO)?;
        let app: i64 = db
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .map_err(|_| IO)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|_| IO)?;
        if app == 0 && version == 0 {
            let count: i64 = db
                .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
                .map_err(|_| IO)?;
            if count != 0 {
                return Err(IO);
            }
            db.execute_batch(&format!(
                "BEGIN IMMEDIATE;
                CREATE TABLE receipts(receipt TEXT PRIMARY KEY, project TEXT NOT NULL,
                  digest TEXT NOT NULL, payload BLOB NOT NULL);
                PRAGMA application_id={ID}; PRAGMA user_version=1; COMMIT;"
            ))
            .map_err(|_| IO)?;
        } else if app != ID || version != 1 {
            return Err(IO);
        }
        let journal = Self { db, _lock: lock };
        let open = journal
            .db
            .prepare("SELECT receipt FROM receipts LIMIT 2049")
            .map_err(|_| IO)?
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| IO)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| IO)?;
        if open.len() > 2048 {
            return Err(LIMIT);
        }
        for id in open {
            let mut entry = journal.get(&id)?.ok_or(IO)?;
            if entry["state"] == "pending" || entry["state"] == "waiting" {
                entry["state"] = json!("unknown");
                entry["error"] = json!("action_interrupted");
                entry["status"] = json!(409);
                journal.put(&entry, false)?;
            }
        }
        Ok(journal)
    }
    pub fn get(&self, id: &str) -> Result<Option<Value>> {
        let read = self
            .db
            .query_row(
                "SELECT digest,payload FROM receipts WHERE receipt=?",
                [id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
            .map_err(|_| IO)?;
        let Some((digest, raw)) = read else {
            return Ok(None);
        };
        if raw.len() > 16384 || hash(&raw) != digest {
            return Err(IO);
        }
        let value = decode(&raw, Format::Json).map_err(|_| IO)?;
        if value["receipt"] != id {
            return Err(IO);
        }
        if let Some(output) = value.get("result") {
            profile::screen(output)?;
        }
        Ok(Some(value))
    }
    pub fn put(&self, value: &Value, new: bool) -> Result<()> {
        let bytes = value.to_string().into_bytes();
        if bytes.len() > 16384 {
            return Err(LIMIT);
        }
        let id = value["receipt"].as_str().ok_or(IO)?;
        let project = value["project"].as_str().ok_or(IO)?;
        if new {
            let count: u64 = self
                .db
                .query_row("SELECT count(*) FROM receipts", [], |r| r.get(0))
                .map_err(|_| IO)?;
            if count >= 2048 {
                return Err(LIMIT);
            }
            self.db
                .execute(
                    "INSERT INTO receipts(receipt,project,digest,payload) VALUES(?,?,?,?)",
                    params![id, project, hash(&bytes), bytes],
                )
                .map_err(|_| IO)?;
        } else if self
            .db
            .execute(
                "UPDATE receipts SET digest=?,payload=? WHERE receipt=? AND project=?",
                params![hash(&bytes), bytes, id, project],
            )
            .map_err(|_| IO)?
            != 1
        {
            return Err(IO);
        }
        Ok(())
    }
    pub fn recent(&self, project: &str) -> Result<Vec<Value>> {
        let mut stmt = self
            .db
            .prepare("SELECT receipt FROM receipts WHERE project=? ORDER BY rowid DESC LIMIT 32")
            .map_err(|_| IO)?;
        let mut out = vec![];
        for row in stmt
            .query_map([project], |r| r.get::<_, String>(0))
            .map_err(|_| IO)?
        {
            let mut item = self.get(&row.map_err(|_| IO)?)?.ok_or(IO)?;
            item.as_object_mut().ok_or(IO)?.remove("result");
            out.push(item);
        }
        Ok(out)
    }
}
