//! Reproducible fixture choices. Each purpose has a distinct indexed stream.
use crate::{Diagnostic, Result, matching::Hints, session::name};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Fixed,
    Once,
    Ordered,
    Cycle,
    Shuffle,
    Weighted,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Request,
    Attempt,
    Operation,
    Event,
    Session,
    Region,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    #[default]
    Uniform,
    Triangular,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    mode: Mode,
    labels: Vec<String>,
    #[serde(default)]
    weights: Vec<u64>,
    #[serde(default)]
    scope: Scope,
    #[serde(default)]
    purpose: Option<String>,
    #[serde(default)]
    allow_force: bool,
    #[serde(default)]
    tape: Vec<String>,
    #[serde(default)]
    refusals: Vec<String>,
    #[serde(default)]
    delay_ms: [u32; 2],
    #[serde(default)]
    distribution: Distribution,
    #[serde(default)]
    window_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Draw {
    pub algorithm: &'static str,
    pub seed: u64,
    pub ordinal: u64,
    pub counter: u64,
    pub scope: Scope,
    pub purpose: String,
    pub eligible: Vec<String>,
    pub chosen: String,
    pub bucket: u64,
    pub source: &'static str,
    pub delay_ms: u32,
    pub refused: bool,
}
#[derive(Clone, Copy)]
pub struct Identity<'a> {
    pub scenario: &'a str,
    pub seed: u64,
    pub rule: &'a str,
    pub hints: &'a Hints,
}

pub(crate) fn random(key: &[u8], name: &str, index: u64, bound: u64) -> u64 {
    let threshold = bound.wrapping_neg() % bound;
    let mut round = 0u32;
    loop {
        let hash = Sha256::new()
            .chain_update(key)
            .chain_update(name.as_bytes())
            .chain_update(index.to_le_bytes())
            .chain_update(round.to_le_bytes())
            .finalize();
        let n = u64::from_le_bytes(hash[..8].try_into().unwrap());
        if n >= threshold {
            return n % bound;
        }
        round += 1;
    }
}

