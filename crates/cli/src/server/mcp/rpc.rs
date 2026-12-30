use super::*;

pub(super) struct Route {
    pub scope: Scope,
    pub stdio: bool,
    pub session: String,
    pub modern: bool,
}
pub(super) fn known(method: &str) -> bool {
    matches!(
        method,
        "server/discover"
            | "initialize"
            | "notifications/initialized"
            | "notifications/cancelled"
            | "ping"
            | "tools/list"
            | "tools/call"
            | "resources/list"
            | "resources/templates/list"
            | "resources/read"
            | "resources/subscribe"
            | "resources/unsubscribe"
            | "prompts/list"
            | "prompts/get"
            | "logging/setLevel"
            | "subscriptions/listen"
    )
}
pub(super) fn unsupported(s: &State, id: &Value, version: &str) -> Answer {
    let versions = s.mcp.lock().unwrap().policy.versions.clone();
    let requested =
        if version.len() == 10 && version.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            version
        } else {
            "invalid"
        };
    let mut v = failure(id, -32022, "Unsupported protocol version");
    v["error"]["data"] = json!({"supported":versions,"requested":requested});
    Answer::one(v)
}
fn initialize(s: &State, route: Route, id: &Value, p: &Value) -> Answer {
    if !p["protocolVersion"].is_string()
        || !p["capabilities"].is_object()
        || !p["clientInfo"]["name"].is_string()
        || !p["clientInfo"]["version"].is_string()
    {
        return problem(id, -32602, "Invalid initialization");
    }
    let mut hub = s.mcp.lock().unwrap();
    if !route.stdio && !route.session.is_empty()
        || route.stdio && hub.sessions.contains_key(&route.session)
    {
        return problem(id, -32600, "Already initialized");
    }
    if hub.sessions.len() >= 64 {
        return problem(id, -32000, "Session limit").code(429);
    }
    let token = if route.stdio {
        route.session
    } else {
        let Ok(value) = random_id("mock-mcp-") else {
            return Answer::empty(503);
        };
        value
    };
    let mut session = Session {
        scope: route.scope,
        ready: false,
        caps: Capabilities::new(&p["capabilities"]),
        logging: false,
        expires: Instant::now() + SESSION_TTL,
        seen: BTreeSet::new(),
        subscribed: BTreeSet::new(),
    };
    session.seen.insert(id.to_string());
    hub.sessions.insert(token.clone(), session);
    let mut answer = Answer::one(success(
        id,
        json!({"protocolVersion":LEGACY,"capabilities":hub.policy.caps(),
        "serverInfo":INFO_VALUE(),"instructions":"Only synthetic inputs are permitted."}),
        false,
    ));
    if !route.stdio {
        answer.session = Some(token)
    }
    answer
}
fn client(hub: &mut Hub, route: Route, p: &Value) -> Option<Peer> {
    let (caps, log) = if route.modern {
        (
            Capabilities::new(&p["_meta"][CAPS]),
            log_enabled(&p["_meta"][LEVEL]),
        )
    } else {
        let session = hub.sessions.get_mut(&route.session)?;
        if session.scope != route.scope {
            return None;
        }
        session.expires = Instant::now() + SESSION_TTL;
        (session.caps.clone(), session.logging)
    };
    Some(Peer {
        tenant: route.scope,
        stdio: route.stdio,
        modern: route.modern,
        session: route.session,
        policy: hub.policy.clone(),
        epoch: hub.epoch,
        log,
        caps,
    })
}
pub(super) fn legacy_transport(
    s: &Arc<State>,
    scope: Scope,
    session: Option<&str>,
    method: &str,
) -> Answer {
    let Some(token) = session else {
        return Answer::empty(400);
    };
    let mut hub = s.mcp.lock().unwrap();
    hub.expire();
    let route = Route {
        scope,
        stdio: false,
        session: token.into(),
        modern: false,
    };
    let Some(peer) = client(&mut hub, route, &Value::Null) else {
        return Answer::empty(404);
    };
    if method == "DELETE" {
        hub.sessions.remove(token);
        return Answer::empty(204);
    }
    if method != "GET" || !peer.policy.subscriptions || !hub.sessions[token].ready {
        return Answer::empty(405);
    }
    drop(hub);
    subscriptions::listen(s, peer, &Value::Null, &Value::Null)
}
pub(super) struct Ticket {
    pub s: Arc<State>,
    key: String,
    canceled: Arc<AtomicBool>,
}
impl Ticket {
    pub fn take(s: &Arc<State>, peer: &Peer, id: &Value, p: &Value) -> Option<Self> {
        let mut hub = s.mcp.lock().unwrap();
        let token = p["_meta"].get("progressToken").map(|t| peer.ident(t));
        let key = peer.ident(id);
        if hub.active.len() >= 64
            || hub.active.contains_key(&key)
            || token.is_some() && hub.active.values().any(|(_, p)| p == &token)
        {
            return None;
        }
        let canceled = Arc::default();
        hub.active
            .insert(key.clone(), (Arc::clone(&canceled), token));
        Some(Self {
            s: s.clone(),
            key,
            canceled,
        })
    }
    pub fn canceled(&self) -> bool {
        self.canceled.load(Ordering::Acquire)
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        self.s.mcp.lock().unwrap().active.remove(&self.key);
    }
}
fn notification(hub: &mut Hub, peer: &Peer, method: &str, p: &Value) -> Answer {
    match method {
        "notifications/initialized" if !peer.modern => {
            hub.sessions.get_mut(&peer.session).expect("bound").ready = true;
        }
        "notifications/cancelled" => {
            if !valid_id(&p["requestId"]) {
                return Answer::empty(400);
            }
            if let Some((canceled, _)) = hub.active.get(&peer.ident(&p["requestId"])) {
                canceled.store(true, Ordering::Release)
            }
        }
        _ => return Answer::empty(400),
    }
    Answer::empty(202)
}
pub(super) fn dispatch(s: &Arc<State>, route: Route, body: Value) -> Answer {
    if body["jsonrpc"] != "2.0" || body.get("id").is_some_and(|v| !valid_id(v)) {
        return problem(&Value::Null, -32600, "Invalid Request").code(400);
    }
    let id = &body["id"];
    let method = body["method"].as_str().unwrap_or("");
    let p = &body["params"];
    if body.get("params").is_some() && !p.is_object() {
        return problem(id, -32602, "Invalid params");
    }
    let mut hub = s.mcp.lock().unwrap();
    hub.expire();
    if !hub.policy.accepts(&route.scope) {
        return problem(id, -32000, "Server scope denied").code(403);
    }
    let rev = if route.modern { CURRENT } else { LEGACY };
    if !hub.policy.enabled(rev) {
        drop(hub);
        return unsupported(s, id, rev).code(400);
    }
    if route.modern && body.get("id").is_some() {
        if p["_meta"][VERSION] != CURRENT {
            drop(hub);
            return unsupported(s, id, p["_meta"][VERSION].as_str().unwrap_or("")).code(400);
        }
        if !p["_meta"][CAPS].is_object() {
            return problem(id, -32602, "Missing client capabilities");
        }
    }
    if let Some(v) = p["_meta"].get("progressToken")
        && !valid_id(v)
    {
        return problem(id, -32602, "Invalid progress token");
    }
    hub.record(method, route.modern);
    if body.get("method").is_none() {
        if route.modern
            || body.get("id").is_none()
            || body.get("result").is_some() == body.get("error").is_some()
        {
            return problem(id, -32600, "Invalid response").code(400);
        }
        let Some(peer) = client(&mut hub, route, p) else {
            return Answer::empty(404);
        };
        return calls::deliver(&mut hub, &peer, id, &body);
    }
    if method.is_empty() || body.get("result").is_some() || body.get("error").is_some() {
        return problem(id, -32600, "Invalid Request").code(400);
    }
    if method == "initialize" && !route.modern && valid_id(id) {
        drop(hub);
        return initialize(s, route, id, p);
    }
    let stdio = route.stdio;
    let missing = route.session.is_empty();
    let Some(peer) = client(&mut hub, route, p) else {
        return problem(id, -32000, "Initialize a session").code(if stdio || missing {
            400
        } else {
            404
        });
    };
    if body.get("id").is_none() {
        return notification(&mut hub, &peer, method, p);
    }
    if !peer.modern {
        let session = hub.sessions.get_mut(&peer.session).expect("bound");
        if !session.ready && method != "ping" {
            return problem(id, -32000, "Session not ready");
        }
        if session.seen.len() >= 1024 {
            return problem(id, -32000, "Session request limit");
        }
        if !session.seen.insert(id.to_string()) {
            return problem(id, -32600, "Duplicate request id");
        }
    }
    if hub.active.contains_key(&peer.ident(id)) {
        return problem(id, -32600, "Duplicate request id");
    }
    if !peer.stdio && method == "tools/call" && std::mem::take(&mut hub.cut_next) {
        let (tx, answer) = Answer::stream();
        let _ = tx.try_send(Packet::Cut);
        return answer;
    }
    drop(hub);
    match method {
        "tools/call" => calls::call(s, peer, id, p),
        "subscriptions/listen" if peer.modern && peer.policy.subscriptions => {
            subscriptions::listen(s, peer, id, p)
        }
        _ => match methods::answer(s, &peer, method, p) {
            Ok(data) => Answer::one(success(id, data, peer.modern)),
            Err((code, why)) => problem(id, code, why).code(if code == -32601 && peer.modern {
                404
            } else {
                200
            }),
        },
    }
}
