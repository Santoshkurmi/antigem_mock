use super::*;
use crate::server::{
    auth::Keys,
    clock::{Clock, Timer},
};
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::body::{Body, Bytes, Frame};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};

#[derive(Clone, Default)]
pub struct Receipt(Arc<Mutex<Option<Meter>>>);
impl Receipt {
    pub fn begin(
        &self,
        s: &State,
        g: &Grant,
        p: Provider,
        parts: &Parts,
        bytes: &[u8],
    ) -> Option<Reply> {
        if !crate::server::faults::enabled(parts) && parts.uri.path() != "/openai/v1/generate" {
            return None;
        }
        let result = s.ledger.lock().unwrap().admit(s, g, p, parts, bytes);
        let admission = match result {
            Ok(a) => a,
            Err(e) => {
                let code = match e.0 {
                    "ledger_storage" | "ledger_limit" => 503,
                    "stream_limit" | "request_limit" | "token_limit" | "budget_limit"
                    | "reservation_limit" => 429,
                    "model_not_found" => 404,
                    "unpriced_model" => 409,
                    _ => 400,
                };
                let mut r = json_reply(code, crate::server::discovery::problem(p, code, e.0));
                if code == 429 {
                    r.headers_mut().insert("retry-after", 1.into());
                }
                return Some(r);
            }
        };
        let timer = if let Some(end) = g.until {
            s.clock.timer(end, Some(g.expires))
        } else {
            Box::pin(tokio::time::sleep_until(g.expires.into())) as Timer
        };
        let revoked = g.revoked.clone();
        let timer = Box::pin(async move {
            tokio::select! {_=revoked.notified()=>{},_=timer=>{}}
        });
        *self.0.lock().unwrap() = Some(Meter {
            admission,
            clock: s.clock.clone(),
            book: s.ledger.clone(),
            keys: s.keys.clone(),
            key: g.id,
            timer,
            fixture: None,
            bytes: 0,
            complete: false,
            lost: false,
            body: None,
        });
        None
    }
    pub fn configured(&self) -> Option<[u32; 2]> {
        self.0.lock().unwrap().as_ref()?.fixture
    }
    pub fn fixture(&self, usage: [u32; 2]) {
        if let Some(m) = self.0.lock().unwrap().as_mut() {
            m.fixture = Some(usage)
        }
    }
    pub fn wrap(&self, mut reply: Reply) -> Reply {
        let Some(mut m) = self.0.lock().unwrap().take() else {
            return reply;
        };
        if let Some(a) = &m.admission {
            reply
                .headers_mut()
                .insert("x-mock-reservation", a.ticket.id.into());
        }
        if !reply.status().is_success() {
            if !m.finish(Outcome::Failure) {
                return error(503, "ledger_storage");
            }
            return reply;
        }
        m.lost = reply
            .extensions()
            .get::<crate::server::faults::Key>()
            .is_some();
        let (parts, body) = reply.into_parts();
        m.body = Some(body);
        hyper::Response::from_parts(parts, m.boxed())
    }
}

struct Meter {
    admission: Option<Admission>,
    book: Arc<Mutex<Ledger>>,
    clock: Clock,
    keys: Arc<Mutex<Keys>>,
    key: u64,
    timer: Timer,
    fixture: Option<[u32; 2]>,
    bytes: u64,
    complete: bool,
    lost: bool,
    body: Option<BoxBody<Bytes, io::Error>>,
}
impl Meter {
    fn finish(&mut self, outcome: Outcome) -> bool {
        self.complete = true;
        if let Some(a) = self.admission.take() {
            let mut b = self.book.lock().unwrap();
            if b.settle(a, outcome, self.bytes, self.fixture, self.clock.now())
                .is_err()
            {
                b.failed = true;
                return false;
            }
        }
        true
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        if !self.complete {
            self.finish(Outcome::Canceled);
        }
    }
}
impl Body for Meter {
    type Data = Bytes;
    type Error = io::Error;
    fn size_hint(&self) -> hyper::body::SizeHint {
        self.body
            .as_ref()
            .map_or_else(hyper::body::SizeHint::default, Body::size_hint)
    }
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.as_mut().get_mut();
        if this.complete {
            return Poll::Ready(None);
        }
        let expired =
            this.timer.as_mut().poll(cx).is_ready() || !this.keys.lock().unwrap().is_live(this.key);
        if expired {
            this.finish(Outcome::Expired);
            return Poll::Ready(Some(Err(io::ErrorKind::PermissionDenied.into())));
        }
        let body = this.body.as_mut().expect("metered body");
        let frame = std::task::ready!(Pin::new(&mut *body).poll_frame(cx));
        if let Some(Ok(v)) = &frame
            && let Some(data) = v.data_ref()
        {
            let size = this.bytes + data.len() as u64;
            if let Some(a) = &this.admission
                && a.ticket.fixed_output.is_none()
                && size.div_ceil(4) > a.ticket.max_output
            {
                this.finish(Outcome::OutputLimit);
                return Poll::Ready(Some(Err(io::ErrorKind::FileTooLarge.into())));
            }
            this.bytes = size;
        }
        let outcome = match &frame {
            Some(Err(_)) => Some(Outcome::Failure),
            _ if frame.is_none() || body.is_end_stream() => Some(if this.lost {
                Outcome::LostAck
            } else {
                Outcome::Success
            }),
            _ => None,
        };
        if let Some(reason) = outcome
            && !this.finish(reason)
        {
            return Poll::Ready(Some(Err(io::Error::other("ledger_storage"))));
        }
        Poll::Ready(frame)
    }
}
