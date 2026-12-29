//! Only synthetic data belongs in a run journal. Separate unconfirmed work
//! from the last atomic turn, and bound both diagnostic and checkpoint retention.
use super::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{fs::File, path::Path};

const DB: Diagnostic = Diagnostic("driver_storage");
const CORRUPT: Diagnostic = Diagnostic("checkpoint_integrity");
const MAX: usize = 2 * 1024 * 1024;
const VERSION: &str = "antigem.driver/v1";
const ROWS: u64 = 16384;
pub struct Journal {
    db: Connection,
    _lock: Option<File>,
}

#[cfg(unix)]
fn private(path: &Path, create: bool) -> Result<File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let parent = path
        .parent()
        .ok_or(DB)?
        .symlink_metadata()
        .map_err(|_| DB)?;
    if !parent.is_dir() || parent.mode() & 0o077 != 0 {
        return Err(Diagnostic("private_directory_required"));
    }
    if !create {
        let old = path
            .symlink_metadata()
            .map_err(|_| Diagnostic("missing_journal"))?;
        if !old.is_file() || old.nlink() != 1 || old.mode() & 0o077 != 0 {
            return Err(Diagnostic("private_file_required"));
        }
    }
    let lock = File::options()
        .read(true)
        .write(true)
        .create_new(create)
        .mode(0o600)
        .open(path)
        .map_err(|_| Diagnostic("journal_open"))?;
    lock.try_lock().map_err(|_| Diagnostic("journal_busy"))?;
    Ok(lock)
}
#[cfg(not(unix))]
fn private(_: &Path, _: bool) -> Result<File> {
    Err(Diagnostic("private_journal_unsupported"))
}

fn encode(v: &impl Serialize) -> Result<(Vec<u8>, String)> {
    let data = serde_json::to_vec(v).map_err(|_| DB)?;
    if data.len() > MAX {
        return Err(Diagnostic("checkpoint_limit"));
    }
    let hash = digest(&data);
    Ok((data, hash))
}
fn decode<T: serde::de::DeserializeOwned>(row: (Vec<u8>, String)) -> Result<T> {
    if digest(&row.0) != row.1 {
        return Err(CORRUPT);
    }
    serde_json::from_slice(&row.0).map_err(|_| CORRUPT)
}

