//! Pull-driven HTTP delivery. Bounded producer observations are independent
//! from the client's evidence that a particular byte reached it.
use super::*;
use crate::server::{
    clock::{Clock, Timer},
    transport::Headers,
};
use http_body_util::BodyExt;
use hyper::body::{Body, Frame};
use std::{
    io,
    pin::Pin,
    sync::Mutex,
    task::{Context as TaskContext, Poll},
};

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::server::custom::services) struct Delivery {
    pub manual: bool,
    latency_ms: u64,
    jitter_ms: u64,
    chunk_bytes: usize,
    interval_ms: u64,
    pause_after: Option<usize>,
    pause_ms: u64,
    cut_after: Option<usize>,
    disconnect_before: bool,
    timeout_ms: Option<u64>,
}
impl Delivery {
    pub fn validate(&self) -> Result<()> {
        if self.manual
            && (self.latency_ms != 0
                || self.jitter_ms != 0
                || self.cut_after.is_some()
                || self.disconnect_before
                || self.pause_after.is_some()
                || self.timeout_ms.is_some()
                || self.interval_ms != 0)
        {
            return Err(BAD_PLAN);
        }
        if self.latency_ms > 30000
            || self.jitter_ms > 5000
            || self.chunk_bytes > 131072
            || self.interval_ms > 5000
            || self.pause_ms > 30000
            || self.timeout_ms.is_some_and(|t| t == 0 || t > 60000)
            || self.pause_after.is_some() != (self.pause_ms > 0)
            || self.disconnect_before && self.cut_after.is_some()
        {
            return Err(BAD_PLAN);
        }
        Ok(())
    }
    pub fn resolved(&self, random: u64) -> Self {
        let mut timing = self.clone();
        timing.latency_ms += random % (self.jitter_ms + 1);
        timing
    }
    fn size(&self) -> usize {
        if self.chunk_bytes == 0 {
            131072
        } else {
            self.chunk_bytes
        }
    }
    pub fn cost(&self, length: usize) -> Result<Value> {
        let output = self.cut_after.unwrap_or(length);
        if output > length || self.pause_after.is_some_and(|offset| offset > output) {
            return Err(BAD_PLAN);
        }
        let chunks = output.div_ceil(self.size());
        let total = self.latency_ms + self.pause_ms + self.interval_ms * chunks as u64;
        if chunks > 4096 || total > 60000 {
            return Err(LIMIT);
        }
        Ok(
            json!({"planned_bytes":length,"offered_limit":output,"chunk_bytes":self.size(),
            "latency_ms":self.latency_ms,"upper_ms":total,"timeout_ms":self.timeout_ms,
            "pause_after":self.pause_after,"cut_after":self.cut_after,"disconnect_before":self.disconnect_before,"manual":self.manual}),
        )
    }
}

#[derive(Clone, Default)]
pub(in crate::server::custom::services) struct Monitor(Arc<Mutex<Value>>);
impl Monitor {
    pub fn status(&self) -> Value {
        self.0.lock().unwrap().clone()
    }
    pub(in crate::server::custom::services) fn mark(
        &self,
        state: &str,
        bytes: usize,
        chunks: usize,
    ) {
        *self.0.lock().unwrap() = json!({"state":state,"offered_bytes":bytes,"chunks":chunks})
    }
}
#[derive(Clone)]
struct Ticket {
    target: (String, String),
    timing: Delivery,
    bytes: Bytes,
    monitor: Monitor,
}

impl Action {
    pub fn reply(
        self,
        status: u16,
        mime: &'static str,
        body: Vec<u8>,
        monitor: Monitor,
        target: (String, String),
    ) -> Result<Reply> {
        let mut builder = hyper::Response::builder()
            .status(status)
            .header("content-type", mime)
            .header("x-content-type-options", "nosniff")
            .header("content-security-policy", "sandbox; default-src 'none'");
        if !self.headers.contains_key("cache-control") {
            builder = builder.header("cache-control", "no-store");
        }
        for (k, v) in self.headers {
            builder = builder.header(k, v)
        }
        let mut response = builder.body(full(Bytes::new())).map_err(|_| BAD_PLAN)?;
        monitor.mark("reserved", 0, 0);
        response.extensions_mut().insert(Ticket {
            target,
            timing: self.timing,
            bytes: body.into(),
            monitor,
        });
        Ok(response)
    }
}

