//! Bounded duplex turns. Provider time determines delivery. Audio represents
//! only a numbered 20 ms PCM marker, never the submitted samples.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Profile {
    Realtime,
    Live,
    Bidi,
    Interactions,
    Bedrock,
}
use Profile::*;
#[derive(Clone, Copy)]
enum Output {
    Audio(u8),
    Text,
    Transcript,
    Tool,
    End,
}
pub(super) struct Session {
    pub id: String,
    pub key: u64,
    pub profile: Profile,
    pub connected: bool,
    pub closed: bool,
    pub expires: u64,
    pub disabled: Arc<Notify>,
    policy: Policy,
    ready: bool,
    prompt: bool,
    recording: bool,
    vad: bool,
    staged: bool,
    bytes: usize,
    turns: u32,
    packets: VecDeque<(u64, Output)>,
    messages: u32,
    seen: BTreeMap<String, [u8; 32]>,
    inflight: VecDeque<u32>,
    sent: u32,
    interrupted: u32,
    lost: u32,
    tool: bool,
    played: u32,
}
const BUSY: Diagnostic = Diagnostic("turn_active");
const INVALID: Diagnostic = Diagnostic("invalid_turn");
fn pcm(v: &Value) -> Result<usize> {
    let bytes = STANDARD.decode(v.as_str().ok_or(BAD)?).map_err(|_| BAD)?;
    if bytes.is_empty() || bytes.len() > 8192 || !bytes.len().is_multiple_of(2) {
        return Err(BAD);
    }
    Ok(bytes.len())
}
fn marker(i: u8) -> String {
    let mut samples = [0u8; 960];
    samples[0] = i + 1;
    STANDARD.encode(samples)
}
impl Session {
    pub fn new(id: String, key: u64, profile: Profile, now: u64, policy: Policy) -> Self {
        Self {
            id,
            key,
            profile,
            connected: true,
            closed: false,
            expires: now + policy.ttl_ms,
            disabled: Arc::default(),
            policy,
            ready: profile == Realtime,
            prompt: false,
            recording: false,
            vad: true,
            staged: false,
            bytes: 0,
            turns: 0,
            packets: VecDeque::new(),
            messages: 0,
            seen: BTreeMap::new(),
            inflight: VecDeque::new(),
            sent: 0,
            interrupted: 0,
            lost: 0,
            tool: false,
            played: 0,
        }
    }
    pub fn view(&self) -> Value {
        json!({"id":self.id,"profile":self.profile,"key_id":self.key,"expires_ms":self.expires,
            "connected":self.connected,"closed":self.closed,"buffered_bytes":self.bytes,"turns":self.turns,
            "queue":self.packets.len(),"send_window":self.inflight.len(),"packets":self.sent,
            "interrupted":self.interrupted,"lost":self.lost,"played_ms":self.played})
    }
    pub fn due(&self) -> u64 {
        if self.policy.window > 0 && self.inflight.len() >= self.policy.window {
            return self.expires;
        }
        self.packets
            .front()
            .map_or(self.expires, |x| x.0.min(self.expires))
    }
    fn rate(&self) -> u32 {
        if matches!(self.profile, Realtime | Live) {
            24000
        } else {
            16000
        }
    }
    fn config(&self) -> Value {
        json!({"id":self.id,"model":match self.profile{
            Realtime=>"gpt-realtime",Live=>"gpt-live",Bidi=>"gemini-4-live",Interactions=>"gemini-live-1",Bedrock=>"amazon.nova-sonic-v1:0"},
            "audio":{"input":{"format":{"type":"audio/pcm","rate":self.rate()},"turn_detection":if self.vad{json!({"type":"server_vad"})}else{Value::Null}},"output":{"format":{"type":"audio/pcm","rate":24000}}}})
    }
    pub fn greeting(&self, resume: bool) -> Option<Value> {
        if resume {
            return Some(
                json!({"type":"mock.resumed","session":self.config(),"turn":self.turns,"last_sequence":self.sent}),
            );
        }
        (self.profile == Realtime)
            .then(|| json!({"type":"session.created","session":self.config()}))
    }
    fn setup(&mut self, v: &Value) -> Result<Vec<Value>> {
        let result = match self.profile {
            Live if v["type"] == "session.start"
                && v["session"]["model"] == "gpt-live"
                && v["session"]["audio"]["input"]["format"]
                    == json!({"type":"audio/pcm","rate":24000}) =>
            {
                json!({"type":"session.started","session":self.config()})
            }
            Bidi if v["setup"]["model"] == "models/gemini-4-live" => {
                json!({"setupComplete":{},"mock":self.config()})
            }
            Interactions
                if v["event_type"] == "interaction.start" && v["model"] == "gemini-live-1" =>
            {
                json!({"event_type":"interaction.started","interaction":{"id":self.id},"mock":self.config()})
            }
            Bedrock if v["event"]["sessionStart"].is_object() => {
                json!({"event":{"sessionStart":{"sessionId":self.id}},"mock":self.config()})
            }
            _ => return Err(Diagnostic("negotiation_required")),
        };
        self.ready = true;
        Ok(vec![result])
    }
    fn append(&mut self, data: &Value) -> Result<Vec<Value>> {
        let len = pcm(data)?;
        if self.bytes + len > 32768 {
            return Err(Diagnostic("audio_limit"));
        }
        if self.staged || !self.packets.is_empty() {
            return Err(BUSY);
        }
        let mut ack = vec![];
        if self.bytes == 0 && self.profile == Realtime && self.vad {
            ack.push(json!({"type":"input_audio_buffer.speech_started","audio_start_ms":0,"item_id":format!("item-{}",self.turns+1)}))
        }
        self.bytes += len;
        ack.push(json!({"type":"mock.input.ack","bytes":self.bytes,"rate":self.rate()}));
        Ok(ack)
    }
    fn commit(&mut self, now: u64) -> Result<Vec<Value>> {
        if self.bytes == 0 || self.staged {
            return Err(INVALID);
        }
        let end = self.bytes as u64 * 1000 / (2 * self.rate() as u64);
        self.bytes = 0;
        self.staged = true;
        if self.profile == Realtime {
            let item = format!("item-{}", self.turns + 1);
            let mut rows = vec![];
            if self.vad {
                rows.push(json!({"type":"input_audio_buffer.speech_stopped","item_id":item,"audio_end_ms":end}));
            }
            rows.push(json!({"type":"input_audio_buffer.committed","item_id":item}));
            return Ok(rows);
        }
        self.play(now)
    }
    fn play(&mut self, now: u64) -> Result<Vec<Value>> {
        if !self.staged || !self.packets.is_empty() {
            return Err(INVALID);
        }
        if self.turns >= 32 {
            return Err(Diagnostic("turn_limit"));
        }
        self.turns += 1;
        self.staged = false;
        self.played = 0;
        self.tool = false;
        let jitter = self.policy.jitter_ms;
        let order = if self.policy.reorder {
            [1, 0, 2, 3]
        } else {
            [0, 1, 2, 3]
        };
        for (i, frame) in order.into_iter().enumerate() {
            if self.policy.drop_frame == Some(frame) {
                self.lost += 1;
                continue;
            }
            self.packets.push_back((
                now + 20 * (i as u64 + 1) + if i % 2 == 0 { jitter } else { 0 },
                Output::Audio(frame),
            ))
        }
        self.packets.extend([
            (now + 20, Output::Transcript),
            (now + 30, Output::Text),
            (now + 35, Output::Tool),
            (now + 100, Output::End),
        ]);
        self.packets.make_contiguous().sort_by_key(|p| p.0);
        let start = match self.profile {
            Realtime | Live => {
                json!({"type":"response.created","response":{"id":format!("response-{}",self.turns),"status":"in_progress"}})
            }
            Bidi => json!({"serverContent":{"turnComplete":false}}),
            Interactions => {
                json!({"event_type":"interaction.status_update","status":"in_progress"})
            }
            Bedrock => json!({"event":{"completionStart":{"completionId":self.turns.to_string()}}}),
        };
        Ok(vec![start])
    }
    fn interrupt(&mut self) -> Result<Vec<Value>> {
        if self.packets.is_empty() {
            return Err(INVALID);
        }
        self.packets.clear();
        self.inflight.clear();
        self.interrupted += 1;
        self.tool = false;
        Ok(vec![match self.profile {
            Realtime | Live => {
                json!({"type":"response.done","response":{"id":format!("response-{}",self.turns),"status":"cancelled"}})
            }
            Bidi => json!({"serverContent":{"interrupted":true}}),
            Interactions => json!({"event_type":"output.interrupted"}),
            Bedrock => json!({"event":{"completionEnd":{"stopReason":"INTERRUPTED"}}}),
        }])
    }
    fn action(&mut self, v: &Value, now: u64) -> Result<Vec<Value>> {
        if !self.ready {
            return self.setup(v);
        }
        if v["type"] == "mock.ack" {
            let id = v["sequence"].as_u64().ok_or(BAD)?;
            if !self.inflight.front().is_some_and(|n| u64::from(*n) == id) {
                return Err(INVALID);
            }
            self.inflight.pop_front();
            return Ok(vec![]);
        }
        let call = format!("call-{}", self.turns);
        match self.profile {
            Realtime | Live => {
                let live = self.profile == Live;
                match v["type"].as_str() {
                    Some("session.update") => {
                        if !self.packets.is_empty() {
                            return Err(BUSY);
                        }
                        if !v["session"].is_object()
                            || v["session"]["audio"]["input"]["format"]
                                != json!({"type":"audio/pcm","rate":24000})
                        {
                            return Err(BAD);
                        }
                        if self.bytes != 0 || self.staged {
                            return Err(BUSY);
                        }
                        if let Some(option) = v["session"]["audio"]["input"].get("turn_detection") {
                            self.vad = if option.is_null() {
                                false
                            } else if option == &json!({"type":"server_vad"}) {
                                true
                            } else {
                                return Err(BAD);
                            };
                        }
                        Ok(vec![
                            json!({"type":"session.updated","session":self.config()}),
                        ])
                    }
                    Some("input_audio_buffer.append") if !live => self.append(&v["audio"]),
                    Some("session.input_audio.append") if live => self.append(&v["audio"]),
                    Some("input_audio_buffer.commit") if !live => self.commit(now),
                    Some("input_audio_buffer.clear") if !live => {
                        self.bytes = 0;
                        self.staged = false;
                        Ok(vec![json!({"type":"input_audio_buffer.cleared"})])
                    }
                    Some("response.create") if live => self.commit(now),
                    Some("response.create") => self.play(now),
                    Some("response.cancel") => self.interrupt(),
                    Some("conversation.item.create")
                        if !live
                            && self.tool
                            && v["item"]["type"] == "function_call_output"
                            && v["item"]["call_id"] == call
                            && v["item"]["output"] == "interrupt" =>
                    {
                        self.interrupt()
                    }
                    Some("conversation.item.truncate")
                        if !live
                            && self.turns > 0
                            && v["item_id"] == format!("item-{}", self.turns)
                            && v["content_index"] == 0 =>
                    {
                        let end = v["audio_end_ms"]
                            .as_u64()
                            .filter(|n| *n <= u64::from(self.played))
                            .ok_or(INVALID)?;
                        self.played = end as u32;
                        Ok(vec![
                            json!({"type":"conversation.item.truncated","item_id":v["item_id"],"content_index":0,"audio_end_ms":end}),
                        ])
                    }
                    Some("session.close") if live => {
                        self.closed = true;
                        Ok(vec![json!({"type":"session.closed"})])
                    }
                    _ => Err(BAD),
                }
            }
            Bidi => {
                if let Some(data) = v["realtimeInput"].get("audio") {
                    if data["mimeType"] != "audio/pcm;rate=16000" {
                        return Err(BAD);
                    }
                    self.append(&data["data"])
                } else if v["realtimeInput"]["audioStreamEnd"] == true
                    || v["realtimeInput"]["activityEnd"].is_object()
                {
                    self.commit(now)
                } else if v["realtimeInput"]["activityStart"].is_object() {
                    if self.packets.is_empty() {
                        Ok(vec![json!({"type":"mock.vad.start"})])
                    } else {
                        self.interrupt()
                    }
                } else if self.tool && v["toolResponse"]["functionResponses"][0]["id"] == call {
                    self.interrupt()
                } else {
                    Err(BAD)
                }
            }
            Interactions => match v["event_type"].as_str() {
                Some("input.audio.append") => self.append(&v["data"]),
                Some("input.audio.stop") => self.commit(now),
                Some("input.interrupt") => self.interrupt(),
                Some("interaction.update") if v["model"] == "gemini-live-1" => Ok(vec![
                    json!({"event_type":"interaction.updated","id":self.id}),
                ]),
                Some("function_result") if self.tool && v["call_id"] == call => self.interrupt(),
                _ => Err(BAD),
            },
            Bedrock => {
                let e = &v["event"];
                if !e.as_object().is_some_and(|m| m.len() == 1) {
                    return Err(BAD);
                }
                if e["promptStart"]["promptName"] == "demo" && !self.prompt {
                    self.prompt = true;
                    return Ok(vec![]);
                }
                if !self.prompt {
                    return Err(INVALID);
                }
                if e["contentStart"]["type"] == "AUDIO"
                    && e["contentStart"]["promptName"] == "demo"
                    && e["contentStart"]["contentName"] == "voice"
                    && !self.recording
                {
                    self.recording = true;
                    return Ok(vec![]);
                }
                if self.recording
                    && e["audioInput"]["contentName"] == "voice"
                    && e["audioInput"]["promptName"] == "demo"
                {
                    return self.append(&e["audioInput"]["content"]);
                }
                if self.recording
                    && e["contentEnd"]["contentName"] == "voice"
                    && e["contentEnd"]["promptName"] == "demo"
                {
                    let result = self.commit(now)?;
                    self.recording = false;
                    return Ok(result);
                }
                if self.tool && e["toolResult"]["toolUseId"] == call {
                    return self.interrupt();
                }
                if e["sessionEnd"].is_object() {
                    self.closed = true;
                    return Ok(vec![]);
                }
                Err(BAD)
            }
        }
    }
    pub fn receive(&mut self, v: Value, now: u64) -> Result<Vec<Value>> {
        self.messages += 1;
        if self.messages > 256 {
            self.closed = true;
            return Err(Diagnostic("event_limit"));
        }
        let id = v
            .get("event_id")
            .map(|x| {
                x.as_str()
                    .filter(|v| mock_core::session::name(v))
                    .ok_or(BAD)
            })
            .transpose()?;
        let hash = Sha256::digest(v.to_string()).into();
        if let Some(id) = id
            && let Some(old) = self.seen.get(id)
        {
            if old != &hash {
                return Err(Diagnostic("event_conflict"));
            }
            return Ok(vec![json!({"type":"mock.duplicate","turn":self.turns})]);
        }
        let out = self.action(&v, now)?;
        if let Some(id) = id {
            self.seen.insert(id.to_owned(), hash);
        }
        Ok(out)
    }
    pub fn emit(&mut self, now: u64) -> Option<Value> {
        let (at, kind) = self.packets.pop_front()?;
        self.sent += 1;
        if self.policy.window > 0 {
            self.inflight.push_back(self.sent)
        }
        if matches!(kind, Output::Tool) {
            self.tool = true
        }
        if matches!(kind, Output::End) {
            self.tool = false
        }
        let call = format!("call-{}", self.turns);
        let mut out = match self.profile {
            Realtime | Live => {
                let live = self.profile == Live;
                match kind {
                    Output::Audio(i) => {
                        json!({"type":if live{"session.output_audio.delta"}else{"response.output_audio.delta"},
                        "delta":marker(i),"response_id":format!("response-{}",self.turns),"item_id":format!("item-{}",self.turns),"output_index":0,"content_index":0})
                    }
                    Output::Text => json!({"type":"response.output_text.delta","delta":"fixture"}),
                    Output::Transcript => {
                        json!({"type":if live{"session.output_transcript.delta"}else{"response.output_audio_transcript.delta"},"delta":"marker"})
                    }
                    Output::Tool => {
                        json!({"type":"response.function_call_arguments.done","call_id":call,"name":"pause","arguments":"{}"})
                    }
                    Output::End => {
                        json!({"type":"response.done","response":{"id":format!("response-{}",self.turns),"status":"completed"}})
                    }
                }
            }
            Bidi => match kind {
                Output::Audio(i) => {
                    json!({"serverContent":{"modelTurn":{"parts":[{"inlineData":{"mimeType":"audio/pcm;rate=24000","data":marker(i)}}]}}})
                }
                Output::Text => {
                    json!({"serverContent":{"modelTurn":{"parts":[{"text":"fixture"}]}}})
                }
                Output::Transcript => {
                    json!({"serverContent":{"outputTranscription":{"text":"marker"}}})
                }
                Output::Tool => {
                    json!({"toolCall":{"functionCalls":[{"name":"pause","args":{},"id":call}]}})
                }
                Output::End => json!({"serverContent":{"turnComplete":true}}),
            },
            Interactions => match kind {
                Output::Audio(i) => json!({"event_type":"output.audio.append","data":marker(i)}),
                Output::Text => json!({"event_type":"output.text.delta","text":"fixture"}),
                Output::Transcript => {
                    json!({"event_type":"output.audio_transcript.delta","text":"marker"})
                }
                Output::Tool => {
                    json!({"event_type":"function_call","id":call,"name":"pause","arguments":{}})
                }
                Output::End => json!({"event_type":"interaction.status_update","status":"idle"}),
            },
            Bedrock => match kind {
                Output::Audio(i) => json!({"event":{"audioOutput":{"content":marker(i)}}}),
                Output::Text => json!({"event":{"textOutput":{"content":"fixture"}}}),
                Output::Transcript => {
                    json!({"event":{"textOutput":{"content":"marker","role":"USER"}}})
                }
                Output::Tool => {
                    json!({"event":{"toolUse":{"toolUseId":call,"toolName":"pause","content":"{}"}}})
                }
                Output::End => json!({"event":{"completionEnd":{"stopReason":"END_TURN"}}}),
            },
        };
        let sample = if let Output::Audio(i) = kind {
            self.played += 20;
            Some(i)
        } else {
            None
        };
        out["mock"] = json!({"sequence":self.sent,"turn":self.turns,"scheduled_ms":at,"sent_ms":now,"frame":sample});
        Some(out)
    }
}
