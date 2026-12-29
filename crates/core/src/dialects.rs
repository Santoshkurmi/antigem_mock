//! Typed wire overrides on top of portable response actions.
use crate::{Diagnostic, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    #[serde(default)]
    pub schedule: crate::schedule::Schedule,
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
