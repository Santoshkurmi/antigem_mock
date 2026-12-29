//! Portable synthetic observations. The archive is plain bounded JSON.
//! No path is ever extracted and playback has no external effect capability.
mod clean;
mod replay;
#[cfg(test)]
mod tests;
use crate::{Diagnostic, Result, rules::Scenario, session::name};
pub use clean::{prompt, review, sensitive, wire};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_recording");
const UNSAFE: Diagnostic = Diagnostic("unresolved_sensitive_data");
const BROKEN: Diagnostic = Diagnostic("pack_checksum");
const LIMIT: Diagnostic = Diagnostic("pack_limit");
const READ_ONLY: Diagnostic = Diagnostic("missing_dependency");
const FORMAT: &str = "antigem.pack/v1";
const RECORDING: &str = "antigem.recording/v1";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub status: u16,
    pub text: String,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub id: String,
    pub previous: Option<String>,
    pub provider: String,
    pub model: String,
    pub prompt: String,
    pub parts: Vec<String>,
    pub status: u16,
    pub elapsed_ms: u64,
    pub expected: Expect,
    #[serde(default)]
    pub files: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub name: String,
    pub kind: String,
    pub content: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Recording {
    pub schema: String,
    pub id: String,
    pub attribution: String,
    pub turns: Vec<Exchange>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub recording: Recording,
    pub removed: Vec<String>,
    pub unresolved: Vec<String>,
    pub exportable: bool,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    attribution: String,
    capabilities: Vec<String>,
    profile: String,
    dependencies: BTreeMap<String, String>,
    turns_sha256: String,
    rules_sha256: String,
    artifacts: BTreeMap<String, String>,
    expectations_sha256: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    schema: String,
    manifest: Manifest,
    turns: Vec<Exchange>,
    rules: Value,
    artifacts: Vec<Artifact>,
    checksum: String,
}

