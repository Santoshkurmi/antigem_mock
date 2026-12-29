//! Declarative state graph. The HTTP host owns persistence and delivery receipts.
use crate::{Diagnostic, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    pub set: BTreeMap<String, Value>,
    pub wait_ms: u32,
    pub expect: Vec<String>,
    pub terminal: bool,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Flow {
    pub initial: String,
    pub states: BTreeMap<String, State>,
    pub ttl_seconds: u32,
    pub max_turns: u32,
    pub history: usize,
    pub metadata_key: Option<String>,
}
impl Default for Flow {
    fn default() -> Self {
        Self {
            initial: "start".into(),
            states: BTreeMap::new(),
            ttl_seconds: 900,
            max_turns: 10000,
            history: 32,
            metadata_key: None,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    RequestReserved,
    ResponseFinished,
    CallCommitted,
    ResultObserved,
    EffectVerified,
}

#[derive(Clone, Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub at: Boundary,
    pub to: String,
}

pub fn name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        && !s.starts_with("mock-owner-")
        && !s.starts_with("mock-test-")
}

impl Flow {
    pub fn validate(&self, ids: &std::collections::BTreeSet<String>) -> Result<()> {
        let bad = Diagnostic("invalid_session");
        if !self.states.contains_key(&self.initial)
            || self.states.len() > 128
            || !(1..=86400).contains(&self.ttl_seconds)
            || !(1..=1_000_000).contains(&self.max_turns)
            || !(1..=128).contains(&self.history)
            || self
                .metadata_key
                .as_deref()
                .is_some_and(|s| !name(s) || crate::matching::sensitive(s))
        {
            return Err(bad);
        }
        let mut names = std::collections::BTreeSet::new();
        for (id, state) in &self.states {
            if !name(id)
                || state.wait_ms > 10000
                || state.expect.iter().any(|n| !ids.contains(n))
                || state.terminal && !state.expect.is_empty()
            {
                return Err(bad);
            }
            for (k, v) in &state.set {
                if !name(k)
                    || crate::matching::sensitive(k)
                    || v.is_object()
                    || v.is_array()
                    || v.to_string().len() > 256
                {
                    return Err(bad);
                }
                names.insert(k);
            }
        }
        if names.len() > 32 {
            return Err(Diagnostic("session_variable_limit"));
        }
        Ok(())
    }
}
