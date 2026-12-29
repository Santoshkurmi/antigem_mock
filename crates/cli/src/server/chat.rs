//! One Chat Completions choice. Hyper polls one paced event at a time.
//! Dropping the HTTP body cancels production, including any pending sleep.
use super::{
    State,
    auth::{Grant, Provider},
    discovery,
    inspect::{self, Inspector},
    routes::{Reply, json_reply},
    scenario,
};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use mock_core::{
    input::Mode,
    rules::{Finish, ResponsePlan, Usage},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::time::Sleep;

fn problem(status: u16, code: &str) -> Reply {
    json_reply(status, discovery::problem(Provider::Openai, status, code))
}

struct Observation {
    id: u64,
    inspector: Arc<Mutex<Inspector>>,
    start: Instant,
    completed: bool,
    frames: u64,
}
impl Observation {
    fn mark(&mut self, delivery: &str) {
        self.inspector.lock().unwrap().delivery(
            self.id,
            delivery,
            self.frames,
            self.start.elapsed().as_millis() as u64,
        );
        self.completed = true;
    }
}
impl Drop for Observation {
    fn drop(&mut self) {
        if !self.completed {
            self.mark("canceled")
        }
    }
}

pub fn complete(parts: &Parts, body: &[u8], grant: &Grant, state: &State) -> Reply {
    let start = Instant::now();
    let catalog = grant
        .pinned
        .clone()
        .unwrap_or_else(|| state.registry.lock().unwrap().current.clone());
    let mut view = json!({"method":"POST","route":"openai.chat","revision":catalog.revision,"key_id":grant.id,
        "policy":"strict","request_bytes":body.len(),"delivery":"pending"});
    let mut selected = None;
    let mut failure = None;
    let mut stream = false;
    let mut model = String::new();
    let mut include_usage = false;
    if parts.uri.query().is_some() {
        failure = Some(problem(400, "invalid_query"))
    } else {
        match inspect::normalize(body, &catalog, Some(grant), Mode::Strict) {
            Err((s, e)) => {
                view["issue"] = json!(e);
                failure = Some(inspect::invalid(s, &e))
            }
            Ok(turn) => {
                view["fields"] = turn.metadata();
                stream = turn.stream;
                model = turn.model.clone();
                include_usage = turn.native["stream_options"]["include_usage"] == true;
                let unsupported = !turn.tools.is_empty()
                    || !turn.native["reasoning_effort"].is_null()
                    || turn.messages.iter().any(|m| {
                        m.result.is_some()
                            || m.parts
                                .iter()
                                .any(|p| !matches!(p, mock_core::input::Part::Text(_)))
                    });
                if unsupported {
                    failure = Some(problem(400, "unsupported_generation"))
                } else if stream && state.no_stream {
                    failure = Some(problem(400, "stream_disabled"))
                } else if let Some(mut decision) = scenario::choose(&turn, grant, state, true) {
                    selected = decision.plan.take();
                    if let Some(code) = decision.reason {
                        failure = Some(problem(409, code))
                    }
                    view["decision"] = json!(decision);
                } else {
                    failure = Some(problem(409, "scenario_missing"))
                }
            }
        }
    }
    if let Some(ResponsePlan::Error(e)) = &selected {
        let mut response = problem(e.status, &e.code);
        if let Some(seconds) = e.retry_after_seconds {
            response.headers_mut().insert("retry-after", seconds.into());
        }
        failure = Some(response)
    }
    if matches!(
        &selected,
        Some(ResponsePlan::Message {
            finish: Finish::Failed,
            ..
        })
    ) {
        failure = Some(problem(500, "scripted_failure"))
    }
    if !stream
        && matches!(
            &selected,
            Some(ResponsePlan::Message {
                finish: Finish::Interrupted,
                ..
            })
        )
    {
        failure = Some(problem(400, "interruption_requires_stream"))
    }
    view["status"] = failure.as_ref().map_or(200, |r| r.status().as_u16()).into();
    view["normalize_us"] = (start.elapsed().as_micros() as u64).into();
    let id = state.inspector.lock().unwrap().remember(view);
    let mut observation = Observation {
        id,
        inspector: state.inspector.clone(),
        start,
        frames: 0,
        completed: false,
    };
    let mut reply = if let Some(error) = failure {
        observation.mark("rejected");
        error
    } else if let Some(ResponsePlan::Message {
        parts,
        finish,
        usage,
    }) = selected
    {
        let data = Completion {
            id: format!("chatcmpl-mock-{id}"),
            model,
            parts: parts.into(),
            finish,
            usage,
            include_usage,
        };
        if stream {
            Response::builder()
                .status(200)
                .header("content-type", "text/event-stream")
                .header("cache-control", "no-store")
                .header("x-content-type-options", "nosniff")
                .body(Live::new(data, observation).boxed())
                .expect("fixed headers")
        } else {
            let reply = json_reply(200, data.plain());
            observation.mark("completed");
            reply
        }
    } else {
        observation.mark("rejected");
        problem(500, "missing_plan")
    };
    reply.headers_mut().insert("x-mock-request-id", id.into());
    reply
}

struct Completion {
    id: String,
    model: String,
    parts: VecDeque<String>,
    finish: Finish,
    usage: Option<Usage>,
    include_usage: bool,
}
impl Completion {
    fn usage(&self) -> Value {
        self.usage
            .map(|u| {
                json!({"prompt_tokens":u.input,"completion_tokens":u.output,
            "total_tokens":u64::from(u.input)+u64::from(u.output)})
            })
            .unwrap_or(Value::Null)
    }
    fn plain(&self) -> Value {
        let content: String = self.parts.iter().map(String::as_str).collect();
        let mut out = json!({"id":self.id,"object":"chat.completion","created":0,"model":self.model,
            "choices":[{"index":0,"message":{"role":"assistant","content":content},"finish_reason":self.finish}]});
        if self.usage.is_some() {
            out["usage"] = self.usage()
        }
        out
    }
    fn chunk(&self, delta: Value, finish: Option<Finish>) -> Bytes {
        let usage = delta.is_null();
        let choices = if usage {
            json!([])
        } else {
            json!([{"index":0,"delta":delta,"finish_reason":finish}])
        };
        let mut record = json!({"id":self.id,"object":"chat.completion.chunk","created":0,
            "model":self.model,"choices":choices});
        if self.include_usage {
            record["usage"] = if usage { self.usage() } else { Value::Null }
        }
        Bytes::from(format!("data: {record}\n\n"))
    }
}

enum Phase {
    Role,
    Text,
    Usage,
    Done,
    End,
}
struct Live {
    data: Completion,
    observation: Observation,
    phase: Phase,
    timer: Option<Pin<Box<Sleep>>>,
    split: Option<Bytes>,
}

impl Live {
    fn new(data: Completion, observation: Observation) -> Self {
        Self {
            data,
            observation,
            phase: Phase::Role,
            timer: None,
            split: None,
        }
    }
    fn next(&mut self) -> io::Result<Bytes> {
        let bytes = match self.phase {
            Phase::Role => {
                self.phase = Phase::Text;
                self.data
                    .chunk(json!({"role":"assistant","content":""}), None)
            }
            Phase::Text => {
                if let Some(text) = self.data.parts.pop_front() {
                    self.data.chunk(json!({"content":text}), None)
                } else if matches!(self.data.finish, Finish::Interrupted) {
                    self.phase = Phase::End;
                    self.observation.mark("interrupted");
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "scripted interruption",
                    ));
                } else {
                    self.phase = if self.data.include_usage && self.data.usage.is_some() {
                        Phase::Usage
                    } else {
                        Phase::Done
                    };
                    self.data.chunk(json!({}), Some(self.data.finish))
                }
            }
            Phase::Usage => {
                self.phase = Phase::Done;
                self.data.chunk(Value::Null, None)
            }
            Phase::Done => {
                self.phase = Phase::End;
                Bytes::from_static(b"data: [DONE]\n\n")
            }
            Phase::End => unreachable!(),
        };
        self.observation.frames += 1;
        if matches!(self.phase, Phase::End) {
            self.observation.mark("completed")
        } else {
            self.timer = Some(Box::pin(tokio::time::sleep(Duration::from_millis(20))))
        }
        Ok(bytes)
    }
}
impl Body for Live {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        if let Some(rest) = self.split.take() {
            return Poll::Ready(Some(Ok(Frame::data(rest))));
        }
        if matches!(self.phase, Phase::End) {
            return Poll::Ready(None);
        }
        if let Some(timer) = self.timer.as_mut() {
            std::task::ready!(timer.as_mut().poll(cx));
            self.timer = None;
        }
        let mut bytes = self.next()?;
        // Force an actual byte split without changing the logical SSE record.
        if let Some(at) = bytes.iter().position(|b| !b.is_ascii()) {
            self.split = Some(bytes.split_off(at + 1));
        }
        Poll::Ready(Some(Ok(Frame::data(bytes))))
    }
}
