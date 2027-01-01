use super::*;
use h2::{RecvStream, SendStream, server::SendResponse};
use hyper::{HeaderMap, Request};
use tokio::task::JoinSet;
use wire::{Reader, Rpc, delay, send};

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
                if !remote.ip().is_loopback()||clients.len()>=12{continue}
                clients.spawn(connect(stream,s.clone()));
            }
        }
    }
    clients.shutdown().await;
}

async fn connect(tcp: TcpStream, s: Arc<Shared>) {
    let _ = tcp.set_nodelay(true);
    let init = h2::server::Builder::new()
        .max_concurrent_streams(8)
        .max_header_list_size(8192)
        .max_send_buffer_size(32768)
        .initial_window_size(32768)
        .initial_connection_window_size(262144)
        .handshake::<_, Bytes>(tcp);
    let Ok(Ok(mut h2)) = timeout(Duration::from_secs(2), init).await else {
        return;
    };
    let mut jobs = JoinSet::new();
    let mut remaining = 128;
    loop {
        tokio::select! {biased;
            Some(_)=jobs.join_next()=>{},
            incoming=timeout(Duration::from_secs(30),h2.accept())=>{
                let Ok(Some(Ok((req,tx))))=incoming else{break};
                if remaining==0||jobs.len()>=8||!s.live(){break}
                remaining-=1;
                jobs.spawn(serve(req,tx,s.clone()));
                if remaining==0{h2.graceful_shutdown()}
            }
        }
    }
    jobs.shutdown().await;
}

fn deadline(v: &str) -> Rpc<Duration> {
    if !(2..=9).contains(&v.len()) || !v.is_ascii() {
        return Err(3);
    }
    let (value, unit) = v.split_at(v.len() - 1);
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(3);
    }
    let n = value.parse::<u64>().map_err(|_| 3)?;
    Ok(match unit {
        "H" => Duration::from_secs(n * 3600),
        "M" => Duration::from_secs(n * 60),
        "S" => Duration::from_secs(n),
        "m" => Duration::from_millis(n),
        "u" => Duration::from_micros(n),
        "n" => Duration::from_nanos(n),
        _ => return Err(3),
    }
    .min(Duration::from_secs(6)))
}
fn header<'a>(h: &'a HeaderMap, name: &str, default: &'a str) -> Rpc<&'a str> {
    let mut all = h.get_all(name).iter();
    let value = all
        .next()
        .map(|v| v.to_str().map_err(|_| 3))
        .transpose()?
        .unwrap_or(default);
    if all.next().is_some() {
        return Err(3);
    }
    Ok(value)
}
struct Call {
    shape: (bool, bool),
    copies: usize,
    timeout: Duration,
    tag: String,
    fail: bool,
}
impl Call {
    fn parse(req: &Request<RecvStream>, s: &Shared) -> Rpc<Self> {
        let h = req.headers();
        if !s.live()
            || header(h, "authorization", "")?.strip_prefix("Bearer ") != Some(s.ticket.as_str())
        {
            return Err(16);
        }
        if req.method() != "POST"
            || !matches!(
                header(h, "content-type", "")?,
                "application/grpc" | "application/grpc+proto"
            )
            || header(h, "te", "")? != "trailers"
            || header(h, "grpc-encoding", "identity")? != "identity"
            || req.uri().query().is_some()
        {
            return Err(12);
        }
        let method = req
            .uri()
            .path()
            .strip_prefix("/demo.v1.Station/")
            .ok_or(12)?;
        let shape = *s.profile.methods.get(method).ok_or(12)?;
        let timeout = deadline(header(h, "grpc-timeout", "6S")?)?;
        let copies = header(h, "x-copies", if method == "Watch" { "3" } else { "1" })?
            .parse()
            .map_err(|_| 3)?;
        let tag = header(h, "x-station", "demo")?;
        let fail = match header(h, "x-final", "ok")? {
            "ok" => false,
            "unavailable" => true,
            _ => return Err(3),
        };
        if !safe(tag) || !(1..=32).contains(&copies) || (method != "Watch" && copies != 1) {
            return Err(3);
        }
        Ok(Self {
            shape,
            copies,
            timeout,
            tag: tag.into(),
            fail,
        })
    }
    async fn exchange(
        &self,
        s: &Shared,
        reader: &mut Reader,
        rx: &mut RecvStream,
        tx: &mut SendStream<Bytes>,
    ) -> Rpc<()> {
        let mut last = None;
        while let Some(input) = reader.next(rx, &s.profile).await? {
            if !s.live() {
                return Err(16);
            }
            if !self.shape.0 && reader.count > 1 {
                return Err(3);
            }
            // Chat responds before the client's half-close. The other shapes
            // must first establish request cardinality or the last sample.
            if self.shape == (true, true) {
                send(tx, &input).await?;
            } else {
                last = Some(input)
            }
        }
        if reader.count == 0 {
            return Err(3);
        }
        if let Some(data) = last {
            for i in 0..self.copies {
                if i > 0 {
                    delay(tx, s.profile.interval).await?
                }
                if !s.live() {
                    return Err(16);
                }
                send(tx, &data).await?;
            }
        }
        if self.fail {
            return Err(14);
        }
        Ok(())
    }
}
async fn serve(req: Request<RecvStream>, mut respond: SendResponse<Bytes>, s: Arc<Shared>) {
    let config = Call::parse(&req, &s);
    let mut reply = Response::builder()
        .status(200)
        .header("content-type", "application/grpc+proto")
        .header("grpc-accept-encoding", "identity");
    if let Ok(c) = &config {
        reply = reply.header("x-station", &c.tag)
    }
    let Ok(response) = reply.body(()) else { return };
    let Ok(mut tx) = respond.send_response(response, false) else {
        return;
    };
    let mut rx = req.into_body();
    let mut reader = Reader::default();
    let outcome = match config {
        Err(status) => Err(status),
        Ok(c) => match s.slots.try_acquire() {
            Err(_) => Err(8),
            Ok(_permit) => timeout(c.timeout, c.exchange(&s, &mut reader, &mut rx, &mut tx))
                .await
                .unwrap_or(Err(4)),
        },
    };
    let status = outcome.err().unwrap_or(0);
    let mut trailers = HeaderMap::new();
    trailers.insert("grpc-status", u16::from(status).into());
    trailers.insert("x-received", reader.count.into());
    if status != 0 {
        let reason = match status {
            3 => "invalid-message",
            4 => "deadline",
            8 => "limit",
            12 => "unsupported",
            14 => "fixture-unavailable",
            16 => "ticket",
            _ => "cancelled",
        };
        trailers.insert(
            "grpc-message",
            hyper::header::HeaderValue::from_static(reason),
        );
    }
    if tx.send_trailers(trailers).is_err() || status == 1 {
        s.cancelled.fetch_add(1, Ordering::Relaxed);
    } else {
        s.finished.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_units_and_cap() {
        assert_eq!(deadline("50m"), Ok(Duration::from_millis(50)));
        assert_eq!(deadline("50000u"), deadline("50000000n"));
        assert_eq!(deadline("99999999H"), deadline("6S"));
        for v in ["1s", "999999999H", "-1m", "n", "0é"] {
            assert_eq!(deadline(v), Err(3))
        }
    }
}