struct Stream {
    keys: Arc<Mutex<crate::server::auth::Keys>>,
    key: u64,
    ticket: Ticket,
    clock: Clock,
    sent: usize,
    chunks: usize,
    timer: Option<Timer>,
    paused: bool,
    done: bool,
    deadline: Option<u64>,
    timed_out: bool,
    waiting: bool,
}

impl Stream {
    fn mark(&mut self, status: &str) {
        self.ticket.monitor.mark(status, self.sent, self.chunks);
    }
    fn stop(&mut self, status: &str) {
        self.done = true;
        self.mark(status)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        if !self.done {
            self.stop("cancelled")
        }
    }
}
impl Body for Stream {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let me = self.get_mut();
        if me.done {
            return Poll::Ready(None);
        }
        if !me.keys.lock().unwrap().is_live(me.key) {
            me.stop("revoked");
            return Poll::Ready(Some(Err(io::ErrorKind::PermissionDenied.into())));
        }
        let timing = me.ticket.timing.clone();
        let end = timing.cut_after.unwrap_or(me.ticket.bytes.len());
        if !me.waiting {
            if me.sent == end && timing.cut_after.is_none() {
                me.stop("produced");
                return Poll::Ready(None);
            }
            let mut ms = if me.sent > 0 { timing.interval_ms } else { 0 };
            if !me.paused && timing.pause_after == Some(me.sent) {
                ms += timing.pause_ms;
                me.paused = true;
            }
            if me.sent == end {
                ms = ms.max(1)
            }
            let mut due = me.clock.now() + ms;
            if let Some(deadline) = me.deadline
                && due >= deadline
            {
                due = deadline;
                me.timed_out = true
            }
            if ms > 0 {
                me.timer = Some(me.clock.timer(due, None));
            }
            me.waiting = true;
        }
        if let Some(timer) = &mut me.timer {
            std::task::ready!(timer.as_mut().poll(cx));
        }
        me.timer = None;
        me.waiting = false;
        if me.timed_out || me.deadline.is_some_and(|t| me.clock.now() >= t) {
            me.stop("timeout");
            return Poll::Ready(Some(Err(io::ErrorKind::TimedOut.into())));
        }
        if me.sent >= end {
            me.stop("interrupted");
            return Poll::Ready(Some(Err(io::ErrorKind::UnexpectedEof.into())));
        }
        let mut next = (me.sent + timing.size()).min(end);
        if let Some(offset) = timing.pause_after
            && offset > me.sent
        {
            next = next.min(offset)
        }
        let bytes = me.ticket.bytes.slice(me.sent..next);
        me.sent = next;
        me.chunks += 1;
        me.mark("producing");
        Poll::Ready(Some(Ok(Frame::data(bytes))))
    }
}

pub(in crate::server) async fn schedule(state: &State, key: u64, mut response: Reply) -> Reply {
    let Some(ticket) = response.extensions_mut().remove::<Ticket>() else {
        return response;
    };
    let timing = ticket.timing.clone();
    if timing.manual {
        return operators::hold(
            state,
            key,
            response,
            ticket.target,
            ticket.bytes,
            timing.size(),
            ticket.monitor,
        )
        .await;
    }
    let mut stream = Stream {
        keys: state.keys.clone(),
        key,
        ticket,
        clock: state.clock.clone(),
        sent: 0,
        chunks: 0,
        timer: None,
        paused: false,
        deadline: timing.timeout_ms.map(|ms| state.clock.now() + ms),
        done: false,
        waiting: false,
        timed_out: false,
    };
    stream.mark("waiting_headers");
    if timing.latency_ms > 0 {
        state
            .clock
            .delay(timing.latency_ms.min(timing.timeout_ms.unwrap_or(u64::MAX)))
            .await;
    }
    if !state.keys.lock().unwrap().is_live(key) {
        stream.stop("revoked");
        return error(401, "invalid_credentials");
    }
    if stream
        .deadline
        .is_some_and(|deadline| state.clock.now() >= deadline)
    {
        stream.stop("timeout");
        return error(504, "service_timeout");
    }
    if timing.disconnect_before {
        stream.stop("disconnected");
        response
            .extensions_mut()
            .insert(Headers { ms: 0, close: true });
        return response;
    }
    if stream.ticket.bytes.is_empty() && timing.cut_after.is_none() {
        stream.stop("produced");
    } else {
        stream.mark("headers");
        *response.body_mut() = stream.boxed();
    }
    response
}
