//! Explicit duplex transports. No outbound connection or remote ICE service.
mod session;
mod wire;
use super::{
    State,
    auth::{self, Channel, Grant, Provider, Scope},
    routes::{Reply, error, full, json_reply},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::{body::Incoming, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, parse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use session::{Profile, Session};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::Notify, time::timeout};
const BAD: Diagnostic = Diagnostic("invalid_realtime_event");
const CLOSED: Diagnostic = Diagnostic("realtime_closed");

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    websocket: bool,
    event_stream: bool,
    ttl_ms: u64,
    jitter_ms: u64,
    reorder: bool,
    drop_frame: Option<u8>,
    window: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    expected: u64,
    policy: Policy,
}
#[derive(Default)]
pub(super) struct Hub {
    revision: u64,
    policy: Policy,
    sessions: BTreeMap<String, Arc<Mutex<Session>>>,
}
impl Hub {
    fn expire(&mut self, now: u64) {
        self.sessions.retain(|_, slot| {
            let mut session = slot.lock().unwrap();
            if now >= session.expires {
                session.closed = true;
                session.disabled.notify_one()
            }
            session.connected || !session.closed
        })
    }
    pub(super) fn retire(&mut self, now: u64, live: impl Fn(u64) -> bool) {
        self.expire(now);
        self.sessions.retain(|_, slot| {
            let mut r = slot.lock().unwrap();
            if live(r.key) {
                return true;
            }
            r.closed = true;
            r.disabled.notify_one();
            false
        })
    }
    fn enabled(&self, profile: Profile) -> bool {
        if profile == Profile::Bedrock {
            self.policy.event_stream
        } else {
            self.policy.websocket
        }
    }
    fn open(
        &mut self,
        key: u64,
        profile: Profile,
        resume: Option<&str>,
        now: u64,
    ) -> Result<Lease> {
        self.expire(now);
        if !self.enabled(profile) {
            return Err(Diagnostic("transport_disabled"));
        }
        if let Some(id) = resume {
            let slot = self.sessions.get(id).ok_or(CLOSED)?;
            let mut r = slot.lock().unwrap();
            if r.closed || r.connected || r.key != key || r.profile != profile {
                return Err(CLOSED);
            }
            r.connected = true;
            return Ok(Lease(slot.clone()));
        }
        if self.sessions.len() >= 32
            || self
                .sessions
                .values()
                .filter(|v| v.lock().unwrap().key == key)
                .count()
                >= 4
        {
            return Err(Diagnostic("realtime_capacity"));
        }
        let id = auth::random_id("rt-")?;
        let slot = Arc::new(Mutex::new(Session::new(
            id.clone(),
            key,
            profile,
            now,
            self.policy.clone(),
        )));
        self.sessions.insert(id, slot.clone());
        Ok(Lease(slot))
    }
}
struct Lease(Arc<Mutex<Session>>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.lock().unwrap().connected = false
    }
}
pub(super) fn control(s: &State, method: &str, data: &[u8]) -> Reply {
    let mut hub = s.realtime.lock().unwrap();
    if method == "POST" {
        let Ok(c) = parse::<Change>(data, Format::Json) else {
            return error(400, "invalid_realtime_policy");
        };
        if c.expected != hub.revision {
            return error(409, "realtime_revision");
        }
        let p = c.policy;
        if !(100..=60000).contains(&p.ttl_ms)
            || p.jitter_ms > 9
            || p.drop_frame.is_some_and(|x| x > 3)
            || p.window > 16
        {
            return error(400, "invalid_realtime_policy");
        }
        hub.policy = p;
        hub.revision += 1;
        for slot in hub.sessions.values() {
            let mut session = slot.lock().unwrap();
            if !hub.enabled(session.profile) {
                session.closed = true;
                session.disabled.notify_one()
            }
        }
    }
    hub.expire(s.clock.now());
    json_reply(
        200,
        json!({"revision":hub.revision,"policy":hub.policy,"sessions":hub.sessions.values().map(|r|r.lock().unwrap().view()).collect::<Vec<_>>()}),
    )
}
pub(super) fn matches(path: &str) -> bool {
    matches!(
        path,
        "/openai/v1/realtime"
            | "/openai/v1/live/sessions"
            | "/gemini/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
            | "/gemini/v1beta/interactions/live"
            | "/cloud/bedrock/us-east-1/model/amazon.nova-sonic-v1:0/invoke-with-bidirectional-stream"
    )
}
pub(super) fn open(s: &Arc<State>, parts: &Parts, body: Incoming) -> Reply {
    let path = parts.uri.path();
    let profile = match path {
        "/openai/v1/realtime" if parts.uri.query() == Some("model=gpt-realtime") => {
            Profile::Realtime
        }
        _ if parts.uri.query().is_some() => return error(400, "invalid_realtime_query"),
        "/openai/v1/live/sessions" => Profile::Live,
        "/gemini/v1beta/interactions/live" => Profile::Interactions,
        _ if path.starts_with("/gemini/ws/") => Profile::Bidi,
        _ if path.starts_with("/cloud/bedrock/") => Profile::Bedrock,
        _ => return error(404, "unknown_profile"),
    };
    let provider = Provider::from_path(path);
    let Some(key) = auth::credential(parts, Channel::Data, provider, false) else {
        return error(401, "invalid_credentials");
    };
    let Some(g) = s.keys.lock().unwrap().lookup(&key) else {
        return error(401, "invalid_credentials");
    };
    if g.provider != provider || g.models.is_some() || g.scopes != Some([Scope::Realtime].into()) {
        return error(403, "realtime_scope");
    }
    for name in [
        "x-mock-resume",
        "x-mock-signing-scope",
        "upgrade",
        "connection",
        "sec-websocket-key",
        "sec-websocket-version",
    ] {
        if parts.headers.get_all(name).iter().count() > 1 {
            return error(400, "duplicate_handshake_field");
        }
    }
    let resume = match parts.headers.get("x-mock-resume") {
        Some(h) => match h.to_str() {
            Ok(id) => Some(id),
            Err(_) => return error(400, "invalid_resume"),
        },
        _ => None,
    };
    let bedrock = profile == Profile::Bedrock;
    let handshake = if bedrock {
        if parts.method != "POST"
            || parts.headers.contains_key("upgrade")
            || parts
                .headers
                .get("content-type")
                .is_none_or(|h| h != "application/vnd.amazon.eventstream")
        {
            return error(415, "event_stream_required");
        }
        let Some(tenant) = &g.hints.account else {
            return error(403, "signer_required");
        };
        if parts
            .headers
            .get("x-mock-signing-scope")
            .and_then(|h| h.to_str().ok())
            != Some(format!("{tenant}/us-east-1/bedrock/aws4_request").as_str())
        {
            return error(403, "signer_required");
        }
        None
    } else {
        if parts.headers.contains_key("content-length")
            || parts.headers.contains_key("transfer-encoding")
        {
            return error(400, "unexpected_body");
        }
        if parts
            .headers
            .get("connection")
            .and_then(|v| v.to_str().ok())
            .is_none_or(|v| !v.eq_ignore_ascii_case("upgrade"))
        {
            return error(400, "websocket_required");
        }
        let request = hyper::Request::from_parts(parts.clone(), ());
        let Ok(reply) =
            tokio_tungstenite::tungstenite::handshake::server::create_response_with_body(
                &request,
                || full(hyper::body::Bytes::new()),
            )
        else {
            return error(400, "websocket_required");
        };
        let Some(upgrade) = parts.extensions.get::<hyper::upgrade::OnUpgrade>().cloned() else {
            return error(400, "websocket_required");
        };
        Some((reply, upgrade))
    };
    let lease = match s
        .realtime
        .lock()
        .unwrap()
        .open(g.id, profile, resume, s.clock.now())
    {
        Ok(r) => r,
        Err(Diagnostic("transport_disabled")) => return error(404, "transport_disabled"),
        Err(e) => return error(409, e.0),
    };
    let state = s.clone();
    let resumed = resume.is_some();
    if let Some((reply, upgrade)) = handshake {
        tokio::spawn(async move {
            if let Ok(Ok(io)) = timeout(Duration::from_secs(4), upgrade).await {
                serve(state, g, lease, wire::Peer::socket(io).await, resumed).await;
            }
        });
        reply
    } else {
        let (peer, reply) = wire::Peer::events(body);
        tokio::spawn(serve(state, g, lease, peer, resumed));
        reply
    }
}

