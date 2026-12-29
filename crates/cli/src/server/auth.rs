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
            "openai" | "openresponses" => Some(Self::Openai),
            "anthropic" | "anthropic-gateway" => Some(Self::Anthropic),
            "gemini" => Some(Self::Gemini),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Grant {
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
    pub fn allows(&self, id: &str) -> bool {
        self.models.as_ref().is_none_or(|m| m.contains(id))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub label: Option<String>,
    pub ttl_seconds: u32,
    pub models: Option<Vec<String>>,
    #[serde(default)]
    pub pin_catalog: bool,
    pub provider: Option<Provider>,
}
pub struct Keys {
    owner: String,
    next: u64,
    active: HashMap<String, Grant>,
}

impl Keys {
    pub fn new(owner: String) -> Self {
        Self {
            owner,
            next: 1,
            active: HashMap::new(),
        }
    }
    pub fn expire(&mut self) {
        let now = Instant::now();
        self.active.retain(|_, g| g.expires > now);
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
    pub fn revoke(&mut self, id: u64) -> bool {
        let old = self.active.len();
        self.active.retain(|_, g| g.id != id);
        old != self.active.len()
    }
    pub fn is_live(&self, id: u64) -> bool {
        self.active
            .values()
            .any(|g| g.id == id && g.expires > Instant::now())
    }
    pub fn owner(&self, key: &str) -> bool {
        self.owner == key
    }
    pub fn lookup(&self, key: &str) -> Option<Grant> {
        self.active
            .get(key)
            .filter(|g| g.expires > Instant::now())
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
    let mut result = None;
    for name in ["authorization", "x-api-key", "x-goog-api-key"] {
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
