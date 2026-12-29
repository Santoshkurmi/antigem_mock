//! A demand-driven HTTP body for generated content. A request holds a
//! generator cursor, one bounded piece and a timer, never the transcript.
use super::{
    State,
    auth::Grant,
    native::Trace,
    routes::{Reply, error, json_reply},
};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
};
use mock_core::{
    generation::{Cursor, Program},
    input::Turn,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    pin::Pin,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU8, Ordering},
    },
    task::{Context, Poll},
    time::{Duration, Instant},
};

pub const WIRE_CAP: u64 = 8 << 30;
struct Switch {
    cancel: Option<Arc<tokio::sync::Notify>>,
    mode: AtomicU8,
    progress: Mutex<Value>,
}
#[derive(Default)]
pub struct Active(BTreeMap<u64, Weak<Switch>>);
impl Active {
    pub fn list(&mut self) -> Value {
        self.0.retain(|_, handle| handle.strong_count() > 0);
        self.0
            .iter()
            .filter_map(|(id, w)| {
                w.upgrade().map(|handle| {
                    json!({
                        "id":id,"paused":handle.mode.load(Ordering::Acquire)==1,
                        "progress":*handle.progress.lock().unwrap()
                    })
                })
            })
            .collect::<Vec<_>>()
            .into()
    }
    pub fn command(&self, id: u64, command: &str) -> Reply {
        let Some(handle) = self.0.get(&id).and_then(Weak::upgrade) else {
            return error(404, "inactive_generator");
        };
        let mode = match command {
            "resume" => 0,
            "pause" => 1,
            "cancel" => 2,
            _ => return error(400, "invalid_command"),
        };
        if handle
            .mode
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |old| {
                (old != 2).then_some(mode)
            })
            .is_err()
        {
            return error(409, "already_canceled");
        }
        if mode == 2
            && let Some(c) = &handle.cancel
        {
            c.notify_one()
        }
        json_reply(200, json!({"id":id,"command":command}))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Chat,
    Ndjson,
    Messages,
    Gemini(bool),
}

pub fn serve(
    state: &State,
    grant: &Grant,
    program: Arc<Program>,
    turn: &Turn,
    mut trace: Trace,
    format: Format,
) -> Reply {
    let reject = |trace: &mut Trace, status, reason| {
        trace.reject(status);
        error(status, reason)
    };
    if state.no_stream && format == Format::Ndjson {
        return reject(&mut trace, 400, "stream_disabled");
    }
    if !turn.tools.is_empty()
        || turn.native.get("response_format").is_some()
        || turn.native.get("n").is_some()
    {
        return reject(&mut trace, 400, "unsupported_generator_option");
    }
    let limit = u64::from(turn.max_output) * 4;
    let cursor = match program.start(limit) {
        Ok(c) => c,
        Err(e) => return reject(&mut trace, 400, e.0),
    };
    let id = trace.id;
    let handle = Arc::new(Switch {
        cancel: grant.cancel.clone(),
        mode: AtomicU8::new(0),
        progress: Mutex::new(program.preview()),
    });
    let mut active = state.generators.lock().unwrap();
    active.0.retain(|_, v| v.strong_count() > 0);
    if active.0.len() >= program.limits.concurrent_streams {
        return reject(&mut trace, 429, "generator_capacity");
    }
    active.0.insert(id, Arc::downgrade(&handle));
    drop(active);
    let stream = turn.stream || format == Format::Ndjson;
    let mime = match (format, stream) {
        (Format::Ndjson, _) => "application/x-ndjson",
        (Format::Gemini(false), _) | (_, false) => "application/json",
        _ => "text/event-stream",
    };
    let deadline = Instant::now() + Duration::from_millis(program.limits.wall_ms);
    let generator = Generated {
        cursor,
        handle,
        trace,
        stream,
        format,
        model: turn.model.clone(),
        id: format!("mock-{id}"),
        phase: Phase::First,
        include_usage: turn.native["stream_options"]["include_usage"] == true,
        deadline,
        timer: None,
        wire: 0,
        last_report: 0,
        keys: state.keys.clone(),
        key: grant.id,
    };
    Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("x-mock-request-id", id)
        .body(generator.boxed())
        .expect("fixed headers")
}

