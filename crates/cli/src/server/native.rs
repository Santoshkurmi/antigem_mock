//! Shared admission, diagnostics and backpressure for provider-native events.
use super::transport;
use super::{
    State,
    auth::{Grant, Provider},
    catalog::{Lifecycle, Modality},
    discovery,
    inspect::Inspector,
    routes::{Reply, json_reply},
    scenario,
};
use hyper::body::Bytes;
use mock_core::schedule::{Kind, Schedule};
use mock_core::{
    input::{Mode, Profile, Turn},
    rules::{Finish, ResponsePlan, Usage},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Clone, Copy, Debug)]
pub struct Error(pub u16, pub &'static str);
pub type Result<T> = std::result::Result<T, Error>;
pub const INVALID: Error = Error(400, "invalid_input");
pub const UNSUPPORTED: Error = Error(400, "unsupported_operation");
impl Error {
    pub fn reply(self, p: Provider) -> Reply {
        json_reply(self.0, discovery::problem(p, self.0, self.1))
    }
}

pub struct Request<'a> {
    pub state: &'a State,
    pub grant: &'a Grant,
    pub provider: Provider,
    pub route: &'static str,
    pub body: &'a [u8],
}
impl Request<'_> {
    pub fn parse(&self) -> Result<Value> {
        mock_core::decode(self.body, mock_core::Format::Json).map_err(|e| Error(400, e.0))
    }
    pub fn normalize(&self, native: Value, projection: Value) -> Result<Turn> {
        let catalog = self
            .grant
            .pinned
            .clone()
            .unwrap_or_else(|| self.state.registry.lock().unwrap().current.clone());
        let model = catalog
            .resolve(self.provider, projection["model"].as_str().ok_or(INVALID)?)
            .filter(|m| m.lifecycle != Lifecycle::Retired && self.grant.allows(&m.id))
            .ok_or(Error(404, "model_not_found"))?;
        let mut turn = Turn::chat(
            projection,
            Profile {
                images: model.modalities.contains(&Modality::Image),
                tools: model.tools,
                reasoning: model.thinking,
                stream: model.stream,
                max_output: model.output,
                temperature_milli: model.temperature_milli,
            },
            Mode::Strict,
        )
        .map_err(|e| Error(400, e.code))?;
        if turn.stream && self.state.no_stream {
            return Err(Error(400, "stream_disabled"));
        }
        turn.native = native;
        super::output::check_context(&turn, model.context)?;
        Ok(turn)
    }
    pub fn plan(&self, turn: &Turn, provider: &str) -> std::result::Result<Answer, Box<Reply>> {
        let schema =
            super::output::requested(turn).map_err(|e| Box::new(e.reply(self.provider)))?;
        let mut decision = scenario::choose_for(provider, turn, self.grant, self.state, true)
            .ok_or_else(|| Error(409, "scenario_missing").reply(self.provider))?;
        let mut log = json!({"route":self.route,"method":"POST","key_id":self.grant.id,"request_bytes":self.body.len(),
            "fields":turn.metadata(),"decision":decision,"delivery":"pending","status":200});
        let (parts, finish, usage) = match decision.plan.take() {
            Some(ResponsePlan::Message {
                parts,
                finish,
                usage,
            }) if turn.stream || !matches!(finish, Finish::Interrupted) => (parts, finish, usage),
            other => {
                let (err, retry) = match other {
                    Some(ResponsePlan::Error(e)) => {
                        (Error(e.status, "scripted_error"), e.retry_after_seconds)
                    }
                    Some(_) => (Error(400, "interruption_requires_stream"), None),
                    None => (Error(409, decision.reason.unwrap_or("no_match")), None),
                };
                log["status"] = err.0.into();
                log["delivery"] = "rejected".into();
                self.state.inspector.lock().unwrap().remember(log);
                let mut reply = err.reply(self.provider);
                if let Some(retry) = retry {
                    reply.headers_mut().insert("retry-after", retry.into());
                }
                return Err(Box::new(reply));
            }
        };
        let inspector = self.state.inspector.clone();
        let id = inspector.lock().unwrap().remember(log);
        let mut answer = Answer {
            generator: decision.generator,
            calls: vec![],
            wire: decision.wire.clone(),
            parts,
            finish,
            usage,
            observation: Trace {
                staged: self.state.stage.as_ref().map(|s| s.effects.clone()),
                incident: self.grant.incident.clone(),
                clock: self.state.clock.clone(),
                id,
                schedule: decision.wire.schedule,
                hooks: vec![],
                calls_pending: vec![],
                offered: self.state.metrics.offered.clone(),
                inspector,
                start: Instant::now(),
                sent: 0,
                finished: false,
            },
        };
        if let Err(e) = super::output::prepare(
            turn,
            &answer.wire.output,
            schema.as_ref(),
            &mut answer.parts,
            &mut answer.usage,
            &mut answer.finish,
        ) {
            answer.observation.reject(e.0);
            return Err(Box::new(e.reply(self.provider)));
        }
        answer.calls = match self.calls(turn, &answer.wire, &mut answer.observation) {
            Ok(calls) => calls,
            Err(e) => {
                answer.observation.reject(e.0);
                return Err(Box::new(self.tool_error(turn, e)));
            }
        };
        Ok(answer)
    }
}
pub struct Answer {
    pub generator: Option<Arc<mock_core::generation::Program>>,
    pub calls: Vec<super::tools::Call>,
    pub wire: mock_core::dialects::Wire,
    pub parts: Vec<String>,
    pub usage: Option<Usage>,
    pub finish: Finish,
    pub observation: Trace,
}

