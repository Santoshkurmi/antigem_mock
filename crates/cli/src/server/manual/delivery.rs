use super::*;
use crate::server::inspect::Inspector;
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Frame},
};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};

pub(super) struct Guard {
    desk: Arc<Mutex<Desk>>,
    id: u64,
    closed: bool,
}
impl Guard {
    pub fn new(s: &State, id: u64) -> Self {
        Self {
            desk: s.manual.clone(),
            id,
            closed: false,
        }
    }
    pub fn close(&mut self, reason: &'static str) {
        if !self.closed {
            self.closed = true;
            self.desk.lock().unwrap().close(self.id, reason)
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.close("client_canceled")
    }
}

pub(super) fn send(s: &State, g: &Grant, input: Arc<Input>, mut guard: Guard) -> Reply {
    let (status, mime, usage, count, pace, effects) = {
        let desk = guard.desk.lock().unwrap();
        let job = &desk.jobs[&guard.id];
        let plan = job.prepared.as_ref().expect("confirmed preview");
        (
            plan.status,
            plan.mime,
            plan.usage,
            plan.frames.len(),
            plan.pace_ms,
            plan.effects.clone(),
        )
    };
    if status == 200
        && let Err(e) = input.accept_results(s)
    {
        guard.close("result_rejected");
        return json_reply(
            409,
            crate::server::discovery::problem(input.provider, 409, e.0),
        );
    }
    if let Some([i, o]) = usage {
        g.receipt.fixture([i, o])
    }
    let mut inspector = s.inspector.lock().unwrap();
    let id=inspector.remember(json!({"route":input.route,"method":"POST","key_id":g.id,"request_bytes":input.raw.len(),
        "fields":input.turn.metadata(),"decision":{"winner":"manual","candidates":[]},"status":status,"delivery":"pending"}));
    inspector.annotate(id, &input.head, &input.raw, g);
    let steps = (0..count.min(48))
        .map(|i| json!({"event":"manual","at_ms":i as u64*pace}))
        .collect::<Vec<_>>();
    inspector.note(
        id,
        "timeline",
        json!({"count":count,"headers_ms":0,"steps":steps}),
    );
    drop(inspector);
    let body = ManualBody {
        guard,
        inspector: s.inspector.clone(),
        id,
        first: Instant::now(),
        sent: 0,
        delay: None,
        due: Instant::now(),
        effects,
        success: status == 200,
    };
    Response::builder()
        .status(status)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("x-mock-request-id", id)
        .body(body.boxed())
        .expect("fixed response headers")
}
struct ManualBody {
    guard: Guard,
    inspector: Arc<Mutex<Inspector>>,
    id: u64,
    first: Instant,
    sent: u64,
    delay: Option<Pin<Box<tokio::time::Sleep>>>,
    due: Instant,
    effects: Effects,
    success: bool,
}
enum Next {
    Send(Bytes, bool),
    Abort(&'static str),
    Wait(Instant),
}
impl ManualBody {
    fn next(&mut self, cx: &Context<'_>) -> Next {
        let mut desk = self.guard.desk.lock().unwrap();
        let Some(job) = desk.jobs.get_mut(&self.guard.id) else {
            return Next::Abort("closed");
        };
        let now = Instant::now();
        let Some(owner) = &job.claim else {
            return Next::Abort("operator_lost");
        };
        let stop = owner.until.min(job.deadline);
        if now >= stop {
            return Next::Abort("lease_expired");
        }
        if job.end {
            return Next::Abort("operator_ended");
        }
        let plan = job.prepared.as_ref().expect("stream plan");
        if let Some(limit) = plan.stop
            && job.cursor >= limit
        {
            if self.due <= now {
                return Next::Abort("interrupted");
            }
            return Next::Wait(self.due.min(stop));
        }
        if (!job.play && job.permit <= job.cursor) || (job.play && self.due > now) {
            job.waker = Some(cx.waker().clone());
            return Next::Wait(if job.play { self.due.min(stop) } else { stop });
        }
        let bytes = Bytes::copy_from_slice(plan.frames[job.cursor].as_bytes());
        job.cursor += 1;
        self.sent += 1;
        self.due = now
            + Duration::from_millis(if plan.stop == Some(job.cursor) {
                12
            } else {
                plan.pace_ms
            });
        Next::Send(bytes, job.cursor == plan.frames.len())
    }
    fn finish(&mut self, status: &'static str) {
        if self.guard.closed {
            return;
        }
        if status == "completed" {
            for hook in std::mem::take(&mut *self.effects.lock().unwrap()) {
                hook()
            }
        }
        self.inspector.lock().unwrap().delivery(
            self.id,
            status,
            self.sent,
            self.first.elapsed().as_millis() as u64,
        );
        self.guard.close(status)
    }
}
impl Drop for ManualBody {
    fn drop(&mut self) {
        self.finish("canceled")
    }
}
impl Body for ManualBody {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        if this.guard.closed {
            return Poll::Ready(None);
        }
        match this.next(cx) {
            Next::Abort(reason) => {
                this.finish(reason);
                Poll::Ready(Some(Err(io::ErrorKind::UnexpectedEof.into())))
            }
            Next::Send(bytes, last) => {
                this.delay = None;
                if last {
                    this.finish(if this.success {
                        "completed"
                    } else {
                        "rejected"
                    })
                }
                Poll::Ready(Some(Ok(Frame::data(bytes))))
            }
            Next::Wait(when) => {
                let delay = this
                    .delay
                    .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(when.into())));
                delay.as_mut().reset(when.into());
                if delay.as_mut().poll(cx).is_ready() {
                    cx.waker().wake_by_ref()
                }
                Poll::Pending
            }
        }
    }
}
