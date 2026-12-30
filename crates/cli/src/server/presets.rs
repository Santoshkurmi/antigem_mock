//! Versioned, opt-in local Chat paths. The imported names are an overlay;
//! activation cannot replace the operator's underlying model catalog.
use super::{
    State,
    auth::{Grant, Provider, Scope},
    catalog::{Lifecycle, valid_name},
    routes::{Reply, error, json_reply},
};
use hyper::{body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, parse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const SEED: &[u8] = include_bytes!("../../../../examples/presets.json");
const BASE: [&str; 3] = ["model", "messages", "stream"];
const BAD: Diagnostic = Diagnostic("invalid_preset");
const AMBIGUOUS: Diagnostic = Diagnostic("ambiguous_preset");
const REVIEW: Diagnostic = Diagnostic("preset_review_required");
const STALE: Diagnostic = Diagnostic("preset_revision");
const HIDDEN: Diagnostic = Diagnostic("model_not_found");
const BLOCKED: Diagnostic = Diagnostic("preset_quarantined");
const UNKNOWN: Diagnostic = Diagnostic("unknown_preset");
const DENIED: Diagnostic = Diagnostic("preset_scope");
const DAY: &str = "2026-12-30";

#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(deny_unknown_fields)]
struct Profile {
    id: String,
    extends: String,
    version: u32,
    prefix: String,
    parameters: Vec<String>,
    extra: String,
    models: BTreeMap<String, String>,
    reviewed_on: String,
}
#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    source_sha256: String,
    attribution: String,
    profiles: Vec<Profile>,
}
fn clean(v: &str) -> bool {
    valid_name(v) && !mock_core::pack::sensitive(v)
}
fn digest(v: Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}