impl Journal {
    pub fn open(path: Option<&str>, create: bool, budget: u64) -> Result<Self> {
        let lock = path.map(|p| private(Path::new(p), create)).transpose()?;
        let db = if let Some(p) = path {
            Connection::open_with_flags(
                p,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )
        } else {
            Connection::open_in_memory()
        }
        .map_err(|_| DB)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY;").map_err(|_|DB)?;
        let pages = budget.min(256 << 20) / 4096;
        let used: u64 = db
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .map_err(|_| DB)?;
        if pages < 8 || used > pages {
            return Err(Diagnostic("journal_quota"));
        }
        db.execute_batch(&format!("PRAGMA max_page_count={pages}"))
            .map_err(|_| DB)?;
        if create {
            db.execute_batch("BEGIN IMMEDIATE;
                CREATE TABLE anchor(id INTEGER PRIMARY KEY,version TEXT NOT NULL,recipe TEXT NOT NULL,tip INTEGER NOT NULL,base INTEGER NOT NULL);
                CREATE TABLE checkpoints(turn INTEGER PRIMARY KEY,permanent INTEGER NOT NULL,data BLOB NOT NULL,hash TEXT NOT NULL);
                CREATE TABLE pending(id INTEGER PRIMARY KEY,data BLOB NOT NULL,hash TEXT NOT NULL);
                CREATE TABLE receipts(turn INTEGER PRIMARY KEY,record BLOB NOT NULL,hash TEXT NOT NULL);
                COMMIT;").map_err(|_|DB)?;
        }
        Ok(Self { db, _lock: lock })
    }
    fn anchor(&self) -> Result<(String, u64)> {
        let (ver, recipe, turn): (String, String, u64) = self
            .db
            .query_row(
                "SELECT version,recipe,tip FROM anchor WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| CORRUPT)?;
        if ver != VERSION {
            return Err(Diagnostic("journal_version"));
        }
        let (base, rows, earliest, latest):(u64,u64,Option<u64>,Option<u64>)=self.db.query_row(
           "SELECT (SELECT base FROM anchor WHERE id=1), COUNT(*), MIN(turn), MAX(turn) FROM receipts",[],
           |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
        ).map_err(|_|CORRUPT)?;
        if base > turn
            || turn > 100000
            || rows != (turn - base).min(ROWS)
            || rows > 0 && (latest != Some(turn) || earliest != Some(turn - rows + 1))
        {
            return Err(CORRUPT);
        }
        Ok((recipe, turn))
    }
    pub fn start(&mut self, s: &Snapshot) -> Result<()> {
        let (data, hash) = encode(s)?;
        let tx = self.db.transaction().map_err(|_| DB)?;
        tx.execute(
            "INSERT INTO anchor VALUES(1,?1,?2,?3,?3)",
            params![VERSION, s.recipe, s.turn],
        )
        .map_err(|_| DB)?;
        tx.execute(
            "INSERT INTO checkpoints VALUES(?1,1,?2,?3)",
            params![s.turn, data, hash],
        )
        .map_err(|_| DB)?;
        tx.commit().map_err(|_| DB)
    }
    pub fn restore(&self, recipe: &str, turn: u64, branch: bool) -> Result<Snapshot> {
        let (expected, tip) = self.anchor()?;
        if recipe != expected {
            return Err(Diagnostic("recipe_changed"));
        }
        if turn > tip || !branch && turn != tip {
            return Err(Diagnostic("stale_checkpoint"));
        }
        let row = self
            .db
            .query_row(
                "SELECT data,hash FROM checkpoints WHERE turn=?1 AND length(data)<=?2",
                params![turn, MAX],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| Diagnostic("missing_checkpoint"))?;
        let state: Snapshot = decode(row)?;
        if state.turn != turn || state.recipe != recipe {
            return Err(CORRUPT);
        }
        if turn != 0 {
            let row = self
                .db
                .query_row(
                    "SELECT record,hash FROM receipts WHERE turn=?1 AND length(record)<=65536",
                    [turn],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|_| CORRUPT)?;
            if let Some(row) = row {
                let receipt: Value = decode(row)?;
                if receipt["digest"] != state.digest || receipt["turn"] != turn {
                    return Err(CORRUPT);
                }
            }
        }
        Ok(state)
    }
    pub fn unconfirmed(&self) -> Result<Option<Pending>> {
        let raw = self
            .db
            .query_row("SELECT length(data) FROM pending WHERE id=1", [], |r| {
                r.get::<_, usize>(0)
            })
            .optional()
            .map_err(|_| DB)?;
        let Some(n) = raw else { return Ok(None) };
        if n > MAX {
            return Err(CORRUPT);
        }
        let row = self
            .db
            .query_row("SELECT data,hash FROM pending WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(|_| DB)?;
        Ok(Some(decode(row)?))
    }
    pub fn mark(&self, p: &Pending) -> Result<()> {
        let (data, hash) = encode(p)?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO pending VALUES(1,?1,?2)",
                params![data, hash],
            )
            .map_err(|_| DB)?;
        Ok(())
    }
    pub fn complete(&mut self, s: &Snapshot, row: &Value, d: &Driver) -> Result<()> {
        let (data, hash) = encode(s)?;
        let (rec, check) = encode(row)?;
        if rec.len() > 65536 {
            return Err(Diagnostic("receipt_limit"));
        }
        let permanent = s.turn.is_multiple_of(d.checkpoint.every_turns);
        let tx = self.db.transaction().map_err(|_| DB)?;
        if tx
            .execute(
                "UPDATE anchor SET tip=?1 WHERE id=1 AND tip=?2",
                params![s.turn, s.turn - 1],
            )
            .map_err(|_| DB)?
            != 1
        {
            return Err(CORRUPT);
        }
        tx.execute(
            "INSERT INTO receipts VALUES(?1,?2,?3)",
            params![s.turn, rec, check],
        )
        .map_err(|_| DB)?;
        tx.execute(
            "DELETE FROM receipts WHERE turn<=?1",
            [s.turn.saturating_sub(ROWS)],
        )
        .map_err(|_| DB)?;
        tx.execute("DELETE FROM checkpoints WHERE permanent=0", [])
            .map_err(|_| DB)?;
        tx.execute(
            "INSERT INTO checkpoints VALUES(?1,?2,?3,?4)",
            params![s.turn, permanent, data, hash],
        )
        .map_err(|_| DB)?;
        if permanent {
            tx.execute("DELETE FROM checkpoints WHERE turn NOT IN (SELECT turn FROM checkpoints ORDER BY turn DESC LIMIT ?1)",[d.checkpoint.keep]).map_err(|_|DB)?;
        }
        tx.execute("DELETE FROM pending", []).map_err(|_| DB)?;
        tx.commit().map_err(|_| DB)
    }
    pub fn page(&self, from: u64, limit: usize) -> Result<Value> {
        if !(1..=200).contains(&limit) || from > 100001 {
            return Err(Diagnostic("invalid_page"));
        }
        let (_, tip) = self.anchor()?;
        let first = self
            .db
            .query_row("SELECT min(turn) FROM receipts", [], |r| {
                r.get::<_, Option<u64>>(0)
            })
            .map_err(|_| DB)?;
        let mut q=self.db.prepare("SELECT record,hash FROM receipts WHERE turn>=?1 AND length(record)<=65536 ORDER BY turn LIMIT ?2").map_err(|_|DB)?;
        let mut records = vec![];
        for row in q
            .query_map(params![from, limit], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| DB)?
        {
            let value: Value = decode(row.map_err(|_| DB)?)?;
            records.push(value)
        }
        if let Some(first) = first {
            let start = from.max(first);
            let count = (tip + 1).saturating_sub(start).min(limit as u64);
            if records.len() as u64 != count
                || records
                    .iter()
                    .enumerate()
                    .any(|(i, v)| v["turn"] != start + i as u64)
            {
                return Err(CORRUPT);
            }
        }
        let checkpoints = self
            .db
            .prepare("SELECT turn FROM checkpoints ORDER BY turn")
            .map_err(|_| DB)?
            .query_map([], |r| r.get::<_, u64>(0))
            .map_err(|_| DB)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB)?;
        let pending=self.unconfirmed()?.map(|p|json!({"turn":p.turn,"delivery":"unknown",
            "chunks":p.chunks,"bytes":p.bytes,"committed_tools":p.effects.len(),"reconciliation":p.token()}));
        let next = records
            .last()
            .and_then(|v| v["turn"].as_u64())
            .filter(|t| *t < tip)
            .map(|t| t + 1);
        Ok(
            json!({"schema":VERSION,"through":tip,"checkpoints":checkpoints,"first_available":first,
           "gap":first.is_some_and(|v|v>from.max(1)),"records":records,"next":next,"pending":pending}),
        )
    }
}
