//! Exact application-byte preview for a bounded stream. Byte fragmentation
//! never changes the logical text unless an explicit fault cuts the prefix.
use crate::{
    Diagnostic, Result,
    schedule::{Kind, Schedule, Send},
    session::name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_stream");
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Valid,
    Fault,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Sse,
    Json,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub id: String,
    pub kind: Kind,
    pub bytes: String,
    pub marker: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stream {
    pub schema: String,
    pub family: String,
    pub transport: Transport,
    pub mode: Mode,
    pub records: Vec<Record>,
    pub schedule: Schedule,
    #[serde(default)]
    pub bookmarks: Vec<String>,
}
#[derive(Default, Serialize, Debug)]
pub struct Reconstruction {
    pub text: String,
    pub thought: String,
    pub arguments: BTreeMap<String, String>,
    pub usage: Option<Value>,
    pub errors: Vec<String>,
    pub terminal: bool,
}
fn packet(raw: &str) -> Option<Value> {
    let line = raw.lines().find_map(|s| s.strip_prefix("data: "))?;
    if line == "[DONE]" {
        return Some(json!("[DONE]"));
    }
    crate::decode(line.as_bytes(), crate::Format::Json).ok()
}
pub fn kind(raw: &str) -> Kind {
    let Some(v) = packet(raw) else {
        return Kind::Other;
    };
    match v["type"].as_str().or_else(|| v["event_type"].as_str()) {
        Some("message_start" | "response.created" | "interaction.created") => return Kind::Start,
        Some(
            "message_stop"
            | "response.completed"
            | "interaction.completed"
            | "response.failed"
            | "response.incomplete",
        ) => return Kind::End,
        Some("response.reasoning_summary_text.delta") => return Kind::Thought,
        Some("response.function_call_arguments.delta") => return Kind::Arguments,
        Some("response.output_text.delta" | "step.delta") => return Kind::Text,
        Some("response.output_text.done") => return Kind::Stop,
        Some("content_block_delta") => {
            return match v["delta"]["type"].as_str() {
                Some("thinking_delta") => Kind::Thought,
                Some("input_json_delta") => Kind::Arguments,
                Some("text_delta") => Kind::Text,
                _ => Kind::Other,
            };
        }
        _ => {}
    }
    if v == "[DONE]" {
        return Kind::End;
    }
    if !v["usage"].is_null() || !v["usageMetadata"].is_null() {
        return Kind::Usage;
    }
    let change = &v["choices"][0];
    let delta = &change["delta"];
    let part = &v["candidates"][0]["content"]["parts"][0];
    if delta["role"].is_string() {
        Kind::Start
    } else if !change["finish_reason"].is_null() {
        Kind::Stop
    } else if part["thought"] == true {
        Kind::Thought
    } else if delta["tool_calls"][0]["function"]["arguments"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
        || part["functionCall"].is_object()
    {
        Kind::Arguments
    } else if delta["content"].is_string() || part["text"].is_string() {
        Kind::Text
    } else {
        Kind::Other
    }
}

impl Reconstruction {
    fn accept(&mut self, raw: &str, transport: Transport) {
        if raw.starts_with(':') {
            return;
        }
        let data = if transport == Transport::Sse {
            packet(raw)
        } else {
            crate::decode(raw.as_bytes(), crate::Format::Json).ok()
        };
        let Some(value) = data else {
            self.errors.push("invalid_json".into());
            return;
        };
        let key = value["type"].as_str().unwrap_or("");
        if value == "[DONE]"
            || matches!(key, "message_stop" | "response.completed")
            || !value["usageMetadata"].is_null()
            || transport == Transport::Json
        {
            self.terminal = true
        }
        let delta = &value["choices"][0]["delta"];
        for v in [
            &delta["content"],
            &value["choices"][0]["message"]["content"],
            &value["delta"]["text"],
        ] {
            if let Some(text) = v.as_str() {
                self.text.push_str(text)
            }
        }
        if let Some(text) = value["delta"]["thinking"].as_str() {
            self.thought.push_str(text)
        }
        if let Some(text) = value["delta"].as_str() {
            match key {
                "response.output_text.delta" => self.text.push_str(text),
                "response.reasoning_summary_text.delta" => self.thought.push_str(text),
                "response.function_call_arguments.delta" => self
                    .arguments
                    .entry(value["item_id"].as_str().unwrap_or("0").into())
                    .or_default()
                    .push_str(text),
                _ => (),
            }
        }
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            if let Some(arg) = c["function"]["arguments"].as_str() {
                self.arguments
                    .entry(c["index"].to_string())
                    .or_default()
                    .push_str(arg)
            }
        }
        if let Some(text) = value["delta"]["partial_json"].as_str() {
            self.arguments
                .entry(value["index"].to_string())
                .or_default()
                .push_str(text)
        }
        for part in value["candidates"][0]["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(text) = part["text"].as_str() {
                if part["thought"] == true {
                    self.thought.push_str(text)
                } else {
                    self.text.push_str(text)
                }
            }
            if part["functionCall"].is_object() {
                self.arguments
                    .insert("0".into(), part["functionCall"]["args"].to_string());
            }
        }
        for v in [
            &value["usage"],
            &value["usageMetadata"],
            &value["response"]["usage"],
        ] {
            if !v.is_null() {
                self.usage = Some(v.clone())
            }
        }
        if !value["error"].is_null() {
            self.errors.push("provider_error".into())
        }
    }
}
#[derive(Serialize, Debug)]
pub struct Frame {
    pub id: String,
    pub source: Option<String>,
    pub lane: String,
    pub marker: Option<String>,
    pub at_ms: u64,
    pub start: usize,
    pub length: usize,
    pub buffered: usize,
    pub bytes: String,
    pub digest: String,
    pub pieces: usize,
    pub boundaries: Vec<usize>,
    pub hex_preview: String,
}
#[derive(Serialize, Debug)]
pub struct Simulation {
    pub frames: Vec<Frame>,
    pub result: Reconstruction,
    pub length: usize,
    pub digest: String,
    pub interrupted: bool,
}
impl Simulation {
    pub fn timeline(&self) -> Value {
        let events=self.frames.iter().map(|e|json!({
            "id":e.id,"actor":"server","kind":if e.lane=="fault"||e.lane=="cancel"{"fault"}else{"output"},
            "at_ms":e.at_ms,"bytes":e.bytes,"committed":e.length
        })).collect::<Vec<_>>();
        json!({"schema":"antigem.timeline/v1","id":"stream","profile":"http","profile_revision":1,
           "scenario_revision":1,"seed":0,"step_limit":512,"events":events})
    }
    pub fn difference(&self, other: &Self) -> Value {
        let index = |frames: &[Frame]| {
            frames
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    (
                        r.id.clone(),
                        (i, r.at_ms, r.digest.clone(), r.pieces, r.boundaries.clone()),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let a = index(&self.frames);
        let b = index(&other.frames);
        let changed = a
            .keys()
            .chain(b.keys())
            .filter(|id| a.get(*id) != b.get(*id))
            .collect::<BTreeSet<_>>();
        json!({"same_payload":self.digest==other.digest,"changed":changed})
    }
}
impl Stream {
    pub fn preview(&self) -> Result<Simulation> {
        let sse = self.transport == Transport::Sse;
        if self.schema != "antigem.stream/v1"
            || !name(&self.family)
            || self.records.is_empty()
            || self.records.len() > 256
            || self.records.iter().map(|r| r.bytes.len()).sum::<usize>() > 256 * 1024
        {
            return Err(BAD);
        }
        let altered = self.schedule.fault.is_some() || self.schedule.before_headers_close;
        if altered && self.mode != Mode::Fault {
            return Err(Diagnostic("fault_mode_required"));
        }
        if !sse && (altered || self.records.len() != 1 || self.schedule.heartbeat_ms != 0) {
            return Err(Diagnostic("unsupported_byte_edit"));
        }
        let mut seen = BTreeSet::new();
        let mut ended = false;
        let mut stopped = false;
        for r in &self.records {
            if !name(&r.id)
                || r.id.len() > 44
                || !seen.insert(&r.id)
                || r.marker.as_ref().is_some_and(|v| !name(v))
                || r.bytes.len() > 65536
            {
                return Err(BAD);
            }
            if sse {
                if !r.bytes.ends_with("\n\n")
                    || r.bytes[..r.bytes.len() - 2].contains("\n\n")
                    || packet(&r.bytes).is_none()
                {
                    return Err(BAD);
                }
                if self.mode == Mode::Valid
                    && (ended
                        || (stopped
                            && matches!(r.kind, Kind::Text | Kind::Thought | Kind::Arguments))
                        || kind(&r.bytes) != r.kind)
                {
                    return Err(Diagnostic("invalid_event_order"));
                }
                ended = r.kind == Kind::End;
                stopped |= r.kind == Kind::Stop;
            } else {
                crate::decode(r.bytes.as_bytes(), crate::Format::Json)?;
            }
        }
        if self.bookmarks.len() > 64 || self.bookmarks.iter().any(|s| !seen.contains(s)) {
            return Err(Diagnostic("missing_marker"));
        }
        let kinds = self.records.iter().map(|r| r.kind).collect::<Vec<_>>();
        let ticks = self.schedule.compile(&kinds, sse)?;
        if ticks.len() > 511 {
            return Err(Diagnostic("preview_event_limit"));
        }
        let mut frames = vec![];
        let mut length = 0;
        let mut digest = Sha256::new();
        let mut result = Reconstruction::default();
        let mut interrupted = self.schedule.before_headers_close;
        let mut counts = BTreeMap::new();
        let mut append = |id: String,
                          lane: String,
                          source: Option<String>,
                          marker: Option<String>,
                          at_ms: u64,
                          raw: &str,
                          n: usize| {
            let bytes = &raw.as_bytes()[..n];
            let mut bounds = vec![];
            let mut split = if self.schedule.split_utf8 {
                bytes
                    .iter()
                    .position(|b| *b >= 0xc2 && *b <= 0xf4)
                    .map(|i| i + 1)
            } else {
                None
            };
            let mut a = 0;
            let mut pieces = 0;
            while a < n {
                a = (a + self.schedule.slice_bytes).min(n);
                if let Some(x) = split
                    && x <= a
                {
                    a = x;
                    split = None
                }
                if bounds.len() < 32 {
                    bounds.push(a)
                }
                pieces += 1;
            }
            let hex_preview = bytes
                .iter()
                .take(64)
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            frames.push(Frame {
                id,
                lane,
                source,
                marker,
                at_ms,
                start: length,
                length: n,
                buffered: raw.len(),
                bytes: raw.into(),
                digest: format!("{:x}", Sha256::digest(bytes)),
                pieces,
                boundaries: bounds,
                hex_preview,
            });
            length += n;
            digest.update(bytes);
        };
        let headers = u64::from(self.schedule.headers_ms);
        append(
            "headers".into(),
            if interrupted { "cancel" } else { "headers" }.into(),
            None,
            None,
            headers,
            "",
            0,
        );
        if !interrupted {
            for (index, tick) in ticks.iter().enumerate() {
                let mut at = headers + tick.at_ms;
                let mut source = None;
                let mut mark = None;
                let mut stable = format!("tick_{index}");
                let (lane, bytes, cut) = match tick.action {
                    Send::Record(i) | Send::Cut(i, _) => {
                        let r = &self.records[i];
                        source = Some(r.id.clone());
                        mark = r.marker.clone();
                        let current = counts.entry(&r.id).or_insert(0);
                        *current += 1;
                        stable = format!("event_{}_{}", r.id, current);
                        let n = match tick.action {
                            Send::Cut(_, n) => {
                                if n >= r.bytes.len() {
                                    return Err(Diagnostic("invalid_cut"));
                                }
                                if n == 0 { r.bytes.len().div_ceil(2) } else { n }
                            }
                            _ => r.bytes.len(),
                        };
                        let lane = if n < r.bytes.len() {
                            "fault"
                        } else {
                            match r.kind {
                                Kind::Arguments => "calls",
                                Kind::Thought => "reasoning",
                                Kind::Usage => "usage",
                                Kind::Text => "text",
                                Kind::Stop | Kind::End => "stop",
                                _ => "events",
                            }
                        };
                        (lane, r.bytes.as_str(), n)
                    }
                    Send::Heartbeat => ("heartbeat", ": keepalive\n\n", ": keepalive\n\n".len()),
                    Send::InvalidJson => ("fault", "data: {bad}\n\n", "data: {bad}\n\n".len()),
                    Send::Unknown => {
                        let v = "event: mock.unknown\ndata: {\"type\":\"mock.unknown\"}\n\n";
                        ("fault", v, v.len())
                    }
                    Send::Malformed => return Err(Diagnostic("unsupported_byte_edit")),
                    Send::Abort => {
                        interrupted = true;
                        at += u64::from(self.schedule.interval_ms.clamp(5, 20));
                        ("cancel", "", 0)
                    }
                    Send::Close => ("close", "", 0),
                };
                if cut > 0 {
                    if cut < bytes.len() {
                        result.errors.push(format!("truncated_record_at_{cut}"))
                    } else {
                        result.accept(bytes, self.transport)
                    }
                }
                append(stable, lane.into(), source, mark, at, bytes, cut);
            }
        }
        if self.mode == Mode::Valid && sse && !result.terminal {
            return Err(Diagnostic("missing_terminal"));
        }
        if sse && !result.terminal && !interrupted {
            result.errors.push("missing_terminal".into())
        }
        Ok(Simulation {
            frames,
            result,
            length,
            digest: format!("{:x}", digest.finalize()),
            interrupted,
        })
    }
}
