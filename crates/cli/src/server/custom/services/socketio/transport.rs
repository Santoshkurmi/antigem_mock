use super::*;
use hub::{ScopeKey, Transport};
use hyper_util::rt::TokioIo;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{handshake::server::create_response_with_body, protocol::Role},
};

type Wire = WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>;
fn service(path: &str) -> Option<&str> {
    let name = path
        .strip_prefix(PREFIX)?
        .trim_end_matches('/')
        .strip_suffix("/socket.io")?;
    (safe(name) && !path.ends_with("//")).then_some(name)
}
pub(in crate::server) fn matches(s: &State, path: &str) -> bool {
    let Some(name) = service(path) else {
        return false;
    };
    s.services.as_ref().is_some_and(|b| {
        b.lock()
            .unwrap()
            .active
            .as_ref()
            .is_some_and(|p| p.io_profiles.contains_key(name))
    })
}
fn options(parts: &Parts, transport: &str) -> Result<Option<String>> {
    if [
        "cookie",
        "x-mock-service-key",
        "x-api-key",
        "x-goog-api-key",
        "content-encoding",
    ]
    .iter()
    .any(|k| parts.headers.contains_key(*k))
    {
        return Err(DENIED);
    }
    let mut query = BTreeMap::new();
    for (k, v) in form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes()) {
        if !matches!(k.as_ref(), "EIO" | "transport" | "sid" | "b64" | "t")
            || !safe(&v)
            || query.insert(k, v).is_some()
        {
            return Err(BAD_PACKET);
        }
    }
    if query.get("EIO").is_none_or(|v| v != "4")
        || query.get("transport").is_none_or(|v| v != transport)
        || query.get("b64").is_some_and(|v| v != "1")
    {
        return Err(VERSION);
    }
    Ok(query.remove("sid").map(|s| s.into_owned()))
}
fn prepare(s: &State, g: &Grant, parts: &Parts) -> Result<(ScopeKey, Arc<Profile>)> {
    let name = service(parts.uri.path()).ok_or(GONE)?;
    let b = book(s)?.lock().unwrap();
    if !b.journeys.can_read(g) {
        return Err(DENIED);
    }
    let profile = b
        .active
        .as_ref()
        .and_then(|p| p.io_profiles.get(name))
        .ok_or(GONE)?
        .clone();
    Ok((ScopeKey::new(name, g, b.revision, &profile)?, profile))
}
fn book(s: &State) -> Result<&std::sync::Mutex<Registry>> {
    s.services.as_ref().ok_or(GONE)
}
fn plain(body: String) -> Reply {
    Response::builder()
        .status(200)
        .header("content-type", "text/plain; charset=UTF-8")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(full(Bytes::from(body)))
        .unwrap()
}
struct Waiting<'a> {
    s: &'a State,
    id: &'a str,
}
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(book) = &self.s.services
            && let Some(e) = book.lock().unwrap().io.engines.get_mut(self.id)
        {
            e.polling = false
        }
    }
}
async fn read_poll(s: &State, scope: &ScopeKey, sid: &str) -> Result<Reply> {
    let registry = book(s)?;
    let notify = {
        let mut b = registry.lock().unwrap();
        let session = b.io.engine(sid, scope)?;
        if session.polling || session.transport == Transport::WebSocket {
            return Err(STALE);
        }
        session.polling = true;
        session.notify.clone()
    };
    let _waiting = Waiting { s, id: sid };
    loop {
        if !s.keys.lock().unwrap().is_live(scope.key) {
            return Err(DENIED);
        }
        let frames = registry.lock().unwrap().io.output(sid, scope, false)?;
        if !frames.is_empty() {
            let packet = frames
                .iter()
                .map(Frame::polling)
                .collect::<Vec<_>>()
                .join("\x1e");
            return Ok(plain(packet));
        }
        tokio::select! {_=notify.notified()=>(),_=tokio::time::sleep(Duration::from_millis(20))=>()}
    }
}
async fn handle(s: &State, g: &Grant, parts: &Parts, raw: &[u8]) -> Result<Reply> {
    let sid = options(parts, "polling")?;
    let (scope, profile) = prepare(s, g, parts)?;
    let registry = book(s)?;
    match (parts.method.as_str(), sid) {
        ("GET", None) if raw.is_empty() => {
            let mut b = registry.lock().unwrap();
            if b.revision != scope.revision {
                return Err(STALE);
            }
            let (_, open) = b.io.start(scope, profile, false)?;
            Ok(plain(open))
        }
        ("GET", Some(sid)) if raw.is_empty() => read_poll(s, &scope, &sid).await,
        ("POST", Some(sid)) => {
            if parts.headers.get_all("content-type").iter().count() != 1
                || !parts
                    .headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| {
                        v.split(';')
                            .next()
                            .is_some_and(|v| v.trim().eq_ignore_ascii_case("text/plain"))
                    })
            {
                return Err(BAD_PACKET);
            }
            let frames = wire::polling(raw)?;
            registry
                .lock()
                .unwrap()
                .io
                .receive(&sid, &scope, frames, false)?;
            Ok(plain("ok".to_owned()))
        }
        _ => Err(BAD_PACKET),
    }
}
pub(in crate::server) async fn poll(s: &State, g: &Grant, parts: &Parts, raw: &[u8]) -> Reply {
    handle(s, g, parts, raw).await.unwrap_or_else(reject)
}
struct Start {
    sid: String,
    scope: ScopeKey,
    open: Option<String>,
    notify: Arc<Notify>,
}
fn handshake(s: &State, parts: &Parts) -> Result<(Reply, hyper::upgrade::OnUpgrade, Start)> {
    if parts.method != "GET"
        || parts.headers.contains_key("content-length")
        || parts.headers.contains_key("transfer-encoding")
        || parts.headers.contains_key("sec-websocket-protocol")
    {
        return Err(BAD_PACKET);
    }
    for k in [
        "authorization",
        "connection",
        "upgrade",
        "sec-websocket-version",
        "sec-websocket-key",
        "x-mock-run",
        "x-mock-actor",
        "x-mock-version",
    ] {
        if parts.headers.get_all(k).iter().count() > 1 {
            return Err(BAD_PACKET);
        }
    }
    let header = |key: &str| parts.headers.get(key).and_then(|v| v.to_str().ok());
    if !header("sec-websocket-key")
        .and_then(|v| STANDARD.decode(v).ok())
        .is_some_and(|v| v.len() == 16)
        || !header("connection").is_some_and(|v| v.eq_ignore_ascii_case("upgrade"))
    {
        return Err(BAD_PACKET);
    }
    let sid = options(parts, "websocket")?;
    let key = auth::credential(parts, Channel::Data, None, false)
        .ok_or(Diagnostic("invalid_credentials"))?;
    let mut grant = s
        .keys
        .lock()
        .unwrap()
        .lookup(&key)
        .ok_or(Diagnostic("invalid_credentials"))?;
    for (k, slot) in [
        ("x-mock-run", &mut grant.hints.run),
        ("x-mock-actor", &mut grant.hints.actor),
    ] {
        if parts.headers.contains_key(k) {
            *slot = Some(header(k).filter(|v| safe(v)).ok_or(BAD_PACKET)?.to_owned())
        }
    }
    grant.expected = header("x-mock-version")
        .map(str::parse)
        .transpose()
        .map_err(|_| STALE)?;
    let (scope, profile) = prepare(s, &grant, parts)?;
    let request = hyper::Request::from_parts(parts.clone(), ());
    let reply =
        create_response_with_body(&request, || full(Bytes::new())).map_err(|_| BAD_PACKET)?;
    let upgrade = parts
        .extensions
        .get::<hyper::upgrade::OnUpgrade>()
        .ok_or(BAD_PACKET)?
        .clone();
    let mut b = book(s)?.lock().unwrap();
    if b.revision != scope.revision {
        return Err(STALE);
    }
    let (sid, open) = if let Some(sid) = sid {
        let e = b.io.engine(&sid, &scope)?;
        if e.transport != Transport::Poll {
            return Err(STALE);
        }
        e.transport = Transport::Probing;
        (sid, None)
    } else {
        let (sid, packet) = b.io.start(scope.clone(), profile, true)?;
        (sid, Some(packet))
    };
    let notify = b.io.engine(&sid, &scope)?.notify.clone();
    Ok((
        reply,
        upgrade,
        Start {
            sid,
            scope,
            open,
            notify,
        },
    ))
}
pub(in crate::server) fn open(s: &Arc<State>, parts: &Parts) -> Reply {
    let (reply, upgrade, start) = match handshake(s, parts) {
        Ok(v) => v,
        Err(e) => return reject(e),
    };
    let state = s.clone();
    tokio::spawn(async move {
        if let Ok(Ok(io)) = timeout(Duration::from_secs(3), upgrade).await {
            let mut wire =
                WebSocketStream::from_raw_socket(TokioIo::new(io), Role::Server, Some(config()))
                    .await;
            let _ = serve(&state, &start, &mut wire).await;
            let _ = timeout(Duration::from_millis(120), wire.close(None)).await;
        }
        let mut b = state.services.as_ref().unwrap().lock().unwrap();
        if let Some(e) = b.io.engines.get_mut(&start.sid)
            && e.transport == Transport::Probing
        {
            e.transport = Transport::Poll;
            e.probe_ready = false;
            e.notify.notify_waiters();
            b.io.note(&start.sid, "probe_aborted", "", "", 0);
        } else {
            b.io.close(&start.sid, true)
        }
    });
    reply
}
pub(super) fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(8192)
        .write_buffer_size(0)
        .max_write_buffer_size(65536)
        .max_message_size(Some(MAX_TEXT + 128))
        .max_frame_size(Some(MAX_TEXT + 128))
}
async fn send(w: &mut Wire, data: Message) -> Result<()> {
    timeout(Duration::from_secs(1), w.send(data))
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| GONE)
}
async fn expect(w: &mut Wire, value: &str) -> Result<()> {
    if !matches!(timeout(Duration::from_secs(3),w.next()).await,Ok(Some(Ok(Message::Text(v))))if v==value)
    {
        return Err(BAD_PACKET);
    }
    Ok(())
}
async fn serve(s: &State, start: &Start, wire: &mut Wire) -> Result<()> {
    let registry = book(s)?;
    let Start {
        sid,
        scope,
        open,
        notify,
    } = start;
    if let Some(packet) = open {
        send(wire, Message::text(packet.clone())).await?
    } else {
        expect(wire, "2probe").await?;
        send(wire, Message::text("3probe")).await?;
        {
            let mut b = registry.lock().unwrap();
            b.io.engine(sid, scope)?.probe_ready = true;
            notify.notify_waiters();
            b.io.note(sid, "probe", "", "", 6)
        }
        expect(wire, "5").await?;
        let mut b = registry.lock().unwrap();
        let e = b.io.engine(sid, scope)?;
        e.transport = Transport::WebSocket;
        e.probe_ready = false;
        notify.notify_waiters();
        b.io.note(sid, "upgrade", "", "websocket", 1)
    }
    loop {
        if s.stopping.load(std::sync::atomic::Ordering::Acquire)
            || !s.keys.lock().unwrap().is_live(scope.key)
        {
            return Err(DENIED);
        }
        let output = registry.lock().unwrap().io.output(sid, scope, true)?;
        for frame in output {
            send(wire, frame.into_ws()).await?;
        }
        let packet = tokio::select! {
            v=wire.next()=>match v{
                Some(Ok(Message::Text(s)))=>Frame::Text(s.to_string()),
                Some(Ok(Message::Binary(v)))=>Frame::Binary(v.to_vec()),
                Some(Ok(Message::Ping(v)))=>{send(wire,Message::Pong(v)).await?;continue},
                Some(Ok(Message::Pong(_)))=>continue,
                _=>break
            },
            _=notify.notified()=>continue,
            _=tokio::time::sleep(Duration::from_millis(20))=>continue
        };
        if !s.keys.lock().unwrap().is_live(scope.key) {
            return Err(DENIED);
        }
        if !registry
            .lock()
            .unwrap()
            .io
            .receive(sid, scope, vec![packet], true)?
        {
            break;
        }
    }
    Ok(())
}