impl Manifest {
    fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
    fn validate(&self, state: &State) -> Result<()> {
        let seed: Self = parse(SEED, Format::Json)?;
        if self.schema != seed.schema
            || self.attribution != seed.attribution
            || self.source_sha256.len() != 64
            || !self.source_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.profiles.len() > seed.profiles.len()
        {
            return Err(BAD);
        }
        let catalog = state.registry.lock().unwrap().current.clone();
        let mut ids = BTreeSet::new();
        for p in &self.profiles {
            if !ids.insert(&p.id) {
                return Err(AMBIGUOUS);
            }
            let canonical = seed.profile(&p.id).ok_or(UNKNOWN)?;
            if p.extends != "chat-v1"
                || p.version != 1
                || p.prefix != canonical.prefix
                || p.extra != canonical.extra
                || p.models.len() > 64
                || p.models.is_empty()
                || p.reviewed_on.len() != 10
                || !p.reviewed_on.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
                || p.reviewed_on.as_str() > DAY
            {
                return Err(BAD);
            }
            let mut seen = BTreeSet::from(BASE);
            for field in &p.parameters {
                if !seen.insert(field.as_str()) {
                    return Err(AMBIGUOUS);
                }
                if !canonical.parameters.contains(field) {
                    return Err(BAD);
                }
            }
            if seen.contains("tool_choice") && !seen.contains("tools") {
                return Err(BAD);
            }
            for (alias, target) in &p.models {
                if !clean(alias) || !clean(target) {
                    return Err(BAD);
                }
                if catalog
                    .resolve(Provider::Openai, target)
                    .is_none_or(|m| m.id != *target || m.lifecycle == Lifecycle::Retired)
                {
                    return Err(HIDDEN);
                }
                if catalog
                    .resolve(Provider::Openai, alias)
                    .is_some_and(|m| m.id != *target)
                {
                    return Err(AMBIGUOUS);
                }
            }
        }
        Ok(())
    }
    fn entries(&self) -> BTreeMap<String, String> {
        self.profiles
            .iter()
            .flat_map(|p| {
                p.models
                    .iter()
                    .map(|(id, target)| (format!("{}/{id}", p.id), target.clone()))
            })
            .collect()
    }
}
#[derive(Default)]
pub(super) struct Registry {
    revision: u64,
    current: Option<Manifest>,
    previous: Option<Option<Manifest>>,
    blocked: BTreeSet<String>,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Example {},
    Preview {
        expected: u64,
        manifest: Manifest,
    },
    Activate {
        expected: u64,
        manifest: Manifest,
        reviewed: String,
    },
    Rollback {
        expected: u64,
    },
    Quarantine {
        expected: u64,
        id: String,
        blocked: bool,
    },
}
impl Registry {
    fn view(&self) -> Value {
        json!({"revision":self.revision,"manifest":self.current,"quarantined":self.blocked,"can_rollback":self.previous.is_some(),
            "contract":{"version":1,"inherits":"chat-v1","fields":BASE,"key":"bearer","id":"chatcmpl-mock","usage":"scenario","stream":"chat-sse"}})
    }
    fn change(&mut self, s: &State, a: Action) -> Result<Value> {
        match a {
            Action::Example {} => return decode(SEED, Format::Json),
            Action::Preview { expected, manifest } if expected == self.revision => {
                manifest.validate(s)?;
                let old = self
                    .current
                    .as_ref()
                    .map(Manifest::entries)
                    .unwrap_or_default();
                let new = manifest.entries();
                let added: Vec<_> = new.keys().filter(|k| !old.contains_key(*k)).collect();
                let withdrawn: Vec<_> = old.keys().filter(|k| !new.contains_key(*k)).collect();
                let remapped: Vec<_> = new
                    .iter()
                    .filter(|(k, v)| old.get(*k).is_some_and(|prior| prior != *v))
                    .map(|(k, _)| k)
                    .collect();
                let changed: Vec<_> = manifest
                    .profiles
                    .iter()
                    .filter(|p| self.current.as_ref().and_then(|m| m.profile(&p.id)) != Some(*p))
                    .map(|p| &p.id)
                    .collect();
                let stale: Vec<_> = manifest
                    .profiles
                    .iter()
                    .filter(|p| p.reviewed_on != DAY)
                    .map(|p| &p.id)
                    .collect();
                return Ok(
                    json!({"expected":expected,"review":digest(json!([expected,manifest])),
                    "source_changed":self.current.as_ref().is_none_or(|m|m.source_sha256!=manifest.source_sha256),
                    "added":added,"withdrawn":withdrawn,"remapped":remapped,"changed":changed,"stale":stale}),
                );
            }
            Action::Activate {
                expected,
                manifest,
                reviewed,
            } if expected == self.revision => {
                manifest.validate(s)?;
                if digest(json!([expected, manifest])) != reviewed {
                    return Err(REVIEW);
                }
                self.previous = Some(self.current.replace(manifest));
            }
            Action::Rollback { expected } if expected == self.revision => {
                if let Some(Some(prior)) = &self.previous {
                    prior.validate(s)?
                }
                self.current = self.previous.take().ok_or(STALE)?;
            }
            Action::Quarantine {
                expected,
                id,
                blocked,
            } if expected == self.revision => {
                if self.current.as_ref().and_then(|m| m.profile(&id)).is_none() {
                    return Err(UNKNOWN);
                }
                if blocked {
                    self.blocked.insert(id);
                } else {
                    self.blocked.remove(&id);
                }
            }
            _ => return Err(STALE),
        }
        self.revision += 1;
        Ok(self.view())
    }
}
fn problem(e: Diagnostic) -> Reply {
    error(
        match e {
            STALE | REVIEW | BLOCKED => 409,
            DENIED => 403,
            HIDDEN | UNKNOWN => 404,
            _ => 400,
        },
        e.0,
    )
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    let mut registry = s.presets.lock().unwrap();
    if method == "GET" {
        return json_reply(200, registry.view());
    }
    parse(body, Format::Json)
        .and_then(|a| registry.change(s, a))
        .map_or_else(problem, |v| json_reply(200, v))
}

