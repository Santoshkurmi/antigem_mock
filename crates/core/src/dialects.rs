//! Typed wire overrides on top of portable response actions.
use crate::{Diagnostic, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    #[serde(default)]
    pub schedule: crate::schedule::Schedule,
    pub reasoning: Option<Reasoning>,
    #[serde(default)]
    pub calls: Vec<Proposal>,
    #[serde(default)]
    pub output: Output,
    pub anthropic: Option<Messages>,
    pub gemini: Option<Gemini>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Messages {
    pub cache_read: u32,
    pub cache_write: u32,
    pub input_tokens: Option<u32>,
    pub stop_reason: Option<Stop>,
    pub stop_sequence: Option<String>,
    pub additional_blocks: Vec<Block>,
    pub ping: bool,
    pub fault: Option<BlockFault>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    EndTurn,
    MaxTokens,
    PauseTurn,
    Refusal,
    ToolUse,
    StopSequence,
    ModelContextWindowExceeded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockFault {
    FutureEvent,
    DuplicateIndex,
    WrongOrder,
    Overload,
    PartialInput,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ServerToolUse {
        id: String,
        name: String,
        input: Value,
    },
    WebSearchToolResult {
        tool_use_id: String,
        content: Value,
    },
}
impl Wire {
    pub fn validate(&self) -> Result<()> {
        self.schedule.validate()?;
        self.output.validate()?;
        if !self.calls.is_empty() && self.output.mode != OutputMode::Exact {
            return Err(Diagnostic("incompatible_tool_output"));
        }
        if self.calls.len() > 16 {
            return Err(Diagnostic("call_limit"));
        }
        for call in &self.calls {
            call.validate()?
        }
        if self.reasoning.as_ref().is_some_and(|r| {
            r.duration_ms > 30000
                || r.position > 64
                || r.tokens > 1_000_000
                || r.summary.len() > 8192
                || !(1..=86400).contains(&r.ttl_seconds)
        }) {
            return Err(Diagnostic("invalid_reasoning_fixture"));
        }
        if let Some(g) = &self.gemini
            && (g.alternatives.len() > 7
                || (g.blocked
                    && (g.function.is_some() || g.summary.is_some() || !g.alternatives.is_empty()))
                || g.function
                    .as_ref()
                    .is_some_and(|f| f.name.is_empty() || f.name.len() > 64 || !f.args.is_object()))
        {
            return Err(Diagnostic("invalid_gemini_fixture"));
        }
        if let Some(opts) = &self.anthropic {
            let bad = Diagnostic("invalid_messages_fixture");
            if opts.additional_blocks.len() > 64
                || matches!(opts.stop_reason, Some(Stop::StopSequence))
                    != opts.stop_sequence.is_some()
                || opts.stop_sequence.as_ref().is_some_and(String::is_empty)
            {
                return Err(bad);
            }
            let mut ids = std::collections::BTreeSet::new();
            let mut hosted = std::collections::BTreeSet::new();
            let mut client = false;
            for b in &opts.additional_blocks {
                match b {
                    Block::Text { .. } => {}
                    Block::ToolUse { id, name, input }
                    | Block::ServerToolUse { id, name, input } => {
                        if id.is_empty() || !ids.insert(id) || name.is_empty() || !input.is_object()
                        {
                            return Err(bad);
                        }
                        if matches!(b, Block::ServerToolUse { .. }) {
                            if name != "web_search" {
                                return Err(bad);
                            }
                            hosted.insert(id);
                        } else {
                            client = true
                        }
                    }
                    Block::WebSearchToolResult {
                        tool_use_id,
                        content,
                    } => {
                        if !hosted.remove(tool_use_id)
                            || (!content.is_array() && !content.is_object())
                        {
                            return Err(bad);
                        }
                    }
                }
            }
            if !hosted.is_empty() && !matches!(opts.stop_reason, Some(Stop::PauseTurn)) {
                return Err(bad);
            }
            if opts.fault == Some(BlockFault::PartialInput) && ids.is_empty() {
                return Err(bad);
            }
            if matches!(opts.stop_reason, Some(Stop::ToolUse)) && !client {
                return Err(bad);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Gemini {
    pub blocked: bool,
    pub alternatives: Vec<String>,
    pub function: Option<Call>,
    pub summary: Option<String>,
    pub input_tokens: Option<u32>,
    pub cache_tokens: u32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub name: String,
    pub args: Value,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    #[default]
    Summary,
    Redacted,
    Omitted,
    Only,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Echo {
    #[default]
    Repeat,
    Once,
    Missing,
    Stale,
    Mismatched,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Reasoning {
    pub summary: String,
    pub visibility: Visibility,
    pub echo: Echo,
    pub tokens: u32,
    pub duration_ms: u32,
    pub ttl_seconds: u32,
    pub position: usize,
}
impl Default for Reasoning {
    fn default() -> Self {
        Self {
            summary: String::new(),
            visibility: Visibility::Summary,
            echo: Echo::Repeat,
            tokens: 0,
            duration_ms: 0,
            ttl_seconds: 900,
            position: 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub name: String,
    pub arguments: Value,
    pub fragments: Option<Vec<String>>,
    #[serde(default)]
    pub invalid_json: bool,
}
impl Proposal {
    fn validate(&self) -> Result<()> {
        let bad = Diagnostic("invalid_call");
        if !(1..=64).contains(&self.name.len())
            || !self
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || !self.arguments.is_object()
            || self.arguments.to_string().len() > 16384
        {
            return Err(bad);
        }
        if let Some(parts) = &self.fragments {
            if !(1..=64).contains(&parts.len()) {
                return Err(bad);
            }
            let bytes = parts.concat();
            if bytes.len() > 16384 {
                return Err(bad);
            }
            let val = crate::decode(bytes.as_bytes(), crate::Format::Json);
            if self.invalid_json && val.is_ok()
                || !self.invalid_json && val.ok().as_ref() != Some(&self.arguments)
            {
                return Err(bad);
            }
        } else if self.invalid_json {
            return Err(bad);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    #[default]
    Exact,
    Generate,
    Invalid,
    Incomplete,
    Refusal,
    Filtered,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Accounting {
    #[default]
    Fixed,
    Estimate,
    Omit,
    Fault,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub mode: OutputMode,
    pub alternatives: Vec<String>,
    pub logprob: Option<f64>,
    pub citation: Option<String>,
    pub accounting: Accounting,
    pub cached: u32,
    pub reasoning: u32,
    pub audio_input: u32,
    pub audio_output: u32,
    pub faulty_total: Option<u32>,
}
impl Output {
    pub fn validate(&self) -> Result<()> {
        if self.alternatives.len() > 7
            || self.logprob.is_some_and(|v| !(-100.0..=0.0).contains(&v))
            || self.citation.as_ref().is_some_and(|url| {
                !url.starts_with("https://")
                    || url.contains(['@', '?', '#'])
                    || url.len() > 512
                    || url.chars().any(|c| c.is_control())
            })
            || (self.accounting == Accounting::Fault) != self.faulty_total.is_some()
        {
            return Err(Diagnostic("invalid_output"));
        }
        Ok(())
    }
}
