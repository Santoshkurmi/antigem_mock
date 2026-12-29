//! Version 1 fault campaigns. No sockets, provider payloads or credentials.
use crate::{Diagnostic, Result, matching::Hints, session::name};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Auth,
    InvalidInput,
    Throttle,
    Overload,
    Timeout,
    Redirect,
    Loss,
    DelayHeaders,
    DelayBody,
    StallArguments,
    StreamError,
    PostSuccess,
    Dns,
    Tls,
    Reset,
    InvalidEncoding,
    Truncated,
}
impl Fault {
    pub fn surface(self) -> &'static str {
        match self {
            Self::Dns | Self::Tls => "harness",
            Self::Reset | Self::InvalidEncoding | Self::Truncated => "transport_peer",
            Self::StallArguments | Self::StreamError => "stream",
            Self::Loss
            | Self::PostSuccess
            | Self::DelayHeaders
            | Self::DelayBody
            | Self::Redirect => "transport",
            _ => "provider",
        }
    }
    pub fn peer(self) -> bool {
        matches!(self.surface(), "harness" | "transport_peer")
    }
}
pub fn catalog() -> serde_json::Value {
    use Fault::*;
    let all = [
        Auth,
        InvalidInput,
        Throttle,
        Overload,
        Timeout,
        Redirect,
        Loss,
        DelayHeaders,
        DelayBody,
        StallArguments,
        StreamError,
        PostSuccess,
        Dns,
        Tls,
        Reset,
        InvalidEncoding,
        Truncated,
    ];
    json!({"schema":"antigem.faults/v1","faults":all.iter().map(|f|json!({"kind":f,"surface":f.surface()})).collect::<Vec<_>>()})
}
fn one() -> u64 {
    1
}
fn always() -> u32 {
    1_000_000
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub priority: i32,
    pub kind: Fault,
    pub account: Option<String>,
    pub provider: Option<String>,
    pub route: Option<String>,
    pub actor: Option<String>,
    pub run: Option<String>,
    pub state: Option<String>,
    pub operation: Option<String>,
    pub attempt: Option<u32>,
    #[serde(default = "one")]
    pub first: u64,
    #[serde(default = "one")]
    pub every: u64,
    pub limit: Option<u64>,
    #[serde(default = "always")]
    pub chance_ppm: u32,
    #[serde(default)]
    pub start_ms: u64,
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub cooldown_ms: u64,
    pub delay_ms: Option<u32>,
    pub retry_after_ms: Option<u32>,
    pub retryable: Option<bool>,
    pub after: Option<crate::schedule::Kind>,
    pub occurrence: Option<u16>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: String,
    pub revision: u64,
    #[serde(default)]
    pub seed: u64,
    pub rules: Vec<Rule>,
}
#[derive(Default, Clone)]
struct Counter {
    seen: u64,
    matched: u64,
    next: u64,
}
type Scope = (u64, String, String);
#[derive(Default)]
pub struct Campaign {
    policy: Option<Policy>,
    /// Register at most 512 key/run/actor scopes per revision.
    counts: BTreeMap<Scope, Vec<Counter>>,
}
#[derive(Serialize, Clone)]
pub struct Hit {
    pub id: String,
    pub revision: u64,
    pub kind: Fault,
    pub ordinal: u64,
    pub draw: u32,
    pub matched: u64,
    pub cooldown_until: u64,
    #[serde(skip)]
    pub rule: Rule,
}
impl Policy {
    pub fn compile(mut self) -> Result<Campaign> {
        let bad = Diagnostic("invalid_fault_policy");
        if self.schema != "antigem.faults/v1"
            || self.revision == 0
            || self.revision == u64::MAX
            || self.rules.is_empty()
            || self.rules.len() > 64
        {
            return Err(bad);
        }
        let mut ids = BTreeSet::new();
        let mut ranks = BTreeSet::new();
        for r in &self.rules {
            if r.kind.peer() {
                return Err(Diagnostic("harness_capability_required"));
            }
            if !name(&r.id)
                || !ids.insert(&r.id)
                || !ranks.insert(r.priority)
                || [&r.account, &r.run, &r.actor, &r.operation, &r.state]
                    .into_iter()
                    .flatten()
                    .any(|v| !name(v))
                || r.provider
                    .as_deref()
                    .is_some_and(|p| !matches!(p, "openai" | "anthropic" | "gemini"))
                || r.route.as_deref().is_some_and(|p| {
                    !matches!(
                        p,
                        "chat" | "responses" | "messages" | "generate_content" | "interactions"
                    )
                })
                || r.attempt.is_some_and(|n| !(1..=1_000_000).contains(&n))
                || r.first == 0
                || r.every == 0
                || r.limit == Some(0)
                || r.chance_ppm > always()
                || r.duration_ms
                    .is_some_and(|n| n == 0 || r.start_ms.checked_add(n).is_none())
                || r.cooldown_ms > 86400000
                || r.retry_after_ms.is_some_and(|n| n > 60000)
                || r.delay_ms.is_some_and(|v| !(1..=45000).contains(&v))
                || r.delay_ms.is_some()
                    != matches!(
                        r.kind,
                        Fault::DelayHeaders | Fault::DelayBody | Fault::StallArguments
                    )
                || r.after.is_some() && r.kind != Fault::StreamError
                || matches!(r.after, Some(crate::schedule::Kind::End))
                || r.occurrence.is_some() && r.kind.surface() != "stream"
                || r.occurrence == Some(0)
                || (r.retry_after_ms.is_some() || r.retryable.is_some())
                    && r.kind.surface() != "provider"
            {
                return Err(bad);
            }
        }
        self.rules.sort_by_key(|r| std::cmp::Reverse(r.priority));
        Ok(Campaign {
            policy: Some(self),
            counts: Default::default(),
        })
    }
}
impl Campaign {
    pub fn policy(&self) -> Option<&Policy> {
        self.policy.as_ref()
    }
    pub fn retain(&mut self, live: impl Fn(u64) -> bool) {
        self.counts.retain(|(id, _, _), _| live(*id))
    }
    pub fn select(
        &mut self,
        key: u64,
        provider: &str,
        state: Option<&str>,
        op: Option<&str>,
        h: &Hints,
    ) -> Result<Option<Hit>> {
        let Some(p) = &self.policy else {
            return Ok(None);
        };
        let actor = h.actor.as_deref().unwrap_or("main");
        let run = h.run.as_deref().unwrap_or("default");
        let account = h.account.as_deref().unwrap_or("default");
        let scope = (key, run.to_owned(), actor.to_owned());
        if self.counts.len() >= 512 && !self.counts.contains_key(&scope) {
            return Err(Diagnostic("campaign_scope_limit"));
        }
        let counters = self
            .counts
            .entry(scope)
            .or_insert_with(|| vec![Counter::default(); p.rules.len()]);
        let mut winner = None;
        for (r, c) in p.rules.iter().zip(counters) {
            let time = h.time_ms;
            if time < r.start_ms
                || r.duration_ms.is_some_and(|n| time - r.start_ms >= n)
                || r.attempt.is_some_and(|a| a != h.attempt.max(1))
                || r.provider.as_deref().is_some_and(|v| v != provider)
                || r.route
                    .as_deref()
                    .is_some_and(|v| Some(v) != h.route.as_deref())
                || r.run.as_deref().is_some_and(|v| v != run)
                || r.account.as_deref().is_some_and(|v| v != account)
                || r.actor.as_deref().is_some_and(|v| v != actor)
                || r.state.as_deref().is_some_and(|v| Some(v) != state)
                || r.operation.as_deref().is_some_and(|v| Some(v) != op)
            {
                continue;
            }
            c.seen = c.seen.saturating_add(1);
            if winner.is_some()
                || time < c.next
                || c.seen < r.first
                || !(c.seen - r.first).is_multiple_of(r.every)
                || r.limit.is_some_and(|n| n <= c.matched)
            {
                continue;
            }
            let domain = json!(["campaign-v1", p.seed, r.id, account, run, actor]).to_string();
            let draw = crate::choice::random(domain.as_bytes(), "fault", c.seen, 1_000_000) as u32;
            if draw >= r.chance_ppm {
                continue;
            }
            c.matched = c.matched.saturating_add(1);
            c.next = if r.cooldown_ms == 0 {
                0
            } else {
                time.saturating_add(r.cooldown_ms)
            };
            winner = Some(Hit {
                id: r.id.clone(),
                kind: r.kind,
                revision: p.revision,
                ordinal: c.seen,
                draw,
                matched: c.matched,
                cooldown_until: c.next,
                rule: r.clone(),
            });
        }
        Ok(winner)
    }
}