#[derive(Clone)]
pub(super) struct Extension(String);
pub(super) fn decorate(parts: &Parts, v: &mut Value) {
    if let Some(extra) = parts.extensions.get::<Extension>() {
        match extra.0.as_str() {
            "reasoning-cache" => {
                v["choices"][0]["message"]["reasoning_content"] = "Synthetic summary".into();
                if let Some(usage) = v.get_mut("usage").and_then(Value::as_object_mut) {
                    usage.insert("prompt_cache_hit_tokens".into(), json!(0));
                    usage.insert(
                        "prompt_cache_miss_tokens".into(),
                        usage["prompt_tokens"].clone(),
                    );
                }
            }
            "citations" => v["citations"] = json!(["mock://sources/fixture"]),
            _ => {}
        }
    }
}
pub(super) enum Route {
    Discovery(Reply),
    Chat(Box<Parts>, Bytes),
}
pub(super) fn route(s: &State, g: &Grant, parts: &Parts, bytes: &[u8]) -> Route {
    resolve(s, g, parts, bytes).unwrap_or_else(|e| Route::Discovery(problem(e)))
}
fn resolve(s: &State, g: &Grant, parts: &Parts, bytes: &[u8]) -> Result<Route> {
    let (id, rest) = parts
        .uri
        .path()
        .strip_prefix("/compatible/")
        .and_then(|p| p.split_once('/'))
        .ok_or(UNKNOWN)?;
    if g.provider != Some(Provider::Openai)
        || g.hints.account.as_deref() != Some(id)
        || !g
            .scopes
            .as_ref()
            .is_some_and(|v| v.contains(&Scope::Presets))
    {
        return Err(DENIED);
    }
    let profile = {
        let registry = s.presets.lock().unwrap();
        let p = registry
            .current
            .as_ref()
            .and_then(|m| m.profile(id))
            .ok_or(UNKNOWN)?;
        if p.reviewed_on != DAY || registry.blocked.contains(id) {
            return Err(BLOCKED);
        }
        p.clone()
    };
    if parts.uri.query().is_some() {
        return Err(BAD);
    }
    let suffix = rest.strip_prefix(&profile.prefix).ok_or(UNKNOWN)?;
    let catalog = g
        .pinned
        .clone()
        .unwrap_or_else(|| s.registry.lock().unwrap().current.clone());
    let visible = |alias: &str| {
        let target = profile.models.get(alias)?;
        catalog
            .resolve(Provider::Openai, target)
            .filter(|m| m.id == *target && m.lifecycle != Lifecycle::Retired && g.allows(&m.id))
            .filter(|_| {
                catalog
                    .resolve(Provider::Openai, alias)
                    .is_none_or(|m| m.id == *target)
            })
    };
    if parts.method == "GET" {
        let entry = |alias: &str| json!({"id":alias,"object":"model","created":0,"owned_by":id});
        let data = if suffix == "models" {
            json!({"object":"list","data":profile.models.keys().filter(|k|visible(k).is_some()).map(|k|entry(k)).collect::<Vec<_>>()})
        } else {
            let alias = suffix.strip_prefix("models/").ok_or(UNKNOWN)?;
            visible(alias).ok_or(HIDDEN)?;
            entry(alias)
        };
        return Ok(Route::Discovery(json_reply(200, data)));
    }
    if suffix != "chat/completions" || parts.method != "POST" {
        return Err(UNKNOWN);
    }
    let mut body = decode(bytes, Format::Json)?;
    let object = body.as_object_mut().ok_or(BAD)?;
    if object
        .keys()
        .any(|k| !BASE.contains(&k.as_str()) && !profile.parameters.contains(k))
    {
        return Err(Diagnostic("unsupported_preset_field"));
    }
    let alias = object.get("model").and_then(Value::as_str).ok_or(BAD)?;
    let model = visible(alias).ok_or(HIDDEN)?;
    object.insert("model".into(), json!(model.id));
    let mut mapped = parts.clone();
    mapped.uri = "/openai/v1/chat/completions"
        .parse()
        .expect("canonical Chat route");
    mapped.extensions.insert(Extension(profile.extra));
    Ok(Route::Chat(Box::new(mapped), Bytes::from(body.to_string())))
}