#[derive(PartialEq)]
enum Phase {
    First,
    Data,
    End,
}
struct Generated {
    cursor: Cursor,
    handle: Arc<Switch>,
    trace: Trace,
    stream: bool,
    format: Format,
    model: String,
    id: String,
    phase: Phase,
    include_usage: bool,
    deadline: Instant,
    timer: Option<super::clock::Timer>,
    wire: u64,
    last_report: u64,
    keys: Arc<Mutex<super::auth::Keys>>,
    key: u64,
}

fn quoted_fragment(text: &str) -> String {
    let mut q = serde_json::to_string(text).expect("text");
    q.pop();
    q.remove(0);
    q
}
fn named(name: &str, obj: Value) -> String {
    format!("event: {name}\ndata: {obj}\n\n")
}
fn sse(obj: Value) -> String {
    format!("data: {obj}\n\n")
}
impl Generated {
    fn chat(&self, delta: Value, finish: Option<&str>) -> String {
        sse(
            json!({"id":self.id,"object":"chat.completion.chunk","created":0,"model":self.model,
            "choices":[{"index":0,"delta":delta,"finish_reason":finish}]}),
        )
    }
    fn first(&self) -> String {
        match self.format {
            Format::Ndjson => String::new(),
            Format::Chat if self.stream => {
                self.chat(json!({"role":"assistant","content":""}), None)
            }
            Format::Messages if self.stream => {
                named(
                    "message_start",
                    json!({"type":"message_start","message":{
                "id":self.id,"model":self.model,"role":"assistant","type":"message","content":[],"stop_reason":null,
                "stop_sequence":null,"usage":{"input_tokens":0,"output_tokens":0}}}),
                ) + &named(
                    "content_block_start",
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                )
            }
            Format::Gemini(true) if self.stream => String::new(),
            Format::Gemini(false) if self.stream => "[".into(),
            Format::Chat => format!(
                r#"{{"id":"{}","object":"chat.completion","created":0,"model":{},"choices":[{{"index":0,"message":{{"role":"assistant","content":""#,
                self.id,
                json!(self.model)
            ),
            Format::Messages => format!(
                r#"{{"id":"{}","type":"message","model":{},"role":"assistant","content":[{{"type":"text","text":""#,
                self.id,
                json!(self.model)
            ),
            Format::Gemini(_) => {
                r#"{"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":""#.into()
            }
        }
    }
    fn fragment(&self, text: &str) -> String {
        if !self.stream {
            return quoted_fragment(text);
        }
        match self.format {
            Format::Chat => self.chat(json!({"content":text}), None),
            Format::Messages => named(
                "content_block_delta",
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":text}}),
            ),
            Format::Gemini(sse_mode) => {
                let obj = json!({"responseId":self.id,"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":text}]}}]});
                if sse_mode {
                    sse(obj)
                } else {
                    format!("{obj},")
                }
            }
            Format::Ndjson => format!(
                "{}\n",
                json!({"text":text,"offset":self.cursor.bytes-text.len() as u64})
            ),
        }
    }
    fn last(&self) -> String {
        let tokens = self.cursor.bytes.div_ceil(4);
        let usage = json!({"prompt_tokens":0,"completion_tokens":tokens,"total_tokens":tokens});
        match self.format {
            Format::Ndjson => format!("{}\n", json!({"done":self.cursor.summary()})),
            Format::Chat if self.stream => {
                let mut s = self.chat(json!({}), Some("stop"));
                if self.include_usage {
                    s += &sse(
                        json!({"id":self.id,"model":self.model,"object":"chat.completion.chunk","created":0,"choices":[],"usage":usage}),
                    )
                }
                s + "data: [DONE]\n\n"
            }
            Format::Messages if self.stream => {
                named(
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":0}),
                ) + &named(
                    "message_delta",
                    json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":tokens}}),
                ) + &named("message_stop", json!({"type":"message_stop"}))
            }
            Format::Gemini(sse_mode) if self.stream => {
                let end = json!({"responseId":self.id,"candidates":[{"index":0,"finishReason":"STOP"}],
                    "usageMetadata":{"candidatesTokenCount":tokens,"totalTokenCount":tokens}});
                if sse_mode {
                    sse(end)
                } else {
                    format!("{end}]")
                }
            }
            Format::Chat => format!(r#""}},"finish_reason":"stop"}}],"usage":{usage}}}"#),
            Format::Messages => format!(
                r#""}}],"stop_reason":"end_turn","stop_sequence":null,"usage":{{"input_tokens":0,"output_tokens":{tokens}}}}}"#
            ),
            Format::Gemini(_) => r#""}]},"finishReason":"STOP"}]}"#.into(),
        }
    }
    fn report(&mut self) {
        let mut summary = self.cursor.summary();
        summary["wire_body_bytes"] = self.wire.into();
        *self.handle.progress.lock().unwrap() = summary.clone();
        self.trace.progress(summary);
        self.last_report = self.cursor.bytes;
    }
    fn fail(&mut self) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.phase = Phase::End;
        self.report();
        self.trace.mark("interrupted");
        Poll::Ready(Some(Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "generation stopped",
        ))))
    }
}
impl Body for Generated {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        if this.phase == Phase::End {
            return Poll::Ready(None);
        }
        if Instant::now() >= this.deadline || !this.keys.lock().unwrap().is_live(this.key) {
            return this.fail();
        }
        if let Some(timer) = &mut this.timer {
            std::task::ready!(timer.as_mut().poll(cx));
            this.timer = None;
            if Instant::now() >= this.deadline {
                return this.fail();
            }
        }
        let mode = this.handle.mode.load(Ordering::Acquire);
        if mode == 2 {
            return this.fail();
        }
        if mode == 1 {
            let mut timer = Box::pin(tokio::time::sleep(Duration::from_millis(20)));
            let _ = timer.as_mut().poll(cx);
            this.timer = Some(timer);
            return Poll::Pending;
        }
        let bytes = loop {
            match this.phase {
                Phase::First => {
                    this.phase = Phase::Data;
                    let chunk = this.first();
                    if !chunk.is_empty() {
                        break chunk;
                    }
                }
                Phase::Data => {
                    let n = this.cursor.program.emit.target_chunk_bytes;
                    match this.cursor.chunk(n) {
                        Err(_) => return this.fail(),
                        Ok(Some(piece)) => {
                            let delay = this.cursor.program.emit.tick_ms;
                            if delay > 0 {
                                this.timer = Some(
                                    this.trace
                                        .clock
                                        .timer(this.trace.clock.now() + delay, Some(this.deadline)),
                                )
                            }
                            break this.fragment(&piece);
                        }
                        Ok(None) => {
                            this.phase = Phase::End;
                            break this.last();
                        }
                    }
                }
                Phase::End => return Poll::Ready(None),
            }
        };
        this.wire += bytes.len() as u64;
        if this.wire > WIRE_CAP {
            return this.fail();
        }
        this.trace
            .offered
            .fetch_add(bytes.len() as u64, Ordering::Relaxed);
        this.trace.sent += 1;
        if this.cursor.bytes - this.last_report >= 1 << 20
            || this.phase == Phase::End
            || this.trace.sent.is_multiple_of(128)
        {
            this.report()
        }
        if this.phase == Phase::End {
            this.trace.mark("completed")
        }
        Poll::Ready(Some(Ok(Frame::data(bytes.into()))))
    }
}

impl Drop for Generated {
    fn drop(&mut self) {
        if self.phase != Phase::End {
            self.report()
        }
    }
}
