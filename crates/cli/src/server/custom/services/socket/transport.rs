use super::*;
use crate::server::auth::{self, Channel};
use tokio_tungstenite::tungstenite::handshake::server::create_response_with_body;

struct Start {
    id: String,
    notify: Arc<Notify>,
    records: Vec<Value>,
}

impl Hub {
    fn connect(
        &mut self,
        grant: &Grant,
        service: &str,
        profile: Arc<Profile>,
        now: u64,
        resume: Option<(&str, u64)>,
    ) -> Result<Start> {
        let key = grant.id;
        let run = grant.hints.run.as_deref().unwrap_or("main");
        let actor = grant.hints.actor.as_deref().unwrap_or("default");
        let mut records = vec![];
        let id = if let Some((id, cursor)) = resume {
            let session = self
                .sessions
                .get_mut(id)
                .filter(|s| {
                    s.key == key
                        && s.run == run
                        && s.actor == actor
                        && s.service == service
                        && s.expires > now
                        && s.closed.is_none()
                })
                .ok_or(SCOPE)?;
            if session.connected || cursor < session.acked || cursor > session.sequence {
                return Err(STALE);
            }
            let retained = session
                .history
                .iter()
                .filter(|v| v["sequence"].as_u64().is_some_and(|n| n > cursor))
                .collect::<Vec<_>>();
            if retained.len() as u64 != session.sequence - cursor {
                return Err(STALE);
            }
            records.push(
                json!({"type":"resumed","session":id,"cursor":cursor,"replay":retained.len()}),
            );
            records.extend(retained.into_iter().cloned());
            for entry in &session.history {
                if entry["sequence"]
                    .as_u64()
                    .is_some_and(|n| n > session.acked && n <= cursor)
                    && let Some(event) = entry["id"].as_str().filter(|v| v.starts_with("evt-"))
                {
                    if self.confirmed.len() >= 512 {
                        self.confirmed.pop_front();
                    }
                    self.confirmed.push_back((id.into(), event.into()));
                }
            }
            session.connected = true;
            session.acked = cursor;
            session.heartbeat = now + profile.spec.heartbeat_ms;
            id.to_string()
        } else {
            if self.sessions.len() >= 32 {
                return Err(FULL);
            }
            let id = random_id("ws-")?;
            records.push(json!({"type":"connected","session":id,"protocol":profile.spec.protocol,"window":profile.spec.window}));
            self.sessions.insert(
                id.clone(),
                Connection {
                    key,
                    run: run.into(),
                    actor: actor.into(),
                    service: service.to_owned(),
                    expires: now + profile.spec.ttl_ms,
                    heartbeat: now + profile.spec.heartbeat_ms,
                    profile,
                    connected: true,
                    closed: None,
                    notify: Arc::new(Notify::new()),
                    blocked: BTreeSet::new(),
                    rooms: BTreeSet::new(),
                    pending: vec![],
                    history: VecDeque::new(),
                    sequence: 0,
                    acked: 0,
                    turn: 0,
                    seen: VecDeque::new(),
                },
            );
            id
        };
        self.record(
            &id,
            now,
            "control",
            if resume.is_some() {
                "resumed"
            } else {
                "connected"
            },
            None,
            0,
        );
        Ok(Start {
            id: id.clone(),
            notify: self.sessions[&id].notify.clone(),
            records,
        })
    }
    fn message(&mut self, id: &str, wire: &str, now: u64) -> Result<String> {
        let p = self.sessions.get_mut(id).ok_or(MISS)?;
        if p.closed.is_some() || p.expires <= now {
            return Err(SCOPE);
        }
        if let Some(response) = p.profile.spec.text.get(wire) {
            let result = response.clone();
            self.record(id, now, "in", "text", None, wire.len());
            return Ok(result);
        }
        let input: Input = parse(wire.as_bytes(), Format::Json)?;
        let reply = match input {
            Input::Subscribe { room } => {
                if p.blocked.contains(&room) || !p.profile.spec.rooms.contains(&room) {
                    return Err(Diagnostic("room_denied"));
                }
                p.rooms.insert(room.clone());
                json!({"type":"subscribed","room":room})
            }
            Input::Unsubscribe { room } => {
                if !p.rooms.contains(&room) {
                    return Err(Diagnostic("room_denied"));
                }
                p.remove_room(&room);
                json!({"type":"unsubscribed","room":room})
            }
            Input::Ack { sequence } => {
                if sequence < p.acked || sequence > p.sequence {
                    return Err(Diagnostic("invalid_ack"));
                }
                for record in &p.history {
                    if record["sequence"]
                        .as_u64()
                        .is_some_and(|n| n > p.acked && n <= sequence)
                        && let Some(event) = record["id"].as_str().filter(|s| s.starts_with("evt-"))
                    {
                        if self.confirmed.len() >= 512 {
                            self.confirmed.pop_front();
                        }
                        self.confirmed.push_back((id.into(), event.into()));
                    }
                }
                p.acked = sequence;
                json!({"type":"acknowledged","sequence":sequence})
            }
            Input::Publish {
                event,
                data,
                room,
                id: command,
            } => {
                if !safe(&command) || room.as_ref().is_some_and(|r| !p.rooms.contains(r)) {
                    return Err(SCOPE);
                }
                let fingerprint = hash(wire.as_bytes());
                if let Some((_, previous)) = p.seen.iter().find(|(k, _)| *k == command) {
                    if *previous != fingerprint {
                        return Err(Diagnostic("command_conflict"));
                    }
                    return Ok(json!({"type":"accepted","id":command,"duplicate":true}).to_string());
                }
                let (output, body, target, timing) =
                    p.profile
                        .apply(&p.service, &event, &data, p.turn + 1, now)?;
                let service = p.service.clone();
                let room = if matches!(target, Target::Room) {
                    Some(room.ok_or(SCOPE)?)
                } else {
                    None
                };
                let recipient = matches!(target, Target::Sender).then_some(id);
                let ids = self.targets(&service, recipient, room.as_deref(), now)?;
                let receipt = self.queue(ids, &output, body, room, timing, now)?;
                let p = self.sessions.get_mut(id).ok_or(MISS)?;
                p.turn += 1;
                p.seen.push_back((command.clone(), fingerprint));
                if p.seen.len() > 64 {
                    p.seen.pop_front();
                }
                json!({"type":"accepted","id":command,"delivery":receipt})
            }
        };
        self.record(
            id,
            now,
            "in",
            reply["type"].as_str().unwrap_or("message"),
            None,
            wire.len(),
        );
        Ok(reply.to_string())
    }
}

