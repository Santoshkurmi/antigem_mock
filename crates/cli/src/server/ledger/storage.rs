use super::{Book, Diagnostic, Result};
use rusqlite::{Connection, OpenFlags, params};
use sha2::{Digest, Sha256};
use std::{fs::File, path::Path};

const BAD: Diagnostic = Diagnostic("ledger_storage");
const CORRUPT: Diagnostic = Diagnostic("ledger_integrity");
const MAX: usize = 4 << 20;
pub(super) struct Store {
    db: Connection,
    _lock: File,
}
impl Store {
    #[cfg(not(unix))]
    pub fn open(_: &Path) -> Result<(Self, Book)> {
        Err(Diagnostic("private_ledger_unsupported"))
    }
    #[cfg(unix)]
    pub fn open(path: &Path) -> Result<(Self, Book)> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let parent = path
            .parent()
            .ok_or(BAD)?
            .symlink_metadata()
            .map_err(|_| BAD)?;
        if !parent.is_dir() || parent.mode() & 0o077 != 0 {
            return Err(Diagnostic("private_directory_required"));
        }
        let fresh = !path.try_exists().map_err(|_| BAD)?;
        if !fresh {
            let meta = path.symlink_metadata().map_err(|_| BAD)?;
            if !meta.is_file() || meta.mode() & 0o077 != 0 || meta.nlink() != 1 {
                return Err(Diagnostic("private_file_required"));
            }
        }
        let lock = File::options()
            .read(true)
            .write(true)
            .create_new(fresh)
            .mode(0o600)
            .open(path)
            .map_err(|_| BAD)?;
        lock.try_lock().map_err(|_| Diagnostic("ledger_busy"))?;
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(|_| BAD)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA max_page_count=4096;").map_err(|_|BAD)?;
        let store = Self { db, _lock: lock };
        if fresh {
            store.db.execute_batch("CREATE TABLE journal (id INTEGER PRIMARY KEY,version INTEGER NOT NULL,data BLOB NOT NULL,checksum TEXT NOT NULL);").map_err(|_|BAD)?;
            let book = Book::default();
            store.save(&book)?;
            return Ok((store, book));
        }
        let (version, data, hash): (u64, Vec<u8>, String) = store
            .db
            .query_row(
                "SELECT version,data,checksum FROM journal WHERE id=1 AND length(data)<=?1",
                [MAX],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| CORRUPT)?;
        if version != 1 {
            return Err(Diagnostic("ledger_version"));
        }
        if format!("{:x}", Sha256::digest(&data)) != hash {
            return Err(CORRUPT);
        }
        let mut book: Book = serde_json::from_slice(&data).map_err(|_| CORRUPT)?;
        if book.accounts.len() > 128 || book.pending.len() > 256 || book.transactions.len() > 256 {
            return Err(CORRUPT);
        }
        for p in book.policies.values() {
            p.validate()?;
        }
        for w in book.accounts.values().chain(book.groups.values()) {
            if w.limits.window_ms == 0 || w.limits.refill.as_ref().is_some_and(|r| r.every_ms == 0)
            {
                return Err(CORRUPT);
            }
        }
        // There is no proof that a delivery was completed before the process died.
        for ticket in book.pending.values_mut() {
            ticket.unknown = true;
        }
        store.save(&book)?;
        Ok((store, book))
    }
    pub fn save(&self, book: &Book) -> Result<()> {
        let bytes = serde_json::to_vec(book).map_err(|_| BAD)?;
        if bytes.len() > MAX {
            return Err(Diagnostic("ledger_limit"));
        }
        let hash = format!("{:x}", Sha256::digest(&bytes));
        self.db
            .execute(
                "INSERT OR REPLACE INTO journal VALUES(1,1,?1,?2)",
                params![bytes, hash],
            )
            .map_err(|_| BAD)?;
        Ok(())
    }
}
