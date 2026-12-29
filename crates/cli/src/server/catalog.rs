use super::auth::Provider;
use mock_core::{Diagnostic, Format, MAX_INPUT, Result, parse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    sync::{Arc, Weak},
};

type ModelKey = (Provider, String);

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub enum Version {
    #[serde(rename = "antigem.catalog/v1")]
    V1,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub schema: Version,
    pub models: Vec<Model>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Modality {
    Text,
    Image,
    Audio,
    Video,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    Active,
    Deprecated,
    Retired,
}

fn default_max() -> u32 {
    1024
}
fn text() -> Vec<Modality> {
    vec![Modality::Text]
}
fn active() -> Lifecycle {
    Lifecycle::Active
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub id: String,
    pub provider: Provider,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub context: u32,
    #[serde(default = "default_max")]
    pub output: u32,
    #[serde(default = "text")]
    pub modalities: Vec<Modality>,
    #[serde(default = "active")]
    pub lifecycle: Lifecycle,
    #[serde(default)]
    pub tools: bool,
    #[serde(default)]
    pub thinking: bool,
    #[serde(default)]
    pub stream: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_milli: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_micros_per_million: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_micros_per_million: Option<u64>,
}

pub fn valid_name(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && !s.starts_with('.')
        && !s.starts_with("mock-test-")
        && !s.starts_with("mock-owner-")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}

pub struct Catalog {
    pub revision: u64,
    pub snapshot: Arc<Snapshot>,
    by_name: BTreeMap<ModelKey, usize>,
}

impl Catalog {
    pub(super) fn build(snapshot: Arc<Snapshot>, revision: u64) -> Result<Self> {
        if snapshot.models.len() > 2048 {
            return Err(Diagnostic("catalog_limit"));
        }
        let mut by_name = BTreeMap::new();
        for (i, m) in snapshot.models.iter().enumerate() {
            if m.context == 0
                || m.output == 0
                || m.output > m.context
                || m.aliases.len() > 16
                || m.modalities.is_empty()
                || m.modalities.len() > 4
                || m.modalities
                    .iter()
                    .enumerate()
                    .any(|(i, v)| m.modalities[..i].contains(v))
                || m.temperature_milli.is_some_and(|v| v > 2000)
            {
                return Err(Diagnostic("invalid_model"));
            }
            for name in std::iter::once(&m.id).chain(&m.aliases) {
                if !valid_name(name) {
                    return Err(Diagnostic("invalid_name"));
                }
                if by_name.insert((m.provider, name.clone()), i).is_some() {
                    return Err(Diagnostic("duplicate_model"));
                }
            }
        }
        // Exports must be admissible, even with defaults materialized.
        let bytes = serde_json::to_vec(&json!({"catalog":*snapshot,"expected":u64::MAX}))
            .map_err(|_| Diagnostic("catalog_encoding"))?;
        mock_core::decode(&bytes, Format::Json)?;
        Ok(Self {
            revision,
            snapshot,
            by_name,
        })
    }

    pub fn resolve(&self, provider: Provider, name: &str) -> Option<&Model> {
        self.by_name
            .get(&(provider, name.to_owned()))
            .map(|i| &self.snapshot.models[*i])
    }

    pub fn export(&self) -> Value {
        json!({"revision":self.revision,"catalog":*self.snapshot})
    }

    fn diff(&self, next: &Self) -> Value {
        let mut added = vec![];
        let mut changed = vec![];
        let mut removed = vec![];
        let entry = |m: &Model| json!({"provider":m.provider,"id":m.id});
        for m in &next.snapshot.models {
            match self.resolve(m.provider, &m.id) {
                Some(old) if old.id == m.id => {
                    if old != m {
                        changed.push(entry(m))
                    }
                }
                _ => added.push(entry(m)),
            }
        }
        for m in &self.snapshot.models {
            if next
                .resolve(m.provider, &m.id)
                .is_none_or(|new| new.id != m.id)
            {
                removed.push(entry(m))
            }
        }
        json!({"from":self.revision,"to":next.revision,"added":added,"changed":changed,"removed":removed})
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub expected: u64,
    pub catalog: Snapshot,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rollback {
    pub expected: u64,
}

pub struct Registry {
    pub current: Arc<Catalog>,
    previous: Option<Arc<Snapshot>>,
    pinned: Vec<Weak<Catalog>>,
}

impl Registry {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let mut bytes = vec![];
        if let Some(path) = path {
            std::fs::File::open(path)
                .map_err(|_| Diagnostic("catalog_io"))?
                .take(MAX_INPUT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| Diagnostic("catalog_io"))?;
        } else {
            bytes.extend_from_slice(include_bytes!("../../../../fixtures/catalog.json"))
        }
        Self::from_bytes(&bytes)
    }
    pub(super) fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let snapshot = parse(bytes, Format::Json)?;
        let current = Arc::new(Catalog::build(Arc::new(snapshot), 1)?);
        Ok(Self {
            current,
            previous: None,
            pinned: vec![],
        })
    }

    pub fn pin(&mut self) -> Result<Arc<Catalog>> {
        self.pinned.retain(|p| p.strong_count() > 0);
        if !self
            .pinned
            .iter()
            .any(|p| p.ptr_eq(&Arc::downgrade(&self.current)))
        {
            if self.pinned.len() >= 8 {
                return Err(Diagnostic("pinned_revision_limit"));
            }
            self.pinned.push(Arc::downgrade(&self.current))
        }
        Ok(self.current.clone())
    }

    pub fn update(
        &mut self,
        expected: u64,
        replacement: Option<Snapshot>,
        preview: bool,
    ) -> Result<Value> {
        if self.current.revision != expected {
            return Err(Diagnostic("stale_revision"));
        }
        let snapshot = replacement
            .map(Arc::new)
            .or_else(|| self.previous.clone())
            .ok_or(Diagnostic("nothing_to_restore"))?;
        let revision = expected
            .checked_add(1)
            .ok_or(Diagnostic("revision_limit"))?;
        let candidate = Catalog::build(snapshot, revision)?;
        let diff = self.current.diff(&candidate);
        if !preview {
            self.previous = Some(self.current.snapshot.clone());
            self.current = Arc::new(candidate);
        }
        Ok(diff)
    }
}