impl Selection {
    pub fn validate(&self, n: usize) -> Result<()> {
        let invalid = Diagnostic("invalid_distribution");
        let labels = self.labels.iter().collect::<BTreeSet<_>>();
        if n == 0
            || n > 128
            || n != self.labels.len()
            || labels.len() != n
            || self.labels.iter().any(|s| !name(s))
            || self.purpose.as_ref().is_some_and(|v| !name(v))
            || self.delay_ms[0] > self.delay_ms[1]
            || self.delay_ms[1] > 10000
            || self.tape.len() > 1024
            || self.window_ms == Some(0)
            || self.scope == Scope::Region && self.window_ms.is_none()
            || self.scope != Scope::Region && self.window_ms.is_some()
        {
            return Err(invalid);
        }
        if matches!(self.mode, Mode::Once | Mode::Fixed) && n != 1 {
            return Err(invalid);
        }
        if self.mode == Mode::Weighted {
            if self.weights.len() != n
                || self
                    .weights
                    .iter()
                    .try_fold(0u64, |a, w| a.checked_add(*w))
                    .is_none_or(|t| t == 0)
            {
                return Err(invalid);
            }
        } else if !self.weights.is_empty() || self.scope != Scope::Request {
            return Err(invalid);
        }
        if self
            .tape
            .iter()
            .chain(&self.refusals)
            .any(|id| self.index(id).is_none())
        {
            return Err(invalid);
        }
        Ok(())
    }
    fn index(&self, name: &str) -> Option<usize> {
        self.labels
            .iter()
            .position(|s| s == name)
            .filter(|i| self.weights.get(*i) != Some(&0))
    }
    pub fn draw(&self, identity: Identity, visit: usize) -> Result<(usize, Draw)> {
        self.validate(self.labels.len())?;
        self.draw_validated(identity, visit)
    }
    // Only for compiled rules with a checked, immutable variant list.
    pub(crate) fn draw_validated(&self, identity: Identity, visit: usize) -> Result<(usize, Draw)> {
        let h = identity.hints;
        let purpose = self.purpose.as_deref().unwrap_or("response");
        let ordinal = visit as u64;
        let labels = self.labels.len();
        let mut group = None;
        let index = match self.scope {
            Scope::Request => ordinal,
            Scope::Session => 0,
            Scope::Attempt => {
                group = h.group.as_deref();
                u64::from(h.attempt.max(1))
            }
            Scope::Operation => {
                group = Some(h.group.as_deref().ok_or(Diagnostic("missing_draw_group"))?);
                0
            }
            Scope::Event => h.event.ok_or(Diagnostic("missing_event"))?,
            Scope::Region => h.time_ms / self.window_ms.unwrap(),
        };
        let domain = if self.scope == Scope::Region {
            json!(["region", h.region.as_deref().unwrap_or("local")])
        } else {
            json!([
                h.account.as_deref().unwrap_or("default"),
                h.run.as_deref().unwrap_or("default"),
                h.actor.as_deref().unwrap_or("main"),
                group
            ])
        };
        let key = json!([
            "indexed-v1",
            identity.scenario,
            identity.seed,
            identity.rule,
            purpose,
            self.scope,
            domain
        ])
        .to_string();
        let pick = |purpose, index, bound| random(key.as_bytes(), purpose, index, bound);
        let mut bucket = index;
        let mut source = "generator";
        let mut eligible = self
            .labels
            .iter()
            .enumerate()
            .filter(|(i, _)| self.weights.get(*i) != Some(&0))
            .map(|(_, name)| name.clone())
            .collect::<Vec<_>>();
        let chosen = if let Some(id) = h.force.as_ref() {
            if !self.allow_force {
                return Err(Diagnostic("force_disabled"));
            }
            source = "forced";
            self.index(id).ok_or(Diagnostic("invalid_forced_choice"))?
        } else if !self.tape.is_empty() {
            source = "tape";
            self.index(self.tape.get(visit).ok_or(Diagnostic("tape_exhausted"))?)
                .ok_or(Diagnostic("invalid_tape"))?
        } else {
            match self.mode {
                Mode::Fixed => 0,
                Mode::Once | Mode::Ordered if visit >= labels => {
                    return Err(Diagnostic("exhausted"));
                }
                Mode::Once | Mode::Ordered => visit,
                Mode::Cycle => visit % labels,
                Mode::Shuffle => {
                    let mut deck = (0..labels).collect::<Vec<_>>();
                    let start = visit / labels * labels;
                    for i in (1..labels).rev() {
                        let j = pick("deck", (start + i) as u64, (i + 1) as u64) as usize;
                        deck.swap(i, j)
                    }
                    let next = visit % labels;
                    eligible = deck[next..]
                        .iter()
                        .map(|i| self.labels[*i].clone())
                        .collect();
                    deck[next]
                }
                Mode::Weighted => {
                    bucket = pick("slot", index, self.weights.iter().sum());
                    let mut cursor = bucket;
                    self.weights
                        .iter()
                        .position(|w| {
                            if cursor < *w {
                                true
                            } else {
                                cursor -= *w;
                                false
                            }
                        })
                        .unwrap()
                }
            }
        };
        let width = u64::from(self.delay_ms[1] - self.delay_ms[0]) + 1;
        let first = pick("latency", index, width);
        let wait = match self.distribution {
            Distribution::Uniform => first,
            Distribution::Triangular => (first + pick("latency-2", index, width)) / 2,
        };
        let name = &self.labels[chosen];
        Ok((
            chosen,
            Draw {
                algorithm: "indexed-v1",
                seed: identity.seed,
                ordinal,
                counter: index,
                scope: self.scope,
                purpose: purpose.to_string(),
                eligible,
                chosen: name.clone(),
                bucket,
                source,
                delay_ms: self.delay_ms[0] + wait as u32,
                refused: self.refusals.contains(name),
            },
        ))
    }
}
