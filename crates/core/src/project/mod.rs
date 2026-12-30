//! Virtual projects. All paths are keys in bounded, scoped maps. The engine
//! has no dependency on operating-system paths, filesystem or process APIs.
mod edit;
mod export;
mod query;
mod tree;
use crate::{Diagnostic, Result, session::name};
pub use edit::Change;
pub use export::Diff;
pub use query::Request;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
pub use tree::{Content, Entry, Mode, Policy};

const BAD: Diagnostic = Diagnostic("invalid_virtual_project");
const PATH: Diagnostic = Diagnostic("invalid_virtual_path");
const LIMIT: Diagnostic = Diagnostic("project_quota");
const CONFLICT: Diagnostic = Diagnostic("project_conflict");
const STALE: Diagnostic = Diagnostic("stale_preimage");
const DENIED: Diagnostic = Diagnostic("virtual_permission");
const MISSING: Diagnostic = Diagnostic("virtual_not_found");
const OFFLINE: Diagnostic = Diagnostic("virtual_unavailable");
const ABSENT: Diagnostic = Diagnostic("unknown_project");

fn hash(v: &impl Serialize) -> String {
    let bytes = serde_json::to_value(v)
        .expect("typed virtual value")
        .to_string();
    format!("{:x}", Sha256::digest(bytes))
}
fn ident(s: &str) -> bool {
    name(s) && !crate::pack::sensitive(s)
}
fn text_ok(s: &str) -> bool {
    s.len() <= 32768 && !crate::pack::sensitive(s)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub schema: String,
    pub id: String,
    pub policy: Policy,
    pub writers: Vec<String>,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub blobs: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    pub commands: Vec<query::Command>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub key_id: u64,
    pub run: String,
}
impl Key {
    fn valid(&self) -> bool {
        self.key_id > 0 && ident(&self.run)
    }
}

struct Node {
    entry: Entry,
    digest: String,
    revision: u64,
    created_ms: u64,
    modified_ms: u64,
}
type Tree = BTreeMap<String, Arc<Node>>;
#[derive(Clone, Default)]
struct Files {
    work: Tree,
    index: Tree,
}
struct Receipt {
    intent: String,
    value: Value,
}
pub struct Project {
    fixture: Fixture,
    source: String,
    base: Tree,
    files: Files,
    snapshots: BTreeMap<String, Files>,
    receipts: BTreeMap<(String, String), Receipt>,
    revision: u64,
}

impl Project {
    pub fn open(fixture: Fixture) -> Result<Self> {
        if fixture.schema != "antigem.project/v1"
            || !ident(&fixture.id)
            || fixture.writers.len() > 32
            || fixture.writers.iter().any(|s| !ident(s) || s == "owner")
            || fixture.entries.len() > 256
            || fixture.blobs.len() > 32
            || fixture.blobs.values().map(Vec::len).sum::<usize>() > 65536
            || fixture.blobs.iter().any(|(k, v)| {
                !ident(k)
                    || v.len() > 8192
                    || crate::pack::sensitive(&String::from_utf8_lossy(v).replace('\0', " "))
            })
        {
            return Err(BAD);
        }
        fixture.policy.check()?;
        fixture
            .commands
            .iter()
            .try_for_each(|c| c.validate(&fixture.policy))?;
        let names: BTreeSet<_> = fixture.commands.iter().map(|c| &c.name).collect();
        if names.len() != fixture.commands.len() || names.len() > 32 {
            return Err(BAD);
        }
        let source = hash(&fixture);
        let mut base = Tree::new();
        for entry in &fixture.entries {
            let node = fixture.node(entry.clone(), 1, None)?;
            if base.insert(node.entry.path.clone(), node).is_some() {
                return Err(CONFLICT);
            }
        }
        fixture.check_tree(&base)?;
        let files = Files {
            work: base.clone(),
            index: base.clone(),
        };
        Ok(Self {
            fixture,
            source,
            base,
            files,
            snapshots: BTreeMap::new(),
            receipts: BTreeMap::new(),
            revision: 1,
        })
    }
    pub fn request(&mut self, actor: Option<&str>, op: Request) -> Result<Value> {
        if actor.is_some_and(|a| !ident(a) || a == "owner") {
            return Err(DENIED);
        }
        let owner = actor.is_none();
        let actor = actor.unwrap_or("owner");
        match op {
            Request::Edit {
                id,
                expected,
                change,
                lose_reply,
            } => {
                if !owner && !self.fixture.writers.iter().any(|v| v == actor) {
                    return Err(DENIED);
                }
                self.edit(actor, id, expected, change, lose_reply)
            }
            Request::Receipt { id } => self
                .receipts
                .get(&(actor.into(), id))
                .map(|r| r.value.clone())
                .ok_or(MISSING),
            Request::Export if owner => Ok(json!(self.diff()?)),
            Request::Export => Err(DENIED),
            other => self.query(other, owner),
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn summary(&self) -> Value {
        json!({"id":self.fixture.id,"revision":self.revision,"entries":self.files.work.len(),
        "bytes":self.fixture.size(&self.files.work),"quota_bytes":self.fixture.policy.bytes,
        "synthetic":true,"receipts":self.receipts.len(),"snapshots":self.snapshots.keys().collect::<Vec<_>>()})
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub schema: String,
    pub steps: Vec<Request>,
}

#[derive(Default)]
pub struct Projects {
    active: BTreeMap<Key, Project>,
    retired: BTreeSet<Key>,
}
impl Projects {
    pub fn revision(&self, key: &Key) -> Option<u64> {
        self.active.get(key).map(Project::revision)
    }
    pub fn list(&self) -> Value {
        json!({"projects":self.active.iter().map(|(key,p)|json!({"key":key,"info":p.summary()})).collect::<Vec<_>>()})
    }
    pub fn open(&mut self, key: Key, fixture: Fixture) -> Result<Value> {
        if !key.valid() {
            return Err(BAD);
        }
        if let Some(existing) = self.active.get(&key) {
            if existing.source == hash(&fixture) {
                return Ok(existing.summary());
            }
            return Err(CONFLICT);
        }
        if self.retired.contains(&key) {
            return Err(Diagnostic("retired_project"));
        }
        if self.active.len() >= 16 || self.active.len() + self.retired.len() >= 512 {
            return Err(LIMIT);
        }
        let project = Project::open(fixture)?;
        let result = project.summary();
        self.active.insert(key, project);
        Ok(result)
    }
    pub fn discard(&mut self, key: &Key, expected: u64) -> Result<Value> {
        if self.active.get(key).ok_or(ABSENT)?.revision != expected {
            return Err(CONFLICT);
        }
        self.active.remove(key);
        self.retired.insert(key.clone());
        Ok(json!({"discarded":true}))
    }
    pub fn apply(&mut self, key: &Key, actor: Option<&str>, op: Request) -> Result<Value> {
        self.active.get_mut(key).ok_or(ABSENT)?.request(actor, op)
    }
}