pub struct Trace {
    staged: Option<super::manual::Effects>,
    pub(super) incident: Option<Arc<super::faults::Incident>>,
    pub(super) clock: super::clock::Clock,
    pub id: u64,
    pub(super) schedule: Schedule,
    pub(super) hooks: Vec<Commit>,
    pub(super) calls_pending: Vec<Commit>,
    pub(super) offered: Arc<std::sync::atomic::AtomicU64>,
    inspector: Arc<Mutex<Inspector>>,
    start: Instant,
    pub(super) sent: u64,
    finished: bool,
}
impl Trace {
    pub fn new(id: u64, state: &State, start: Instant, schedule: Schedule) -> Self {
        Self {
            staged: state.stage.as_ref().map(|s| s.effects.clone()),
            incident: None,
            clock: state.clock.clone(),
            id,
            start,
            schedule,
            hooks: vec![],
            calls_pending: vec![],
            offered: state.metrics.offered.clone(),
            inspector: state.inspector.clone(),
            sent: 0,
            finished: false,
        }
    }
    pub(super) fn timeline(&self, data: Value) {
        self.inspector
            .lock()
            .unwrap()
            .note(self.id, "timeline", data)
    }
    pub(super) fn progress(&self, data: Value) {
        self.inspector.lock().unwrap().progress(self.id, data);
    }
    pub(super) fn reject(&mut self, status: u16) {
        self.inspector.lock().unwrap().status(self.id, status);
        self.mark("rejected")
    }
    pub(super) fn commit(&self, action: Commit) {
        if let Some(s) = &self.staged {
            s.lock().unwrap().push(action)
        } else {
            action()
        }
    }
    pub(super) fn mark(&mut self, status: &str) {
        if matches!(status, "completed" | "incomplete" | "requires_action") {
            for action in std::mem::take(&mut self.hooks) {
                self.commit(action)
            }
        }
        if matches!(status, "completed" | "requires_action") {
            for record in std::mem::take(&mut self.calls_pending) {
                self.commit(record)
            }
        }
        self.finished = true;
        self.inspector.lock().unwrap().delivery(
            self.id,
            status,
            self.sent,
            self.start.elapsed().as_millis() as u64,
        )
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        if !self.finished {
            self.mark("canceled")
        }
    }
}

pub struct Events {
    records: Vec<(Kind, Bytes)>,
    bytes: usize,
    overflow: bool,
    deadline: Option<Instant>,
}
impl Events {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            bytes: 0,
            overflow: false,
            deadline: None,
        }
    }
    pub fn deadline(&mut self, d: Instant) {
        self.deadline = Some(d)
    }
    pub fn push(&mut self, bytes: Bytes) {
        self.named(Kind::Other, bytes)
    }
    pub fn named(&mut self, kind: Kind, bytes: Bytes) {
        if self.overflow {
            return;
        }
        self.bytes += bytes.len();
        if self.bytes > 8 * 1024 * 1024 || self.records.len() >= 2048 {
            self.overflow = true;
            return;
        }
        self.records.push((kind, bytes))
    }
    pub fn sse(&mut self, kind: &str, mut data: Value, sequence: bool) {
        if sequence {
            data["sequence_number"] = self.records.len().into();
        }
        data["type"] = kind.into();
        let label = match kind {
            "response.created" | "message_start" => Kind::Start,
            "response.output_text.delta" => Kind::Text,
            "response.reasoning_summary_text.delta" => Kind::Thought,
            "content_block_delta" => match data["delta"]["type"].as_str() {
                Some("text_delta") => Kind::Text,
                Some("input_json_delta") => Kind::Arguments,
                Some("thinking_delta") => Kind::Thought,
                _ => Kind::Other,
            },
            "response.function_call_arguments.delta" => Kind::Arguments,
            "message_delta" => Kind::Usage,
            "response.completed" | "response.failed" | "response.incomplete" | "message_stop" => {
                Kind::End
            }
            "response.output_text.done" => Kind::Stop,
            _ => Kind::Other,
        };
        self.named(
            label,
            Bytes::from(format!("event: {kind}\ndata: {data}\n\n")),
        )
    }
    pub fn reply(
        self,
        mut trace: Trace,
        outcome: &'static str,
        mime: &'static str,
        commit: Option<Commit>,
    ) -> Reply {
        if self.overflow || self.records.is_empty() {
            trace.mark("rejected");
            return super::routes::error(413, "event_limit");
        }
        transport::response(self.records, self.deadline, trace, outcome, mime, commit)
    }
}
pub type Commit = Box<dyn FnOnce() + Send + Sync>;
pub fn plain(mut trace: Trace, value: Value, outcome: &str, commit: Option<Commit>) -> Reply {
    let mut reply = json_reply(200, value);
    reply
        .headers_mut()
        .insert("x-mock-request-id", trace.id.into());
    if let Some(commit) = commit {
        trace.commit(commit)
    }
    trace.mark(outcome);
    reply
}
