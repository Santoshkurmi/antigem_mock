//! Tokens refer only to synthetic, locally issued block fixtures.
//! No vendor credentials or reasoning data are created or interpreted.
use super::{
    auth::random_id,
    native::{Answer, Error, INVALID, Request, Result},
};
use mock_core::{
    dialects::{Echo, Reasoning, Visibility},
    input::Turn,
    rules::Finish,
};
use serde_json::Value;
use std::{
    collections::{BTreeSet, VecDeque},
    time::{Duration, Instant},
};

const ECHO_ERROR: Error = Error(400, "invalid_continuation");
struct Handle {
    token: String,
    key: u64,
    route: &'static str,
    model: String,
    slot: usize,
    value: Value,
    expires: Instant,
    once: bool,
}
#[derive(Default)]
pub struct Handles(VecDeque<Handle>);

impl Handles {
    pub fn revoke(&mut self, id: u64) {
        self.0.retain(|h| h.key != id)
    }
    pub fn expire(&mut self) {
        self.0.retain(|h| h.expires > Instant::now())
    }
}

impl Request<'_> {
    pub fn protect(
        &self,
        turn: &Turn,
        answer: &mut Answer,
        block: &mut Value,
        slot: usize,
        field: &str,
    ) -> Result<()> {
        let cfg = answer.wire.reasoning.clone().unwrap_or_default();
        if cfg.echo == Echo::Missing {
            return Ok(());
        }
        // Base64-compatible opaque characters so SDK byte fields round-trip.
        let token = random_id("MOCK").map_err(|_| Error(503, "entropy_unavailable"))?;
        block[field] = Value::String(token.clone());
        if cfg.echo == Echo::Mismatched {
            block[field] =
                Value::String(random_id("MOCK").map_err(|_| Error(503, "entropy_unavailable"))?);
        }
        let mut value = block.clone();
        if let Some(v) = value.as_object_mut() {
            v.remove(field);
        }
        if value.to_string().len() > 16384 {
            return Err(Error(413, "continuation_limit"));
        }
        let keys = self.state.keys.clone();
        let store = self.state.reasoning.clone();
        let record = Handle {
            key: self.grant.id,
            route: self.route,
            model: turn.model.clone(),
            slot,
            token,
            value,
            expires: if cfg.echo == Echo::Stale {
                Instant::now()
            } else {
                self.grant
                    .expires
                    .min(Instant::now() + Duration::from_secs(cfg.ttl_seconds.into()))
            },
            once: cfg.echo == Echo::Once,
        };
        answer.observation.hooks.push(Box::new(move || {
            if keys.lock().unwrap().is_live(record.key) {
                let mut handles = store.lock().unwrap();
                handles.expire();
                if handles.0.len() >= 256 {
                    handles.0.pop_front();
                }
                handles.0.push_back(record)
            }
        }));
        Ok(())
    }

    /// Validate a whole input batch before consuming single-use receipts.
    pub fn check_echoes(
        &self,
        model: &str,
        blocks: Vec<(usize, &Value, &str)>,
        consume: bool,
    ) -> Result<()> {
        if blocks.is_empty() {
            return Ok(());
        }
        let mut seen = BTreeSet::new();
        let mut registry = self.state.reasoning.lock().unwrap();
        registry.expire();
        for (slot, v, name) in blocks {
            let token = v[name].as_str().ok_or(ECHO_ERROR)?;
            if !seen.insert(token) {
                return Err(ECHO_ERROR);
            }
            let entry = registry
                .0
                .iter()
                .find(|r| r.token == token)
                .ok_or(ECHO_ERROR)?;
            if entry.key != self.grant.id
                || entry.route != self.route
                || entry.model != model
                || entry.slot != slot
            {
                return Err(ECHO_ERROR);
            }
            let mut bare = v.clone();
            bare.as_object_mut().ok_or(ECHO_ERROR)?.remove(name);
            if bare != entry.value {
                return Err(ECHO_ERROR);
            }
        }
        if consume
            && self.state.stage.is_some()
            && registry
                .0
                .iter()
                .any(|entry| entry.once && seen.contains(entry.token.as_str()))
        {
            return Err(Error(409, "single_use_requires_direct_delivery"));
        }
        if consume {
            registry
                .0
                .retain(|h| !h.once || !seen.contains(h.token.as_str()))
        }
        Ok(())
    }

    pub fn supports_thinking(&self, turn: &Turn) -> bool {
        let catalog = self
            .grant
            .pinned
            .clone()
            .unwrap_or_else(|| self.state.registry.lock().unwrap().current.clone());
        catalog
            .resolve(self.provider, &turn.model)
            .is_some_and(|m| m.thinking)
    }
}

