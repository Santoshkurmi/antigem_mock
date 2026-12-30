//! One bounded, versioned replay log. No bearer, prompt, actor-supplied
//! strings, model output or live key bindings are part of this format.
use mock_core::{
    Diagnostic, Result,
    team::{Event, Team},
};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs::File, path::Path};

const IO: Diagnostic = Diagnostic("team_storage");
const BAD: Diagnostic = Diagnostic("team_integrity");
const MAX: usize = 256;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Log {
    pub run: u64,
    pub version: u64,
    pub capacity: u16,
    pub reverse: bool,
    events: Vec<Event>,
}
impl Log {
    pub fn start(&self, capacity: u16, reverse: bool) -> Result<Self> {
        let version = self.version.checked_add(1).ok_or(BAD)?;
        Ok(Self {
            run: version,
            version,
            capacity,
            reverse,
            events: vec![],
        })
    }
    pub fn exhausted(&self) -> bool {
        self.events.len() >= MAX
    }
    pub fn append(&mut self, event: Event) -> Result<()> {
        // Leave headroom for detachment, cancellation and reconciliation.
        if self.events.len() >= MAX
            && !matches!(
                event,
                Event::Recover
                    | Event::Step {
                        step: mock_core::team::Step {
                            command: mock_core::team::Op::Cancel {} | mock_core::team::Op::Probe {},
                            ..
                        }
                    }
            )
        {
            return Err(Diagnostic("team_limit"));
        }
        if self.events.len() >= MAX + 16 {
            return Err(Diagnostic("team_limit"));
        }
        self.version = self.version.checked_add(1).ok_or(BAD)?;
        self.events.push(event);
        Ok(())
    }
    pub fn replay(&self) -> Result<Option<Team>> {
        if self.run.checked_add(self.events.len() as u64) != Some(self.version)
            || self.events.len() > MAX + 16
        {
            return Err(BAD);
        }
        if self.run == 0 {
            return if self.events.is_empty() && self.capacity == 0 {
                Ok(None)
            } else {
                Err(BAD)
            };
        }
        let mut team = Team::new(self.capacity).map_err(|_| BAD)?;
        for event in &self.events {
            team.apply(*event).map_err(|_| BAD)?
        }
        Ok(Some(team))
    }
}

pub(super) struct Store {
    db: Connection,
}

impl Store {
    #[cfg(not(unix))]
    pub fn open(_: &Path) -> Result<(Self, Log)> {
        Err(Diagnostic("team_storage_unsupported"))
    }
    #[cfg(unix)]
    pub fn open(path: &Path) -> Result<(Self, Log)> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let parent = path
            .parent()
            .ok_or(IO)?
            .symlink_metadata()
            .map_err(|_| IO)?;
        if !parent.is_dir() || parent.mode() & 0o077 != 0 {
            return Err(Diagnostic("private_directory_required"));
        }
        let fresh = !path.try_exists().map_err(|_| IO)?;
        if !fresh {
            let m = path.symlink_metadata().map_err(|_| IO)?;
            if !m.is_file() || m.mode() & 0o077 != 0 || m.nlink() != 1 {
                return Err(Diagnostic("private_file_required"));
            }
        }
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(fresh)
            .mode(0o600)
            .open(path)
            .map_err(|_| IO)?;
        drop(file);
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(|_| IO)?;
        // SQLite retains an exclusive lock until close. A second advisory
        // lock on the database itself can conflict with SQLite on Unix.
        db.busy_timeout(std::time::Duration::ZERO).map_err(|_| IO)?;
        db.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;")
            .map_err(|_| Diagnostic("team_busy"))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; PRAGMA max_page_count=1024;").map_err(|_|IO)?;
        let store = Self { db };
        if fresh {
            store.db.execute_batch("CREATE TABLE team(id INTEGER PRIMARY KEY,format INTEGER NOT NULL,data BLOB NOT NULL,digest BLOB NOT NULL)").map_err(|_|IO)?;
            let log = Log::default();
            store.save(&log)?;
            return Ok((store, log));
        }
        let (format,data,digest):(u32,Vec<u8>,Vec<u8>)=store.db.query_row("SELECT format,data,digest FROM team WHERE id=1 AND length(data)<=65536 AND length(digest)=32",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|_|BAD)?;
        if format != 1 {
            return Err(Diagnostic("team_version"));
        }
        if Sha256::digest(&data)[..] != digest {
            return Err(BAD);
        }
        Ok((store, serde_json::from_slice(&data).map_err(|_| BAD)?))
    }
    pub fn save(&self, log: &Log) -> Result<()> {
        let data = serde_json::to_vec(log).map_err(|_| IO)?;
        if data.len() > 65536 {
            return Err(Diagnostic("team_limit"));
        }
        let digest = Sha256::digest(&data).to_vec();
        self.db
            .execute(
                "INSERT OR REPLACE INTO team VALUES(1,1,?1,?2)",
                params![data, digest],
            )
            .map_err(|_| IO)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::team::Desk;
    use mock_core::team::{Op, Role, Step};

    #[test]
    fn failed_storage_preserves_the_last_receipt() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "PRAGMA page_size=512; PRAGMA max_page_count=2;
            CREATE TABLE team(id INTEGER PRIMARY KEY,format INTEGER,data BLOB,digest BLOB)",
        )
        .unwrap();
        let log = Log::default().start(100, false).unwrap();
        let team = Team::new(100).unwrap();
        let store = Store { db };
        store.save(&log).unwrap();
        let mut desk = Desk {
            log,
            team: Some(team),
            store: Some(store),
            bindings: Default::default(),
        };
        for _ in 0..40 {
            let before = desk.view(0);
            match desk.commit(Event::Advance { ms: 1 }) {
                Ok(()) => continue,
                Err(e) => {
                    assert_eq!(e, IO);
                    assert_eq!(desk.view(0), before);
                    let data: Vec<u8> = desk
                        .store
                        .as_ref()
                        .unwrap()
                        .db
                        .query_row("SELECT data FROM team WHERE id=1", [], |r| r.get(0))
                        .unwrap();
                    assert_eq!(data, serde_json::to_vec(&desk.log).unwrap());
                    return;
                }
            }
        }
        panic!("disk limit did not fire");
    }

    #[test]
    fn journal_reserves_recovery_space() {
        let mut log = Log::default().start(100, false).unwrap();
        for _ in 0..MAX {
            log.append(Event::Advance { ms: 1 }).unwrap()
        }
        assert_eq!(
            log.append(Event::Advance { ms: 1 }),
            Err(Diagnostic("team_limit"))
        );
        log.append(Event::Recover).unwrap();
        log.append(Event::Step {
            step: Step {
                actor: Role::Coordinator,
                generation: 2,
                command: Op::Cancel {},
            },
        })
        .unwrap();
        let team = log.replay().unwrap().unwrap();
        assert!(!team.running());
        assert_eq!(team.view()["reserved"], 0);
        log.version += 1;
        assert_eq!(log.replay().unwrap_err(), BAD);
    }
}