fn prepare(
    s: &Arc<State>,
    parts: &Parts,
) -> Result<(Reply, hyper::upgrade::OnUpgrade, Grant, Start)> {
    if parts.method != "GET"
        || parts.uri.query().is_some()
        || parts.headers.contains_key("content-length")
        || parts.headers.contains_key("transfer-encoding")
        || parts.headers.contains_key("x-mock-service-key")
    {
        return Err(INVALID_SOCKET);
    }
    for name in [
        "authorization",
        "upgrade",
        "connection",
        "sec-websocket-key",
        "sec-websocket-version",
        "sec-websocket-protocol",
        "x-mock-run",
        "x-mock-actor",
        "x-mock-resume",
        "x-mock-cursor",
    ] {
        if parts.headers.get_all(name).iter().count() > 1 {
            return Err(INVALID_SOCKET);
        }
    }
    let header = |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok());
    if !header("connection").is_some_and(|v| v.eq_ignore_ascii_case("upgrade"))
        || !header("sec-websocket-key")
            .and_then(|s| STANDARD.decode(s).ok())
            .is_some_and(|v| v.len() == 16)
    {
        return Err(INVALID_SOCKET);
    }
    let (service, path) = parts
        .uri
        .path()
        .strip_prefix(PREFIX)
        .and_then(|p| p.split_once('/'))
        .ok_or(MISS)?;
    let protocols = header("sec-websocket-protocol")
        .ok_or(INVALID_SOCKET)?
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>();
    let Some(protocol) = protocols.first() else {
        return Err(INVALID_SOCKET);
    };
    if parts.headers.contains_key("x-api-key")
        || parts.headers.contains_key("x-goog-api-key")
        || parts.headers.contains_key("cookie")
    {
        return Err(SCOPE);
    }
    let key = match protocols.as_slice() {
        [_] => auth::credential(parts, Channel::Data, None, false)
            .ok_or(Diagnostic("invalid_credentials"))?,
        [_, value] | [_, value, _]
            if !parts.headers.contains_key("authorization")
                && parts.headers.contains_key("origin") =>
        {
            value.to_string()
        }
        _ => return Err(INVALID_SOCKET),
    };
    let mut grant = s
        .keys
        .lock()
        .unwrap()
        .lookup(&key)
        .ok_or(Diagnostic("invalid_credentials"))?;
    if grant.scopes != Some([Scope::Service].into())
        || grant.models.is_some()
        || grant.provider.is_some()
    {
        return Err(SCOPE);
    }
    for (k, field) in [
        ("x-mock-run", &mut grant.hints.run),
        ("x-mock-actor", &mut grant.hints.actor),
    ] {
        if parts.headers.contains_key(k) {
            *field = Some(
                header(k)
                    .filter(|v| safe(v))
                    .ok_or(INVALID_SOCKET)?
                    .to_owned(),
            )
        }
    }
    let mut registry = s.services.as_ref().ok_or(MISS)?.lock().unwrap();
    let profile = registry
        .active
        .as_ref()
        .and_then(|p| p.socket_profiles.get(service))
        .filter(|p| p.spec.path[1..] == *path)
        .ok_or(MISS)?
        .clone();
    if profile.spec.protocol != *protocol
        || grant.hints.account.as_ref() != Some(&profile.spec.auth)
    {
        return Err(SCOPE);
    }
    let resume = match (header("x-mock-resume"), header("x-mock-cursor")) {
        (Some(session), Some(number)) if protocols.len() == 1 => {
            Some((session, number.parse::<u64>().map_err(|_| STALE)?))
        }
        (None, None) if protocols.len() == 3 => {
            let (id, n) = protocols[2]
                .strip_prefix("resume.")
                .and_then(|v| v.split_once('.'))
                .ok_or(STALE)?;
            Some((id, n.parse::<u64>().map_err(|_| STALE)?))
        }
        (None, None) => None,
        _ => return Err(STALE),
    };
    let request = hyper::Request::from_parts(parts.clone(), ());
    let mut reply =
        create_response_with_body(&request, || full(Bytes::new())).map_err(|_| INVALID_SOCKET)?;
    reply.headers_mut().insert(
        "sec-websocket-protocol",
        protocol.parse().map_err(|_| INVALID_SOCKET)?,
    );
    let upgrade = parts
        .extensions
        .get::<hyper::upgrade::OnUpgrade>()
        .cloned()
        .ok_or(INVALID_SOCKET)?;
    let start = registry
        .sockets
        .connect(&grant, service, profile, s.clock.now(), resume)?;
    Ok((reply, upgrade, grant, start))
}

