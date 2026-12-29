//! Pull-based large reply generation. Neither the plan nor the producer
//! contains the expanded response. Clone a cursor to checkpoint in memory.
mod cursor;
mod program;

use crate::{Diagnostic, Result};
pub use cursor::Cursor;
pub use program::Kind;
use program::{BAD, LIMIT, Loop};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub const HARD_BYTES: u64 = 2 << 30;
pub const HARD_STEPS: u64 = 20_000_000;
pub const PIECE: usize = 65536;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub payload_bytes_per_reply: u64,
    pub loop_steps_per_reply: u64,
    pub nesting: usize,
    pub concurrent_streams: usize,
    pub private_spool_bytes: u64,
    pub wall_ms: u64,
    pub turns: u64,
    pub virtual_ms: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            payload_bytes_per_reply: 64 << 20,
            loop_steps_per_reply: 1_000_000,
            nesting: 6,
            concurrent_streams: 1,
            private_spool_bytes: 64 << 20,
            wall_ms: 60000,
            turns: 1,
            virtual_ms: 86_400_000,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Emit {
    pub target_chunk_bytes: usize,
    pub tick_ms: u64,
    pub split: String,
}
impl Default for Emit {
    fn default() -> Self {
        Self {
            target_chunk_bytes: 16384,
            tick_ms: 0,
            split: "utf8".into(),
        }
    }
}

#[derive(Debug)]
pub struct Program {
    root: Arc<Loop>,
    pub kind: Kind,
    pub limits: Limits,
    pub emit: Emit,
    seed: u64,
    pub fingerprint: String,
    pub exact: Option<u64>,
    pub items: Option<u64>,
    pub tokens: Option<u64>,
    pub fence: Option<String>,
}

fn take<T: serde::de::DeserializeOwned>(source: &mut Value, field: &str) -> Result<Option<T>> {
    source
        .as_object_mut()
        .ok_or(BAD)?
        .remove(field)
        .map(|v| serde_json::from_value(v).map_err(|_| BAD))
        .transpose()
}

impl Program {
    pub fn compile(mut source: Value, limits: Limits, seed: u64) -> Result<Self> {
        let fingerprint = format!(
            "{:x}",
            Sha256::digest(json!(["generator/v1", seed, source, limits]).to_string())
        );
        if limits.nesting == 0
            || limits.nesting > 8
            || limits.loop_steps_per_reply > HARD_STEPS
            || limits.payload_bytes_per_reply > HARD_BYTES
            || limits.concurrent_streams == 0
            || limits.concurrent_streams > 8
            || !(1..=3600000).contains(&limits.wall_ms)
            || limits.private_spool_bytes > HARD_BYTES
        {
            return Err(LIMIT);
        }
        let kind = take(&mut source, "kind")?.ok_or(BAD)?;
        let emit: Emit = take(&mut source, "emit")?.unwrap_or_default();
        if !(4..=PIECE).contains(&emit.target_chunk_bytes)
            || emit.split != "utf8"
            || emit.tick_ms > 10000
        {
            return Err(BAD);
        }
        if take::<String>(&mut source, "on_limit")?.is_some_and(|s| s != "fail") {
            return Err(BAD);
        }
        let expected = take::<u64>(&mut source, "exact_bytes")?;
        let items = take(&mut source, "exact_items")?;
        let tokens = take(&mut source, "exact_tokens")?;
        let tokenizer = take::<String>(&mut source, "tokenizer")?;
        if tokens.is_some() != tokenizer.is_some()
            || tokenizer.is_some_and(|s| s != "unicode-whitespace/v1")
        {
            return Err(Diagnostic("unsupported_tokenizer"));
        }
        let fence = take::<String>(&mut source, "fence")?;
        if fence.as_ref().is_some_and(|s| {
            kind != Kind::Source || s.len() > 32 || !s.bytes().all(|b| b.is_ascii_alphanumeric())
        }) {
            return Err(BAD);
        }
        let root = program::build(source, kind, limits.nesting)?;
        let overhead = match (kind, &fence) {
            (Kind::Json, _) => 2,
            (Kind::Source, Some(s)) => s.len() as u64 + 9,
            _ => 0,
        };
        let fixed = root
            .exact
            .map(|v| v.checked_add(overhead).ok_or(LIMIT))
            .transpose()?;
        if root.steps > limits.loop_steps_per_reply
            || expected
                .or(fixed)
                .is_some_and(|n| n > limits.payload_bytes_per_reply)
            || items.is_some_and(|n| n > root.records)
            || matches!((fixed,expected),(Some(a),Some(b)) if a!=b)
        {
            return Err(LIMIT);
        }
        Ok(Self {
            root,
            kind,
            limits,
            emit,
            seed,
            fingerprint,
            exact: expected.or(fixed),
            items,
            tokens,
            fence,
        })
    }
    pub fn preview(&self) -> Value {
        json!({"recipe":self.fingerprint,"iterations":self.root.times,"maximum_steps":self.root.steps,
            "maximum_items":self.root.records,"exact_bytes":self.exact,"maximum_bytes":self.limits.payload_bytes_per_reply,
            "target_chunk_bytes":self.emit.target_chunk_bytes,"approx_tokens":self.exact.map(|n|n.div_ceil(4))})
    }
    pub fn start(self: &Arc<Self>, limit: u64) -> Result<Cursor> {
        Cursor::new(self.clone(), limit)
    }
}
