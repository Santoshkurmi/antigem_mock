use super::*;
use http_body_util::BodyExt;
use hyper::{
    Request,
    body::{Body, Frame, Incoming},
    service::service_fn,
};
use std::{
    convert::Infallible,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::{task::JoinSet, time::Sleep};

pub(super) async fn listen(listener: TcpListener, s: Arc<Shared>) {
    let mut clients = JoinSet::new();
    let mut lease = s.lease.clone();
    let mut sweep = tokio::time::interval(Duration::from_millis(100));
    loop {
        tokio::select! {biased;
            _=lease.changed()=>break,
            _=sweep.tick()=>if !s.live(){break},
            Some(_)=clients.join_next()=>{},
            accepted=listener.accept()=>{
                let Ok((stream,remote))=accepted else{break};
                if !remote.ip().is_loopback()||clients.len()>=16{continue}
                clients.spawn(connect(stream,s.clone()));
            }
        }
    }
    clients.shutdown().await;
}
async fn request(req: Request<Incoming>, s: Arc<Shared>) -> std::result::Result<Reply, Infallible> {
    let Ok(_slot) = s.slots.try_acquire() else {
        return Ok(error(429, BUSY.0));
    };
    if !s.live() {
        return Ok(error(403, DENY.0));
    }
    let result = timeout(Duration::from_secs(3), fixture::respond(req, &s)).await;
    let reply = result.unwrap_or_else(|_| error(408, "compat_timeout"));
    s.finished.fetch_add(1, Ordering::Relaxed);
    Ok(reply)
}
async fn connect(tcp: TcpStream, s: Arc<Shared>) {
    let _ = tcp.set_nodelay(true);
    let tls = tokio_rustls::TlsAcceptor::from(s.tls.server.clone());
    let Ok(Ok(stream)) = timeout(Duration::from_secs(2), tls.accept(tcp)).await else {
        s.rejected.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let negotiated = stream.get_ref().1.alpn_protocol();
    let handler = s.clone();
    let service = service_fn(move |r| request(r, handler.clone()));
    let limit = Duration::from_secs(30);
    match negotiated {
        Some(b"h2") => {
            s.h2.fetch_add(1, Ordering::Relaxed);
            let conn = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                .max_concurrent_streams(8)
                .max_header_list_size(16384)
                .max_send_buf_size(32768)
                .serve_connection(TokioIo::new(stream), service);
            let _ = timeout(limit, conn).await;
        }
        Some(b"http/1.1") => {
            s.h1.fetch_add(1, Ordering::Relaxed);
            let conn = hyper::server::conn::http1::Builder::new()
                .max_buf_size(16384)
                .serve_connection(TokioIo::new(stream), service);
            let _ = timeout(limit, conn).await;
        }
        _ => {
            s.rejected.fetch_add(1, Ordering::Relaxed);
        }
    }
}
struct Slow {
    owner: Arc<Shared>,
    wait: Pin<Box<Sleep>>,
    remaining: usize,
}
impl Drop for Slow {
    fn drop(&mut self) {
        self.owner.transfers.fetch_sub(1, Ordering::Relaxed);
        if self.remaining != 0 {
            self.owner.cancelled.fetch_add(1, Ordering::Relaxed);
        }
    }
}
impl Body for Slow {
    type Data = Bytes;
    type Error = std::io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::io::Result<Frame<Bytes>>>> {
        if self.remaining == 0 || !self.owner.live() {
            return Poll::Ready(None);
        }
        std::task::ready!(self.wait.as_mut().poll(cx));
        self.wait = Box::pin(tokio::time::sleep(Duration::from_millis(75)));
        self.remaining -= 1;
        Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(&[b'w'; 1024])))))
    }
}
pub(super) fn slow(s: &Arc<Shared>) -> Reply {
    s.transfers.fetch_add(1, Ordering::Relaxed);
    let body = Slow {
        owner: s.clone(),
        wait: Box::pin(tokio::time::sleep(Duration::ZERO)),
        remaining: 24,
    };
    Response::builder()
        .header("content-type", "application/octet-stream")
        .header("cache-control", "no-store")
        .body(body.boxed())
        .expect("fixed slow response")
}