pub(in crate::server) fn open(s: &Arc<State>, parts: &Parts) -> Reply {
    let (reply, upgrade, g, start) = match prepare(s, parts) {
        Ok(v) => v,
        Err(Diagnostic("invalid_credentials")) => return error(401, "invalid_credentials"),
        Err(e) => return failure(e),
    };
    let state = s.clone();
    tokio::spawn(async move {
        if let Ok(Ok(io)) = timeout(Duration::from_secs(4), upgrade).await {
            let config = WebSocketConfig::default()
                .read_buffer_size(8192)
                .write_buffer_size(0)
                .max_write_buffer_size(32768)
                .max_message_size(Some(16384))
                .max_frame_size(Some(16384));
            let mut socket =
                WebSocketStream::from_raw_socket(TokioIo::new(io), Role::Server, Some(config))
                    .await;
            let code = timeout(
                Duration::from_secs(3600),
                serve(&state, &g, &start, &mut socket),
            )
            .await
            .unwrap_or(1001);
            let _ = timeout(
                Duration::from_millis(200),
                socket.close(Some(CloseFrame {
                    code: code.into(),
                    reason: "fixture".into(),
                })),
            )
            .await;
        }
        let mut registry = state.services.as_ref().unwrap().lock().unwrap();
        if let Some(p) = registry.sockets.sessions.get_mut(&start.id) {
            p.connected = false;
        }
        registry.sockets.record(
            &start.id,
            state.clock.now(),
            "control",
            "disconnected",
            None,
            0,
        );
    });
    reply
}

