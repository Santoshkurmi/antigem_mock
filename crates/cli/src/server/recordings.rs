//! Ephemeral, opt-in text capture with explicit review. A failed import
//! records a reason and byte count only. It cannot activate a scenario.
use super::{
    State,
    auth::{Grant, Provider},
    routes::{Reply, error, json_reply},
};
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::{
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use mock_core::{
    Diagnostic, Format, Result, decode,
    pack::{self, Exchange, Expect, Pack, Recording},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::{Duration, Instant},
};

const BAD: Diagnostic = Diagnostic("pack_request");

#[derive(Default)]
pub struct Staging {
    until: Option<Instant>,
    epoch: u64,
    rows: Vec<Exchange>,
    previous: BTreeMap<(u64, String, String), String>,
    rejected: usize,
    quarantine: VecDeque<Value>,
}
impl Staging {
    pub fn expire(&mut self) {
        if self.until.is_some_and(|v| v <= Instant::now()) {
            self.clear()
        }
    }
    fn clear(&mut self) {
        self.until = None;
        self.epoch += 1;
        self.rows.clear();
        self.previous.clear();
        self.rejected = 0;
    }
    pub fn status(&mut self) -> Value {
        self.expire();
        json!({"active":self.until.is_some(),"remaining_ms":self.until.map(|v|v.saturating_duration_since(Instant::now()).as_millis()),
            "turns":self.rows.len(),"rejected":self.rejected,"quarantine":self.quarantine})
    }
    fn recording(&self) -> Recording {
        Recording {
            schema: "antigem.recording/v1".into(),
            id: "captured".into(),
            attribution: "local-synthetic".into(),
            turns: self.rows.clone(),
            artifacts: vec![],
        }
    }
    fn block(&mut self, e: Diagnostic, bytes: usize) {
        if self.quarantine.len() >= 16 {
            self.quarantine.pop_front();
        }
        self.quarantine
            .push_back(json!({"reason":e.0,"bytes":bytes}))
    }
    fn insert(&mut self, sample: &Sample) -> Result<()> {
        if self.rows.len() >= 64 {
            return Err(Diagnostic("capture_full"));
        }
        let parts = pack::wire(&sample.buffer, sample.status)?;
        let id = format!("turn_{}", self.rows.len() + 1);
        let row = Exchange {
            id: id.clone(),
            previous: self.previous.get(&sample.owner).cloned(),
            provider: sample.provider.clone(),
            model: sample.model.clone(),
            prompt: sample.prompt.clone(),
            expected: Expect {
                status: sample.status,
                text: parts.concat(),
            },
            parts,
            status: sample.status,
            elapsed_ms: (sample.start.elapsed().as_millis() as u64).min(60000),
            files: vec![],
        };
        let mut updated = self.recording();
        updated.turns.push(row.clone());
        updated.seal()?;
        self.rows.push(row);
        self.previous.insert(sample.owner.clone(), id);
        Ok(())
    }
}
struct Sample {
    epoch: u64,
    owner: (u64, String, String),
    provider: String,
    model: String,
    prompt: String,
    status: u16,
    start: Instant,
    buffer: Vec<u8>,
    too_large: bool,
}
struct Observer {
    staging: Arc<Mutex<Staging>>,
    input: Option<Sample>,
    inner: BoxBody<Bytes, io::Error>,
}
impl Observer {
    fn finish(&mut self, valid: bool) {
        if let Some(sample) = self.input.take() {
            let mut state = self.staging.lock().unwrap();
            state.expire();
            if sample.epoch == state.epoch
                && (!valid || sample.too_large || state.insert(&sample).is_err())
            {
                state.rejected += 1
            }
        }
    }
}
impl Drop for Observer {
    fn drop(&mut self) {
        self.finish(false)
    }
}
impl Body for Observer {
    type Data = Bytes;
    type Error = io::Error;
    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let next = std::task::ready!(Pin::new(&mut self.inner).poll_frame(cx));
        if let Some(Ok(frame)) = &next
            && let Some(data) = frame.data_ref()
            && let Some(sample) = self.input.as_mut()
        {
            if sample.buffer.len() + data.len() > 65536 {
                sample.too_large = true;
                sample.buffer.clear()
            } else if !sample.too_large {
                sample.buffer.extend_from_slice(data)
            }
        }
        if matches!(next, Some(Err(_))) {
            self.finish(false)
        } else if next.is_none() || self.inner.is_end_stream() {
            self.finish(true)
        }
        Poll::Ready(next)
    }
}

