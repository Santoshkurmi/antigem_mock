use super::catalog::{Catalog, valid_name};
use hyper::http::request::Parts;
use mock_core::{Diagnostic, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub fn random_id(prefix: &str) -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|_| Diagnostic("entropy_unavailable"))?;
    use std::fmt::Write;
    let mut id = prefix.to_owned();
    for b in bytes {
        write!(id, "{b:02x}").expect("string write")
    }
    Ok(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Data,
    Owner,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Openai,
    Anthropic,
    Gemini,
}
impl Provider {
    pub fn from_path(path: &str) -> Option<Self> {
        match path.split('/').nth(1)? {
            "openai" | "openresponses" | "compatible" => Some(Self::Openai),
            "anthropic" | "anthropic-gateway" => Some(Self::Anthropic),
            "gemini" => Some(Self::Gemini),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialOrd, Ord, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Models,
    Generate,
    Debug,
    Store,
    Jobs,
    Tools,
    Mcp,
    Agents,
    Presets,
    Cloud,
    Custom,
    Service,
    Local,
    Retrieval,
    Media,
    #[cfg(feature = "realtime")]
    Realtime,
}
#[derive(Clone)]
pub struct Grant {
    pub team_only: Arc<std::sync::atomic::AtomicBool>,
    pub tool_offer: Option<u64>,
    pub revoked: Arc<tokio::sync::Notify>,
    pub scopes: Option<BTreeSet<Scope>>,
    pub until: Option<u64>,
    pub receipt: super::ledger::Receipt,
    pub incident: Option<Arc<super::faults::Incident>>,
    pub delay: Arc<std::sync::atomic::AtomicU64>,
    pub expected: Option<u64>,
    pub operation: Option<String>,
    pub lease: super::sessions::Lease,
    pub cancel: Option<Arc<tokio::sync::Notify>>,
    pub hints: mock_core::matching::Hints,
    pub id: u64,
    pub provider: Option<Provider>,
    pub expires: Instant,
    pub models: Option<Arc<BTreeSet<String>>>,
    pub pinned: Option<Arc<Catalog>>,
}
impl Grant {
    pub fn permits(&self, parts: &Parts) -> bool {
        let Some(scopes) = &self.scopes else {
            return true;
        };
        let path = parts.uri.path();
        if scopes.contains(&Scope::Service) {
            return scopes.len() == 1 && path.starts_with("/services/v1/");
        }
        if matches!(
            path,
            "/openai/v1/check" | "/anthropic/v1/check" | "/gemini/v1beta/check"
        ) {
            return true;
        }
        if parts.headers.contains_key("x-mock-tool-offer") && !scopes.contains(&Scope::Tools) {
            return false;
        }
        let scope = if path.starts_with("/services/v1/") {
            Scope::Service
        } else if path.starts_with("/custom/v1/") {
            Scope::Custom
        } else if super::media::matches(path) {
            Scope::Media
        } else if super::retrieval::matches(path) {
            Scope::Retrieval
        } else if path.starts_with("/local/") {
            Scope::Local
        } else if path.starts_with("/cloud/") {
            Scope::Cloud
        } else if path.starts_with("/compatible/") {
            Scope::Presets
        } else if super::agents::matches(path) {
            Scope::Agents
        } else if path == "/mcp" {
            Scope::Mcp
        } else if path.starts_with("/tools/v1/") {
            Scope::Tools
        } else if matches!(
            path,
            "/openai/v1/simulate" | "/openai/v1/explain" | "/openai/v1/inspect"
        ) {
            Scope::Debug
        } else if parts.method == "GET" && (path.ends_with("/models") || path.contains("/models/"))
        {
            Scope::Models
        } else if path.contains("/jobs") || path.contains("/batches") {
            Scope::Jobs
        } else if parts.method == "POST" && !path.contains("/cachedContents") {
            Scope::Generate
        } else {
            Scope::Store
        };
        scopes.contains(&scope)
    }
    fn live(&self, clock: &super::clock::Clock) -> bool {
        self.expires > Instant::now() && self.until.is_none_or(|t| clock.now() < t)
    }
    pub fn allows(&self, id: &str) -> bool {
        self.models.as_ref().is_none_or(|m| m.contains(id))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub scopes: Option<BTreeSet<Scope>>,
    pub label: Option<String>,
    pub ttl_seconds: u32,
    pub models: Option<Vec<String>>,
    #[serde(default)]
    pub pin_catalog: bool,
    pub provider: Option<Provider>,
}
pub struct Keys {
    clock: super::clock::Clock,
    owner: String,
    next: u64,
    active: HashMap<String, Grant>,
}

impl Keys {
    pub fn new(owner: String, clock: super::clock::Clock) -> Self {
        Self {
            clock,
            owner,
            next: 1,
            active: HashMap::new(),
        }
    }
    pub fn expire(&mut self) {
        self.active.retain(|_, g| g.live(&self.clock));
    }
    pub fn issue(&mut self, opts: Options, pinned: Option<Arc<Catalog>>) -> Result<(String, u64)> {
        if !(1..=86400).contains(&opts.ttl_seconds) {
            return Err(Diagnostic("invalid_ttl"));
        }
        let now = Instant::now();
        if opts.label.as_ref().is_some_and(|s| !valid_name(s)) {
            return Err(Diagnostic("invalid_label"));
        }
        self.expire();
        if self.active.len() >= 128 {
            return Err(Diagnostic("key_limit"));
        }
        if opts
            .models
            .as_ref()
            .is_some_and(|m| m.len() > 256 || m.iter().any(|s| !valid_name(s)))
        {
            return Err(Diagnostic("invalid_model_scope"));
        }
        let token = random_id("mock-test-")?;
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or(Diagnostic("key_limit"))?;
        self.active.insert(
            token.clone(),
            Grant {
                team_only: Default::default(),
                tool_offer: None,
                revoked: Default::default(),
                scopes: opts.scopes,
                until: None,
                receipt: Default::default(),
                incident: None,
                delay: Arc::default(),
                expected: None,
                operation: None,
                lease: Default::default(),
                cancel: None,
                id,
                provider: opts.provider,
                hints: mock_core::matching::Hints {
                    account: opts.label,
                    ..Default::default()
                },
                models: opts.models.map(|m| Arc::new(m.into_iter().collect())),
                pinned,
                expires: now + Duration::from_secs(opts.ttl_seconds.into()),
            },
        );
        Ok((token, id))
    }
    pub fn set_virtual_expiry(&mut self, key: &str, until: u64) {
        if let Some(g) = self.active.get_mut(key) {
            g.until = Some(until)
        }
    }
    #[cfg(feature = "studio")]
    pub(super) fn token_for_test(&self, id: u64) -> Option<String> {
        self.active
            .iter()
            .find(|(_, grant)| grant.id == id && grant.live(&self.clock))
            .map(|(token, _)| token.clone())
    }
    pub(super) fn by_id(&self, id: u64) -> Option<Grant> {
        self.active
            .values()
            .find(|g| g.id == id && g.live(&self.clock))
            .cloned()
    }
    pub fn inventory(&self) -> serde_json::Value {
        let mut list = self
            .active
            .values()
            .filter(|g| g.live(&self.clock))
            .collect::<Vec<_>>();
        list.sort_by_key(|g| g.id);
        serde_json::json!({"keys":list.into_iter().map(|g|serde_json::json!({"id":g.id,
           "provider":g.provider,"label":g.hints.account,"scopes":g.scopes,"models":g.models.as_deref(),"until_ms":g.until,"pinned":g.pinned.as_ref().map(|c|c.revision),
           "ttl_seconds":g.expires.saturating_duration_since(Instant::now()).as_secs()})).collect::<Vec<_>>()})
    }
    pub fn revoke(&mut self, id: u64) -> bool {
        let old = self.active.len();
        self.active.retain(|_, g| {
            if g.id == id {
                g.revoked.notify_waiters();
                false
            } else {
                true
            }
        });
        old != self.active.len()
    }
    pub fn is_live(&self, id: u64) -> bool {
        self.active
            .values()
            .any(|g| g.id == id && g.live(&self.clock))
    }
    pub fn owner(&self, key: &str) -> bool {
        self.owner == key
    }
    pub fn lookup(&self, key: &str) -> Option<Grant> {
        self.active
            .get(key)
            .filter(|g| g.live(&self.clock))
            .cloned()
    }
}

/// Require exactly one credential using a scheme appropriate for the target.
pub fn credential(
    parts: &Parts,
    channel: Channel,
    provider: Option<Provider>,
    allow_query: bool,
) -> Option<String> {
    let alternate = parts.headers.contains_key("x-mock-service-key");
    let mut result = None;
    if alternate {
        if channel != Channel::Data
            || !parts.uri.path().starts_with("/services/v1/")
            || parts.headers.get_all("x-mock-service-key").iter().count() != 1
            || parts.headers.contains_key("x-goog-api-key")
        {
            return None;
        }
        result = Some(
            parts
                .headers
                .get("x-mock-service-key")?
                .to_str()
                .ok()?
                .to_owned(),
        );
    }
    for name in ["authorization", "x-api-key", "x-goog-api-key"] {
        if alternate {
            break;
        }
        for value in parts.headers.get_all(name) {
            if result.is_some() {
                return None;
            }
            let value = value.to_str().ok()?;
            result = Some(match name {
                "authorization"
                    if channel == Channel::Owner || provider != Some(Provider::Gemini) =>
                {
                    let (scheme, token) = value.split_once(' ')?;
                    if !scheme.eq_ignore_ascii_case("bearer") {
                        return None;
                    }
                    token.to_owned()
                }
                "x-api-key"
                    if channel == Channel::Data && provider == Some(Provider::Anthropic) =>
                {
                    value.to_owned()
                }
                "x-goog-api-key"
                    if channel == Channel::Data && provider == Some(Provider::Gemini) =>
                {
                    value.to_owned()
                }
                _ => return None,
            })
        }
    }
    if let Some(query) = parts.uri.query() {
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            if key == "key" {
                if !allow_query
                    || channel != Channel::Data
                    || provider != Some(Provider::Gemini)
                    || result.is_some()
                {
                    return None;
                }
                result = Some(value.into_owned())
            } else if matches!(
                &*key,
                "token" | "api_key" | "access_token" | "authorization"
            ) {
                return None;
            }
        }
    }
    result.filter(|key| !key.is_empty())
}