type Wire = WebSocketStream<TokioIo<hyper::upgrade::Upgraded>>;
async fn send(socket: &mut Wire, message: Message) -> bool {
    matches!(
        timeout(Duration::from_millis(1200), socket.send(message)).await,
        Ok(Ok(()))
    )
}

async fn serve(state: &State, g: &Grant, start: &Start, socket: &mut Wire) -> u16 {
    let registry = state.services.as_ref().unwrap();
    let id = &start.id;
    for record in &start.records {
        if !send(socket, Message::text(record.to_string())).await {
            return 1011;
        }
    }
    loop {
        if state.stopping.load(Ordering::Acquire) {
            return 1001;
        }
        if !state.keys.lock().unwrap().is_live(g.id) {
            return 1008;
        }
        let now = state.clock.now();
        let (due, ping, event) = {
            let mut book = registry.lock().unwrap();
            let Some(p) = book.sockets.sessions.get_mut(id) else {
                return 1001;
            };
            if let Some(code) = p.closed {
                return code;
            }
            if p.expires <= now {
                p.close(1008);
                return 1008;
            }
            let ping = now >= p.heartbeat;
            if ping {
                p.heartbeat = now + p.profile.spec.heartbeat_ms;
            }
            (p.next_time(), ping, p.emit(now))
        };
        if ping {
            if !send(socket, Message::Ping(Bytes::from_static(b"tick"))).await {
                return 1011;
            }
            registry
                .lock()
                .unwrap()
                .sockets
                .record(id, now, "control", "ping", None, 4);
        }
        if let Some((record, twice, close)) = event {
            let text = record.to_string();
            for _ in 0..if twice { 2 } else { 1 } {
                if !send(socket, Message::text(text.clone())).await {
                    return 1011;
                }
                registry.lock().unwrap().sockets.record(
                    id,
                    now,
                    "out",
                    record["event"].as_str().unwrap_or("event"),
                    record["id"].as_str(),
                    text.len(),
                );
            }
            if close {
                return 4001;
            }
            continue;
        }
        let message = tokio::select! {
            biased;
            _=start.notify.notified()=>continue,
            _=g.revoked.notified()=>return 1008,
            _=state.clock.timer(due,None)=>continue,
            input=socket.next()=>input,
        };
        let now = state.clock.now();
        if !state.keys.lock().unwrap().is_live(g.id) {
            return 1008;
        }
        let result = match message {
            None | Some(Ok(Message::Close(_))) => return 1000,
            Some(Err(_)) => return 1002,
            Some(Ok(Message::Text(text))) => {
                let result = registry.lock().unwrap().sockets.message(id, &text, now);
                Message::text(
                    result.unwrap_or_else(|e| json!({"type":"error","code":e.0}).to_string()),
                )
            }
            Some(Ok(Message::Binary(data))) => {
                let mut book = registry.lock().unwrap();
                if !book
                    .sockets
                    .sessions
                    .get(id)
                    .is_some_and(|p| p.profile.spec.binary && p.closed.is_none())
                    || data.len() > LIMIT_BODY
                {
                    return 1003;
                }
                book.sockets
                    .record(id, now, "in", "binary", None, data.len());
                Message::Binary(data)
            }
            Some(Ok(Message::Ping(payload))) => {
                registry.lock().unwrap().sockets.record(
                    id,
                    now,
                    "control",
                    "peer_ping",
                    None,
                    payload.len(),
                );
                Message::Pong(payload)
            }
            Some(Ok(Message::Pong(_))) => {
                registry
                    .lock()
                    .unwrap()
                    .sockets
                    .record(id, now, "control", "pong", None, 0);
                continue;
            }
            _ => return 1002,
        };
        let size = result.len();
        if !send(socket, result).await {
            return 1011;
        }
        registry
            .lock()
            .unwrap()
            .sockets
            .record(id, now, "out", "reply", None, size);
    }
}