#[derive(Clone, Copy)]
pub struct Window {
    epoch: u64,
    started: Instant,
}
pub fn window(s: &State, parts: &Parts) -> Option<Window> {
    if parts
        .headers
        .get("x-mock-synthetic")
        .is_none_or(|v| v != "true")
        || parts.headers.get_all("x-mock-synthetic").iter().count() != 1
        || !super::faults::enabled(parts)
    {
        return None;
    }
    let mut book = s.recordings.lock().unwrap();
    book.expire();
    book.until.map(|_| Window {
        epoch: book.epoch,
        started: Instant::now(),
    })
}
pub fn capture(
    window: Option<Window>,
    s: &State,
    parts: &Parts,
    raw: &[u8],
    g: &Grant,
    p: Provider,
    reply: Reply,
) -> Reply {
    let Some(window) = window else { return reply };
    let mut book = s.recordings.lock().unwrap();
    book.expire();
    if book.until.is_none() || book.epoch != window.epoch {
        return reply;
    }
    if g.hints
        .run
        .iter()
        .chain(&g.hints.actor)
        .any(|v| pack::sensitive(v))
    {
        book.rejected += 1;
        return reply;
    }
    let input = decode(raw, Format::Json).ok();
    let prompt = input.as_ref().and_then(pack::prompt);
    let model = input
        .as_ref()
        .and_then(|v| v["model"].as_str())
        .or_else(|| parts.uri.path().split("/models/").nth(1)?.split(':').next());
    let Some((text, model)) = prompt
        .zip(model)
        .filter(|(text, m)| text.len() <= 8192 && !pack::sensitive(text) && !pack::sensitive(m))
    else {
        book.rejected += 1;
        return reply;
    };
    let provider = match p {
        Provider::Openai => "openai",
        Provider::Anthropic => "anthropic",
        Provider::Gemini => "gemini",
    };
    let sample = Sample {
        owner: (
            g.id,
            g.hints.run.clone().unwrap_or_default(),
            g.hints.actor.clone().unwrap_or_default(),
        ),
        model: model.into(),
        prompt: text,
        status: reply.status().as_u16(),
        start: window.started,
        epoch: book.epoch,
        provider: provider.into(),
        buffer: vec![],
        too_large: false,
    };
    let (parts, inner) = reply.into_parts();
    hyper::Response::from_parts(
        parts,
        Observer {
            staging: s.recordings.clone(),
            input: Some(sample),
            inner,
        }
        .boxed(),
    )
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Start {
        seconds: u64,
    },
    Clear,
    Captured,
    Review {
        source: Value,
    },
    Seal {
        source: Value,
        reviewed: bool,
    },
    Inspect {
        pack: Value,
    },
    Run {
        pack: Value,
    },
    Rules {
        pack: Value,
    },
    Compare {
        pack: Value,
        other: Value,
        strict: bool,
    },
    Branch {
        pack: Value,
        through: usize,
    },
    Minimize {
        pack: Value,
        target: String,
    },
    Example {},
    Dismiss,
}
fn apply(state: &State, c: Command) -> Result<Value> {
    match c {
        Command::Start { seconds } => {
            if !(1..=900).contains(&seconds) {
                return Err(BAD);
            }
            let mut book = state.recordings.lock().unwrap();
            book.expire();
            if book.until.is_some() {
                return Err(Diagnostic("capture_active"));
            }
            book.until = Some(Instant::now() + Duration::from_secs(seconds));
            Ok(book.status())
        }
        Command::Clear | Command::Dismiss => {
            let mut book = state.recordings.lock().unwrap();
            if matches!(c, Command::Clear) {
                book.clear()
            } else {
                book.quarantine.clear()
            }
            Ok(book.status())
        }
        Command::Captured => {
            let mut book = state.recordings.lock().unwrap();
            book.expire();
            if book.rows.is_empty() {
                return Err(Diagnostic("capture_empty"));
            }
            Ok(json!(pack::review(&json!(book.recording()))?))
        }
        Command::Review { source } => Ok(json!(pack::review(&source)?)),
        Command::Seal {
            source,
            reviewed: true,
        } => {
            let review = pack::review(&source)?;
            if !review.exportable {
                return Err(Diagnostic("unresolved_sensitive_data"));
            }
            Ok(json!(review.recording.seal()?))
        }
        Command::Seal { .. } => Err(Diagnostic("review_required")),
        Command::Inspect { pack } => Pack::load(pack)?.inspect(),
        Command::Run { pack } => Pack::load(pack)?.run(),
        Command::Rules { pack } => Ok(Pack::load(pack)?.rules()?.clone()),
        Command::Branch { pack, through } => Ok(json!(Pack::load(pack)?.branch(through)?)),
        Command::Minimize { pack, target } => Ok(json!(Pack::load(pack)?.minimize(&target)?)),
        Command::Compare {
            pack,
            other,
            strict,
        } => Pack::load(pack)?.compare(&Pack::load(other)?, strict),
        Command::Example {} => decode(
            include_bytes!("../../../../examples/conversation.recording.json"),
            Format::Json,
        ),
    }
}
pub fn command(s: &State, bytes: &[u8]) -> Reply {
    let result = mock_core::parse::<Command>(bytes, Format::Json).and_then(|c| apply(s, c));
    match result {
        Ok(data) => json_reply(200, data),
        Err(e) => {
            s.recordings.lock().unwrap().block(e, bytes.len());
            error(400, e.0)
        }
    }
}
