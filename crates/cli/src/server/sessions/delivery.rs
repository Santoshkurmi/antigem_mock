use super::{Reply, Ticket};
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::body::{Body, Bytes, Frame};
use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};

#[derive(Clone, Default)]
pub struct Lease(Arc<Mutex<Option<Ticket>>>, Arc<Mutex<Option<Link>>>);

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Link {
    pub id: String,
    pub version: u64,
}

impl Lease {
    pub(super) fn set(&self, ticket: Ticket) {
        *self.0.lock().unwrap() = Some(ticket)
    }
    pub fn observe(&self, id: u64, inspector: Arc<Mutex<super::super::inspect::Inspector>>) {
        if let Some(t) = self.0.lock().unwrap().as_mut() {
            t.audit = Some((id, inspector))
        }
    }
    pub fn link(&self) -> Option<Link> {
        self.0.lock().unwrap().as_ref().map(|r| Link {
            id: r.id.clone(),
            version: r.version,
        })
    }
    pub fn prior(&self) -> Option<Link> {
        self.1.lock().unwrap().clone()
    }
    pub fn inherit(&self, v: Link) {
        *self.1.lock().unwrap() = Some(v)
    }
    pub fn tag(&self) -> Option<String> {
        self.0.lock().unwrap().as_ref().map(|t| t.id.clone())
    }
    pub async fn wrap(&self, reply: Reply, clock: &super::super::clock::Clock) -> Reply {
        let Some(ticket) = self.0.lock().unwrap().take() else {
            return reply;
        };
        let mut body = Tracked {
            inner: None,
            ticket: Some(ticket),
        };
        if !reply.status().is_success() {
            body.finish("rejected");
            return reply;
        }
        let wait = body.ticket.as_ref().unwrap().wait_ms;
        if wait != 0 {
            clock.delay(wait.into()).await
        }
        let (mut parts, inner) = reply.into_parts();
        parts.headers.insert(
            "x-mock-version",
            body.ticket.as_ref().unwrap().version.into(),
        );
        body.inner = Some(inner);
        hyper::Response::from_parts(parts, body.boxed())
    }
}

struct Tracked {
    inner: Option<BoxBody<Bytes, io::Error>>,
    ticket: Option<Ticket>,
}
impl Tracked {
    fn finish(&mut self, reason: &str) {
        if let Some(ticket) = self.ticket.take() {
            ticket.complete(reason)
        }
    }
}
impl Drop for Tracked {
    fn drop(&mut self) {
        self.finish("unknown")
    }
}
impl Body for Tracked {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        let body = this.inner.as_mut().unwrap();
        let frame = std::task::ready!(Pin::new(&mut *body).poll_frame(cx));
        if matches!(frame, Some(Err(_))) {
            this.finish("unknown")
        } else if frame.is_none() || body.is_end_stream() {
            this.finish("completed")
        }
        Poll::Ready(frame)
    }
}