fn hash(v: &impl Serialize) -> String {
    let data = serde_json::to_value(v).expect("bounded serializable document");
    format!("{:x}", Sha256::digest(data.to_string()))
}
fn validate_file(f: &Artifact) -> Result<()> {
    let Some(stem) = f
        .name
        .strip_suffix(".txt")
        .or_else(|| f.name.strip_suffix(".md"))
    else {
        return Err(Diagnostic("unsafe_artifact"));
    };
    if !name(stem)
        || sensitive(stem)
        || f.kind != "text"
        || f.content.len() > 8192
        || f.content.contains('\0')
        || f.content.trim_start().starts_with("#!")
        || f.content.to_lowercase().contains("<script")
    {
        return Err(Diagnostic("unsafe_artifact"));
    }
    if sensitive(&f.content) {
        return Err(UNSAFE);
    }
    Ok(())
}
fn capabilities() -> Vec<String> {
    vec!["offline".into(), "synthetic_text".into(), "rules_v1".into()]
}
fn pins() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("adapter".into(), "text-v1".into()),
        ("rules".into(), "antigem.rules/v1".into()),
    ])
}
fn expectations(turns: &[Exchange]) -> String {
    hash(&turns.iter().map(|t| &t.expected).collect::<Vec<_>>())
}
fn files(list: &[Artifact]) -> Result<BTreeMap<String, String>> {
    if list.len() > 16 {
        return Err(LIMIT);
    }
    let mut names = BTreeSet::new();
    let mut map = BTreeMap::new();
    for value in list {
        validate_file(value)?;
        if !names.insert(value.name.to_lowercase()) {
            return Err(Diagnostic("duplicate_artifact"));
        }
        map.insert(value.name.clone(), hash(value));
    }
    Ok(map)
}
fn validate(turns: &[Exchange]) -> Result<()> {
    if !(1..=128).contains(&turns.len()) {
        return Err(LIMIT);
    }
    let mut ids = BTreeSet::new();
    let mut total = 0usize;
    for t in turns {
        if !name(&t.id)
            || t.id
                .strip_prefix("turn_")
                .is_none_or(|s| s.parse::<usize>().is_err())
            || t.previous.as_ref().is_some_and(|id| !ids.contains(id))
            || !ids.insert(t.id.clone())
        {
            return Err(Diagnostic("broken_id_link"));
        }
        if !matches!(t.provider.as_str(), "openai" | "anthropic" | "gemini")
            || !name(&t.model.replace('.', "x"))
            || t.model.starts_with('.')
            || !(t.status == 200 || (400..=599).contains(&t.status))
            || !(t.expected.status == 200 || (400..=599).contains(&t.expected.status))
            || t.parts.len() > 24
            || t.elapsed_ms > 60000
            || t.files.len() > 16
            || t.status != 200 && !t.parts.is_empty()
        {
            return Err(BAD);
        }
        for text in t
            .parts
            .iter()
            .chain([&t.prompt, &t.expected.text, &t.model])
        {
            total += text.len();
            if text.len() > 8192 || total > 196608 {
                return Err(LIMIT);
            }
            if sensitive(text) {
                return Err(UNSAFE);
            }
        }
        if sensitive(&t.parts.concat()) {
            return Err(UNSAFE);
        }
    }
    Ok(())
}
impl Recording {
    pub fn seal(self) -> Result<Pack> {
        if self.schema != RECORDING
            || !name(&self.id)
            || !name(&self.attribution)
            || sensitive(&self.id)
            || sensitive(&self.attribution)
        {
            return Err(BAD);
        }
        validate(&self.turns)?;
        let entries = files(&self.artifacts)?;
        if self
            .turns
            .iter()
            .flat_map(|t| &t.files)
            .any(|n| !entries.contains_key(n))
        {
            return Err(READ_ONLY);
        }
        let rules = replay::extract(&self.turns)?;
        let manifest = Manifest {
            id: self.id,
            attribution: self.attribution,
            capabilities: capabilities(),
            profile: "logical-text/v1".into(),
            dependencies: pins(),
            turns_sha256: hash(&self.turns),
            rules_sha256: hash(&rules),
            expectations_sha256: expectations(&self.turns),
            artifacts: entries,
        };
        let checksum = hash(&manifest);
        let sealed = Pack {
            schema: FORMAT.into(),
            manifest,
            checksum,
            rules,
            turns: self.turns,
            artifacts: self.artifacts,
        };
        let bytes = serde_json::to_vec(&sealed).map_err(|_| BAD)?;
        if bytes.len() > 750000 {
            return Err(LIMIT);
        }
        crate::decode(&bytes, crate::Format::Json)?;
        Ok(sealed)
    }
}
impl Pack {
    pub fn load(input: Value) -> Result<Self> {
        if input["schema"] != FORMAT {
            return Err(Diagnostic("pack_version"));
        }
        if input.to_string().len() > 750000 {
            return Err(LIMIT);
        }
        let pack: Self = serde_json::from_value(input).map_err(|_| Diagnostic("pack_format"))?;
        let _ = pack.inspect()?;
        Ok(pack)
    }
    fn missing(&self) -> Result<Vec<String>> {
        if self.schema != FORMAT || self.manifest.profile != "logical-text/v1" {
            return Err(Diagnostic("pack_version"));
        }
        let m = &self.manifest;
        if m.capabilities != capabilities() {
            return Err(Diagnostic("capability_denied"));
        }
        if !name(&m.id) || !name(&m.attribution) || sensitive(&m.id) || sensitive(&m.attribution) {
            return Err(BAD);
        }
        let actual = files(&self.artifacts)?;
        if m.dependencies.len() > 16
            || m.dependencies.iter().any(|(k, v)| {
                !name(k)
                    || sensitive(k)
                    || sensitive(v)
                    || v.len() > 64
                    || v.is_empty()
                    || !v
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
            })
            || m.artifacts
                .values()
                .any(|h| h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(BROKEN);
        }
        if m.artifacts.len() > 16
            || m.artifacts.keys().any(|k| {
                validate_file(&Artifact {
                    name: k.into(),
                    kind: "text".into(),
                    content: String::new(),
                })
                .is_err()
            })
        {
            return Err(Diagnostic("unsafe_artifact"));
        }
        validate(&self.turns)?;
        if hash(m) != self.checksum
            || hash(&self.turns) != m.turns_sha256
            || hash(&self.rules) != m.rules_sha256
            || expectations(&self.turns) != m.expectations_sha256
            || actual.iter().any(|(k, v)| m.artifacts.get(k) != Some(v))
        {
            return Err(BROKEN);
        }
        if replay::extract(&self.turns)? != self.rules {
            return Err(Diagnostic("nonportable_rules"));
        }
        let mut missing = vec![];
        if m.dependencies != pins() {
            missing.push("version_pins".into())
        }
        for name in m.artifacts.keys() {
            if !actual.contains_key(name) {
                missing.push(name.clone())
            }
        }
        if self
            .turns
            .iter()
            .flat_map(|t| &t.files)
            .any(|n| !m.artifacts.contains_key(n))
        {
            return Err(READ_ONLY);
        }
        Ok(missing)
    }
    pub fn inspect(&self) -> Result<Value> {
        let missing = self.missing()?;
        Ok(
            json!({"schema":FORMAT,"id":self.manifest.id,"attribution":self.manifest.attribution,
            "turns":self.turns.len(),"artifacts":self.manifest.artifacts.len(),"capabilities":self.manifest.capabilities,
            "profile":self.manifest.profile,"checksum":self.checksum,"read_only":!missing.is_empty(),"missing":missing}),
        )
    }
    pub fn rules(&self) -> Result<&Value> {
        if !self.missing()?.is_empty() {
            return Err(READ_ONLY);
        }
        Ok(&self.rules)
    }
    pub fn recording(&self) -> Result<Recording> {
        self.rules()?;
        Ok(Recording {
            schema: RECORDING.into(),
            id: self.manifest.id.clone(),
            attribution: self.manifest.attribution.clone(),
            turns: self.turns.clone(),
            artifacts: self.artifacts.clone(),
        })
    }
}
