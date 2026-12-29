//! Explicit HTTP/1 transfer boundaries. Body bytes submitted to Hyper and
//! bytes accepted by the socket are different quantities.
use super::{
    native::{Commit, Trace},
    routes::{Reply, error},
};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
};
use mock_core::schedule::{Kind, Send as Action, Tick};
use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::Instant,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
};

pub struct Meter {
    pub socket: TcpStream,
    pub accepted: Option<Arc<AtomicU64>>,
}
impl AsyncRead for Meter {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_read(cx, buf)
    }
}
impl AsyncWrite for Meter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let n = std::task::ready!(Pin::new(&mut self.socket).poll_write(cx, data))?;
        if let Some(counter) = &self.accepted {
            counter.fetch_add(n as u64, Ordering::Relaxed);
        }
        Poll::Ready(Ok(n))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

#[derive(Clone, Copy)]
pub struct Headers {
    pub ms: u32,
    pub close: bool,
}

pub fn response(
    mut records: Vec<(Kind, Bytes)>,
    deadline: Option<Instant>,
    mut trace: Trace,
    mut outcome: &'static str,
    mime: &'static str,
    mut commit: Option<Commit>,
) -> Reply {
    let sse = mime == "text/event-stream";
    if let Some(incident) = &trace.incident {
        match incident.stream(&mut records, &mut trace.schedule, sse) {
            Ok(true) => {
                outcome = "interrupted";
                commit = None;
            }
            Ok(false) => {}
            Err(e) => {
                trace.reject(400);
                return error(400, e.0);
            }
        }
    }
    let plan = trace
        .schedule
        .compile(&records.iter().map(|(k, _)| *k).collect::<Vec<_>>(), sse);
    let mut ticks = match plan {
        Ok(t) => t,
        Err(e) => {
            trace.mark("rejected");
            return error(400, e.0);
        }
    };
    // Return pending writes to the HTTP driver before raising a deliberate
    // transfer error. A same-poll error can otherwise discard the last bytes.
    if let Some(last) = ticks.last_mut()
        && (last.action == Action::Abort || outcome == "interrupted")
    {
        last.at_ms += u64::from(trace.schedule.interval_ms.clamp(5, 20));
    }
    let hint = Headers {
        ms: trace.schedule.headers_ms,
        close: trace.schedule.before_headers_close,
    };
    if hint.close {
        trace.mark("interrupted");
        let mut reply = error(503, "closed_before_headers");
        reply.extensions_mut().insert(hint);
        return reply;
    }
    if trace.schedule.fault.is_some() {
        outcome = "faulted";
        commit = None;
    }
    for tick in &ticks {
        if let Action::Cut(i, n) = tick.action
            && n >= records[i].1.len()
        {
            trace.mark("rejected");
            return error(400, "invalid_cut");
        }
    }
    let steps = ticks
        .iter()
        .take(48)
        .map(|t| {
            let label = match t.action {
                Action::Record(i) | Action::Cut(i, _) => serde_json::json!(records[i].0),
                _ => serde_json::json!(format!("{:?}", t.action).to_lowercase()),
            };
            serde_json::json!({"event":label,"at_ms":t.at_ms})
        })
        .collect::<Vec<_>>();
    trace.timeline(serde_json::json!({"count":ticks.len(),"steps":steps,"headers_ms":hint.ms}));
    let id = trace.id;
    let body = Scheduled {
        records,
        ticks: ticks.into(),
        deadline,
        origin: None,
        timer: None,
        pending: Bytes::new(),
        split: None,
        trace,
        commit,
        sse,
        outcome,
        done: false,
    };
    let mut response = Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("x-mock-request-id", id)
        .body(body.boxed())
        .expect("fixed headers");
    response.extensions_mut().insert(hint);
    response
}

struct Scheduled {
    records: Vec<(Kind, Bytes)>,
    ticks: VecDeque<Tick>,
    deadline: Option<Instant>,
    origin: Option<u64>,
    timer: Option<super::clock::Timer>,
    pending: Bytes,
    split: Option<usize>,
    trace: Trace,
    commit: Option<Commit>,
    sse: bool,
    outcome: &'static str,
    done: bool,
}

impl Scheduled {
    fn load(&mut self, action: Action) -> Bytes {
        match action {
            Action::Record(i) => self.records[i].1.clone(),
            Action::Cut(i, n) => {
                let bytes = &self.records[i].1;
                bytes.slice(..if n == 0 { bytes.len().div_ceil(2) } else { n })
            }
            Action::Heartbeat => Bytes::from_static(b": keepalive\n\n"),
            Action::Unknown => {
                if self.sse {
                    Bytes::from_static(
                        b"event: mock.unknown\ndata: {\"type\":\"mock.unknown\"}\n\n",
                    )
                } else {
                    Bytes::from_static(b"{\"type\":\"mock.unknown\"}")
                }
            }
            Action::Malformed => Bytes::from_static(b"\xff\xfe\n\n"),
            Action::InvalidJson => {
                if self.sse {
                    Bytes::from_static(b"data: {bad}\n\n")
                } else {
                    Bytes::from_static(b"{bad}")
                }
            }
            Action::Close | Action::Abort => unreachable!(),
        }
    }
    fn terminate(&mut self, reason: io::ErrorKind) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.trace.mark("interrupted");
        self.done = true;
        Poll::Ready(Some(Err(reason.into())))
    }
    fn slice(&mut self) -> Bytes {
        let mut n = self.pending.len().min(self.trace.schedule.slice_bytes);
        if let Some(split) = self.split {
            if split <= n {
                n = split;
                self.split = None
            } else {
                self.split = Some(split - n)
            }
        }
        self.trace.offered.fetch_add(n as u64, Ordering::Relaxed);
        self.pending.split_to(n)
    }
}

impl Body for Scheduled {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        if this.done {
            return Poll::Ready(None);
        }
        let origin = *this.origin.get_or_insert_with(|| this.trace.clock.now());
        if this.deadline.is_some_and(|limit| Instant::now() >= limit) {
            return this.terminate(io::ErrorKind::TimedOut);
        }
        if this.pending.is_empty() {
            let tick = *this.ticks.front().expect("terminal tick");
            let due = origin + tick.at_ms;
            if due > this.trace.clock.now() {
                let timer = this
                    .timer
                    .get_or_insert_with(|| this.trace.clock.timer(due, this.deadline));
                std::task::ready!(timer.as_mut().poll(cx));
            }
            this.timer = None;
            if this.deadline.is_some_and(|limit| Instant::now() >= limit) {
                return this.terminate(io::ErrorKind::TimedOut);
            }
            this.ticks.pop_front();
            match tick.action {
                Action::Abort => return this.terminate(io::ErrorKind::UnexpectedEof),
                Action::Close if this.outcome == "interrupted" => {
                    return this.terminate(io::ErrorKind::UnexpectedEof);
                }
                Action::Close => {
                    if let Some(commit) = this.commit.take() {
                        this.trace.commit(commit)
                    }
                    this.trace.mark(this.outcome);
                    this.done = true;
                    return Poll::Ready(None);
                }
                other => {
                    this.pending = this.load(other);
                    if this.trace.schedule.split_utf8 {
                        this.split = this
                            .pending
                            .iter()
                            .position(|b| *b >= 0xc2 && *b <= 0xf4)
                            .map(|i| i + 1)
                    }
                    this.trace.sent += 1;
                }
            }
        }
        Poll::Ready(Some(Ok(Frame::data(this.slice()))))
    }
}