pub fn configure(
    req: &Request,
    turn: &Turn,
    answer: &mut Answer,
    config: &Value,
    budget: &Value,
) -> Result<Option<Reasoning>> {
    let Some(mut spec) = answer.wire.reasoning.clone() else {
        if !config.is_null() {
            return Err(Error(400, "reasoning_not_configured"));
        }
        return Ok(None);
    };
    if !req.supports_thinking(turn) {
        return Err(Error(400, "reasoning_disabled"));
    }
    if spec.position != 0 && req.provider != super::auth::Provider::Anthropic {
        return Err(Error(400, "unsupported_thought_position"));
    }
    if spec.duration_ms > 0 {
        answer.observation.schedule.first_text_ms = spec
            .duration_ms
            .max(answer.observation.schedule.first_text_ms);
    }
    if !config.is_null() && !config.is_object() {
        return Err(INVALID);
    }
    let effort = config
        .get("effort")
        .or_else(|| config.get("thinkingLevel"))
        .or_else(|| config.get("thinking_level"));
    if let Some(e) = effort {
        match e.as_str() {
            Some("none") => {
                spec.visibility = Visibility::Omitted;
                spec.tokens = 0
            }
            Some(
                "minimal" | "low" | "medium" | "high" | "xhigh" | "LOW" | "MEDIUM" | "HIGH"
                | "MINIMAL",
            ) => {}
            _ => return Err(Error(400, "invalid_effort")),
        }
    }
    if config["type"] == "disabled" || config["includeThoughts"] == false {
        spec.visibility = Visibility::Omitted;
        spec.tokens = 0;
    }
    let limit = if budget.is_null() {
        turn.max_output
    } else {
        budget
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(INVALID)?
            .min(turn.max_output)
    };
    if limit == 0 {
        spec.visibility = Visibility::Omitted;
        spec.tokens = 0
    }
    if spec.tokens >= limit && limit > 0 && spec.visibility != Visibility::Omitted {
        spec.tokens = limit;
        spec.visibility = Visibility::Only;
        answer.finish = Finish::Length
    }
    if spec.visibility == Visibility::Only {
        answer.parts.clear();
        answer.calls.clear();
        answer.observation.calls_pending.clear();
        if !matches!(answer.finish, Finish::Interrupted) {
            answer.finish = Finish::Length
        }
        if spec.duration_ms > 0 {
            answer.observation.schedule.close_ms = spec.duration_ms;
        }
    }
    if let Some(counts) = &mut answer.usage {
        if req.provider == super::auth::Provider::Gemini {
            if spec.visibility == Visibility::Only {
                counts.output = 0
            }
        } else if spec.visibility == Visibility::Only {
            counts.output = spec.tokens
        } else {
            counts.output = counts.output.max(spec.tokens).min(turn.max_output)
        }
    } else {
        answer.usage = Some(mock_core::rules::Usage {
            input: 0,
            output: if req.provider == super::auth::Provider::Gemini {
                0
            } else {
                spec.tokens
            },
        })
    }
    Ok(Some(spec))
}
