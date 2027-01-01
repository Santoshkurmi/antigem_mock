//! Distinct-connection GraphQL over SSE. Poll only while the consumer is ready.
use super::*;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame};
use std::{
    pin::Pin,
    sync::Weak,
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::{sync::OwnedSemaphorePermit, time::Sleep};

pub(super) fn start(
    state: &Arc<State>,
    id: &str,
    g: &Grant,
    operation: query::Compiled,
    version: u64,
    permit: OwnedSemaphorePermit,
) -> Result<Reply> {
    let tail = Tail {
        state: Arc::downgrade(state),
        id: id.into(),
        key: g.clone(),
        operation,
        version,
        _permit: permit,
        expires: Instant::now() + Duration::from_secs(15),
        last: None,
        sleep: None,
        remaining: 32,
    };
    hyper::Response::builder()
        .status(200)
        .header("cache-control", "no-store")
        .header("content-type", "text/event-stream")
        .header("x-content-type-options", "nosniff")
        .body(tail.boxed())
        .map_err(|_| BAD)
}
struct Tail {
    state: Weak<State>,
    id: String,
    key: Grant,
    operation: query::Compiled,
    version: u64,
    _permit: OwnedSemaphorePermit,
    expires: Instant,
    last: Option<Value>,
    sleep: Option<Pin<Box<Sleep>>>,
    remaining: usize,
}
impl Body for Tail {
    type Data = Bytes;
    type Error = std::io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Self::Error>>> {
        let t = self.as_mut().get_mut();
        if t.remaining == 0 {
            return Poll::Ready(None);
        }
        if let Some(wait) = &mut t.sleep {
            std::task::ready!(wait.as_mut().poll(cx));
        }
        if Instant::now() >= t.expires || t.remaining == 1 {
            t.remaining = 0;
            return Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(
                b"event: complete\ndata: {}\n\n",
            )))));
        }
        let Some(s) = t.state.upgrade() else {
            return Poll::Ready(None);
        };
        if !s.keys.lock().unwrap().is_live(t.key.id) {
            return Poll::Ready(None);
        }
        let Some(book) = &s.services else {
            return Poll::Ready(None);
        };
        let mut b = book.lock().unwrap();
        if b.revision != t.version {
            return Poll::Ready(None);
        }
        let Ok(v) = resolve::run(&mut b, &t.id, &t.key, &t.operation, s.clock.now()) else {
            return Poll::Ready(None);
        };
        let mut wait = Box::pin(tokio::time::sleep(Duration::from_millis(150)));
        let _ = wait.as_mut().poll(cx);
        t.sleep = Some(wait);
        if t.last.as_ref() == Some(&v) {
            return Poll::Pending;
        }
        t.remaining -= 1;
        let bytes = format!("event: next\ndata: {v}\n\n");
        t.last = Some(v);
        Poll::Ready(Some(Ok(Frame::data(Bytes::from(bytes)))))
    }
}
