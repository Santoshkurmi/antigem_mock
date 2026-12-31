//! Private, single-writer metadata storage. No credentials or raw bodies.
use super::Run;
use mock_core::{Diagnostic, Result};
use rusqlite::{Connection, params};
use std::{fs::File, path::Path};

const DB: Diagnostic = Diagnostic("session_storage");
pub struct Store {
    db: Connection,
    _lock: File,
}
impl Store {
    #[cfg(not(unix))]
    pub fn open(_: &Path) -> Result<Self> {
        Err(DB)
    }
    #[cfg(unix)]
    pub fn open(path: &Path) -> Result<Self> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let parent = path.parent().ok_or(DB)?.metadata().map_err(|_| DB)?;
        if parent.mode() & 0o077 != 0 || !parent.is_dir() {
            return Err(Diagnostic("private_directory_required"));
        }
        if path
            .symlink_metadata()
            .is_ok_and(|s| !s.is_file() || s.mode() & 0o077 != 0 || s.nlink() != 1)
        {
            return Err(Diagnostic("private_file_required"));
        }
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|_| DB)?;
        lock.try_lock()
            .map_err(|_| Diagnostic("session_store_in_use"))?;
        let mut db = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(|_| DB)?;
        let version = db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .map_err(|_| DB)?;
        if version > 2 {
            return Err(Diagnostic("newer_session_store"));
        }
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA max_page_count=8192;").map_err(|_|DB)?;
        if version == 1 {
            let backup = path.with_extension("v1-backup");
            // Reserve a private, empty destination atomically. VACUUM INTO accepts
            // an existing empty file. Even a dangling symlink must stop migration.
            let reserved = File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&backup)
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::AlreadyExists => Diagnostic("backup_exists"),
                    _ => DB,
                })?;
            db.execute("VACUUM INTO ?1", [backup.to_str().ok_or(DB)?])
                .map_err(|_| DB)?;
            let original = reserved.metadata().map_err(|_| DB)?;
            let current = backup.symlink_metadata().map_err(|_| DB)?;
            if !current.is_file()
                || current.len() == 0
                || current.nlink() != 1
                || current.mode() & 0o077 != 0
                || (current.dev(), current.ino()) != (original.dev(), original.ino())
            {
                return Err(DB);
            }
            reserved.sync_all().map_err(|_| DB)?;
            File::open(backup.parent().ok_or(DB)?)
                .and_then(|dir| dir.sync_all())
                .map_err(|_| DB)?;
        }
        if version < 2 {
            let tx = db.transaction().map_err(|_| DB)?;
            tx.execute_batch(if version == 0 {
                "CREATE TABLE runs(id TEXT PRIMARY KEY,data BLOB NOT NULL,expiry INTEGER NOT NULL);"
            } else {
                "ALTER TABLE runs ADD COLUMN expiry INTEGER NOT NULL DEFAULT 0;"
            })
            .map_err(|_| DB)?;
            tx.execute_batch("PRAGMA user_version=2").map_err(|_| DB)?;
            tx.commit().map_err(|_| DB)?;
        }
        Ok(Self { db, _lock: lock })
    }

    pub fn load(&self) -> Result<Vec<Run>> {
        let mut stmt = self
            .db
            .prepare("SELECT id,data FROM runs WHERE length(data)<=65536 LIMIT 129")
            .map_err(|_| DB)?;
        let total = self
            .db
            .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get::<_, usize>(0))
            .map_err(|_| DB)?;
        if total > 128 {
            return Err(DB);
        }
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })
            .map_err(|_| DB)?;
        let mut result = vec![];
        for row in rows {
            let (id, bytes) = row.map_err(|_| DB)?;
            let run: Run = serde_json::from_slice(&bytes).map_err(|_| DB)?;
            if run.id != id || run.version == u64::MAX {
                return Err(DB);
            }
            result.push(run);
        }
        if result.len() != total {
            return Err(DB);
        }
        Ok(result)
    }
    pub fn save(&self, run: &Run) -> Result<()> {
        let data = serde_json::to_vec(run).map_err(|_| DB)?;
        if data.len() > 65536 {
            return Err(Diagnostic("session_size_limit"));
        }
        self.db.execute("INSERT INTO runs VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data,expiry=excluded.expiry",params![run.id,data,run.expires]).map_err(|_|DB)?;
        Ok(())
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM runs WHERE id=?1", [id])
            .map_err(|_| DB)?;
        Ok(())
    }
}