async fn serve(s: Arc<State>, g: Grant, lease: Lease, mut peer: wire::Peer, resume: bool) {
    let (initial, disabled) = {
        let r = lease.0.lock().unwrap();
        (r.greeting(resume), r.disabled.clone())
    };
    let work = async {
        if let Some(v) = initial {
            peer.send(v).await?
        }
        loop {
            let due = {
                let r = lease.0.lock().unwrap();
                if r.closed || r.expires <= s.clock.now() {
                    break;
                }
                r.due()
            };
            let input = tokio::select! {
                biased;
                _=disabled.notified()=>break,
                _=g.revoked.notified()=>break,
                _=s.clock.timer(due,None)=>None,
                v=peer.receive()=>Some(v?),
            };
            if !s.keys.lock().unwrap().is_live(g.id) {
                break;
            }
            let messages = {
                let mut r = lease.0.lock().unwrap();
                let now = s.clock.now();
                if now >= r.expires || r.closed {
                    break;
                }
                match input {
                    Some(v) => r
                        .receive(v, now)
                        .unwrap_or_else(|e| vec![json!({"type":"error","error":{"code":e.0}})]),
                    None => r.emit(now).into_iter().collect(),
                }
            };
            for msg in messages {
                peer.send(msg).await?
            }
        }
        Ok::<(), Diagnostic>(())
    };
    let _ = timeout(Duration::from_secs(90), work).await;
    peer.close().await;
}
