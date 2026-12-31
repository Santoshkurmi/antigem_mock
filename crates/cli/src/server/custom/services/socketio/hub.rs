use super::*;
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ScopeKey {
    pub key: u64,
    pub service: String,
    pub run: String,
    pub actor: String,
    pub revision: u64,
}
impl ScopeKey {
    pub fn new(service: &str, g: &Grant, revision: u64, profile: &Profile) -> Result<Self> {
        if g.scopes != Some([Scope::Service].into())
            || g.models.is_some()
            || g.provider.is_some()
            || g.hints.account.as_ref() != Some(&profile.auth)
            || g.expected.is_some_and(|v| v != revision)
        {
            return Err(DENIED);
        }
        Ok(Self {
            key: g.id,
            service: service.into(),
            run: g.hints.run.clone().unwrap_or_else(|| "main".into()),
            actor: g.hints.actor.clone().unwrap_or_else(|| "default".into()),
            revision,
        })
    }
}
struct Joined {
    id: String,
    pid: String,
    rooms: BTreeSet<String>,
    seen: VecDeque<(String, String, Value)>,
    sent: VecDeque<(String, Packet)>,
    next: u64,
    limit: usize,
}
impl Joined {
    fn new(limit: usize) -> Result<Self> {
        Ok(Self {
            id: random_id("sock-")?,
            pid: random_id("resume-")?,
            rooms: BTreeSet::new(),
            seen: VecDeque::new(),
            sent: VecDeque::new(),
            next: 0,
            limit,
        })
    }
    fn event(&mut self, ns: &str, name: &str, data: &Value) -> Packet {
        self.next += 1;
        let cursor = format!("e{}", self.next);
        let packet = Packet::simple(name, 2, ns, json!([name, data, cursor]));
        self.sent.push_back((cursor, packet.clone()));
        while self.sent.len() > self.limit
            || self.sent.iter().map(|p| p.1.bytes()).sum::<usize>() > 32768
        {
            self.sent.pop_front();
        }
        packet
    }
}
struct Archived {
    scope: ScopeKey,
    ns: String,
    joined: Joined,
    until: Instant,
}
struct Pending {
    ns: String,
    event: String,
    id: Option<u64>,
    data: Value,
    expected: usize,
    bins: Vec<Vec<u8>>,
    deadline: Instant,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Transport {
    Poll,
    Probing,
    WebSocket,
}
pub(super) struct Engine {
    pub scope: ScopeKey,
    pub transport: Transport,
    pub notify: Arc<Notify>,
    pub polling: bool,
    pub probe_ready: bool,
    profile: Arc<Profile>,
    queue: VecDeque<Packet>,
    spaces: BTreeMap<String, Joined>,
    partial: Option<Pending>,
    held: VecDeque<Packet>,
    asks: BTreeMap<u64, (String, Instant, String)>,
    ping_due: Instant,
    pong_due: Option<Instant>,
}
impl Engine {
    fn expired(&self) -> bool {
        self.pong_due
            .unwrap_or(self.ping_due + self.profile.timeout)
            <= Instant::now()
            || self
                .partial
                .as_ref()
                .is_some_and(|p| p.deadline <= Instant::now())
    }
    fn has_room(&self, bytes: usize) -> bool {
        self.queue.len() < self.profile.capacity
            && self.queue.iter().map(Packet::bytes).sum::<usize>() + bytes <= 131072
    }
    fn push(&mut self, packet: Packet) -> Result<()> {
        if !self.has_room(packet.bytes()) {
            return Err(BUSY);
        }
        self.queue.push_back(packet);
        self.notify.notify_one();
        Ok(())
    }
    pub fn take(&mut self, ws: bool) -> Result<Vec<Frame>> {
        if self.expired() {
            return Err(TIMEOUT);
        }
        if ws != (self.transport == Transport::WebSocket) {
            return Err(GONE);
        }
        if !ws && self.probe_ready {
            self.probe_ready = false;
            return Ok(vec![Frame::Text("6".into())]);
        }
        if self.pong_due.is_none() && Instant::now() >= self.ping_due {
            self.pong_due = Some(Instant::now() + self.profile.timeout);
            return Ok(vec![Frame::Text("2".into())]);
        }
        let mut size = 0;
        let mut frames = vec![];
        while let Some(packet) = self.queue.front() {
            size += packet
                .frames
                .iter()
                .map(|f| match f {
                    Frame::Text(v) => 1 + v.len(),
                    Frame::Binary(v) => 2 + v.len().div_ceil(3) * 4,
                })
                .sum::<usize>();
            if size > MAX_PAYLOAD || packet.frames.len() + frames.len() > 24 {
                break;
            }
            frames.extend(self.queue.pop_front().unwrap().frames)
        }
        Ok(frames)
    }
    fn send_ack(
        &mut self,
        ns: &str,
        id: Option<u64>,
        data: Value,
        bins: Vec<Vec<u8>>,
        hold: bool,
    ) -> Result<()> {
        if let Some(id) = id {
            let packet = Packet::ack(ns, id, data, bins);
            if hold {
                if self.held.len() >= 4 {
                    return Err(BUSY);
                }
                self.held.push_back(packet);
            } else {
                self.push(packet)?
            }
        }
        Ok(())
    }
}
pub(super) struct Delivery<'a> {
    pub service: &'a str,
    pub run: &'a str,
    pub key: Option<u64>,
    pub ns: &'a str,
    pub room: Option<&'a str>,
    pub exclude: Option<&'a str>,
    pub name: &'a str,
    pub data: &'a Value,
}
impl Delivery<'_> {
    fn matches(&self, key: &ScopeKey, joined: &Joined) -> bool {
        key.service == self.service
            && key.run == self.run
            && self.key.is_none_or(|id| id == key.key)
            && self.room.is_none_or(|r| joined.rooms.contains(r))
            && self.exclude != Some(joined.id.as_str())
    }
}
#[derive(Default)]
pub(in crate::server::custom::services) struct Hub {
    pub(super) engines: BTreeMap<String, Engine>,
    lost: BTreeMap<String, Archived>,
    acknowledgments: VecDeque<Value>,
    timeline: VecDeque<Value>,
    serial: u64,
    pub(super) drained: BTreeSet<String>,
}
impl Hub {
    pub fn reset(&mut self) {
        for engine in self.engines.values() {
            engine.notify.notify_waiters()
        }
        self.engines.clear();
        self.lost.clear();
        self.drained.clear();
        self.timeline.clear();
        self.acknowledgments.clear();
    }
    pub fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        let expired = self
            .engines
            .iter()
            .filter(|(_, e)| !live(e.scope.key) || e.expired())
            .map(|(k, e)| (k.clone(), live(e.scope.key)))
            .collect::<Vec<_>>();
        for (id, recover) in expired {
            self.close(&id, recover)
        }
        let mut timed_out = vec![];
        for e in self.engines.values_mut() {
            e.asks.retain(|id, (_, until, _)| {
                if *until <= Instant::now() {
                    timed_out.push(*id);
                    false
                } else {
                    true
                }
            })
        }
        for id in timed_out {
            self.ack(id, "timeout")
        }
        self.lost
            .retain(|_, v| live(v.scope.key) && v.until > Instant::now())
    }
    fn ack(&mut self, id: u64, state: &str) {
        if self.acknowledgments.len() >= 64 {
            self.acknowledgments.pop_front();
        }
        self.acknowledgments
            .push_back(json!({"id":id,"state":state}));
    }
    pub(super) fn ask(
        &mut self,
        service: &str,
        sid: &str,
        ns: &str,
        event: &str,
        data: &Value,
        equals: &Value,
    ) -> Result<Value> {
        payload(data)?;
        payload(equals)?;
        if !event_name(event) {
            return Err(INVALID);
        }
        let e = self
            .engines
            .get_mut(sid)
            .filter(|e| e.scope.service == service && e.spaces.contains_key(ns))
            .ok_or(GONE)?;
        if e.asks.len() >= 8 {
            return Err(BUSY);
        }
        let id = self.serial + 1;
        e.push(Packet::single(
            event,
            format!("42{}{id}{}", wire::prefix(ns), json!([event, data])),
        ))?;
        e.asks.insert(
            id,
            (
                ns.to_owned(),
                Instant::now() + e.profile.timeout,
                hash(equals.to_string().as_bytes()),
            ),
        );
        self.note(sid, "require_ack", ns, event, data.to_string().len());
        Ok(json!({"id":id,"state":"sent"}))
    }
    pub(super) fn note(&mut self, id: &str, kind: &str, ns: &str, event: &str, bytes: usize) {
        self.serial += 1;
        if self.timeline.len() >= 128 {
            self.timeline.pop_front();
        }
        self.timeline.push_back(
            json!({"seq":self.serial,"session":id,"packet":kind,"namespace":ns,
            "event":event,"bytes":bytes}),
        )
    }
    pub(super) fn start(
        &mut self,
        scope: ScopeKey,
        profile: Arc<Profile>,
        ws: bool,
    ) -> Result<(String, String)> {
        if self.drained.contains(&scope.service) {
            return Err(GONE);
        }
        if self.engines.len() >= 32 {
            return Err(BUSY);
        }
        let sid = random_id("io-")?;
        let open = format!(
            "0{}",
            json!({"sid":sid,"upgrades":if ws{vec![]}else{vec!["websocket"]},
            "pingInterval":profile.beat.as_millis(),"pingTimeout":profile.timeout.as_millis(),"maxPayload":MAX_PAYLOAD})
        );
        self.engines.insert(
            sid.clone(),
            Engine {
                scope,
                transport: if ws {
                    Transport::WebSocket
                } else {
                    Transport::Poll
                },
                notify: Arc::new(Notify::new()),
                polling: false,
                probe_ready: false,
                queue: VecDeque::new(),
                spaces: BTreeMap::new(),
                partial: None,
                held: VecDeque::new(),
                asks: BTreeMap::new(),
                ping_due: Instant::now() + profile.beat,
                pong_due: None,
                profile,
            },
        );
        self.note(
            &sid,
            "open",
            "",
            if ws { "websocket" } else { "polling" },
            open.len(),
        );
        Ok((sid, open))
    }
    pub(super) fn engine(&mut self, sid: &str, scope: &ScopeKey) -> Result<&mut Engine> {
        let e = self.engines.get_mut(sid).ok_or(GONE)?;
        if &e.scope != scope {
            return Err(DENIED);
        }
        if e.expired() {
            return Err(TIMEOUT);
        }
        Ok(e)
    }
    pub(super) fn output(&mut self, sid: &str, scope: &ScopeKey, ws: bool) -> Result<Vec<Frame>> {
        let packets = self.engine(sid, scope)?.take(ws)?;
        for packet in &packets {
            let (name, size) = match packet {
                Frame::Binary(b) => ("out_binary", b.len()),
                Frame::Text(s) => {
                    let kind = if s == "2" {
                        "ping"
                    } else if s == "6" {
                        "noop"
                    } else if s.starts_with("43") {
                        "out_ack"
                    } else if s.starts_with("46") {
                        "out_binary_ack"
                    } else if s.starts_with("44") {
                        "connect_error"
                    } else if s.starts_with("40") {
                        "connected"
                    } else {
                        "out_event"
                    };
                    (kind, s.len())
                }
            };
            self.note(sid, name, "", "", size)
        }
        Ok(packets)
    }
    pub(super) fn close(&mut self, id: &str, recover: bool) {
        let Some(engine) = self.engines.remove(id) else {
            return;
        };
        engine.notify.notify_waiters();
        for key in engine.asks.keys() {
            self.ack(*key, "disconnected")
        }
        if recover && !engine.profile.recovery.is_zero() {
            for (ns, joined) in engine.spaces {
                if self.lost.len() >= 48
                    && let Some(pid) = self
                        .lost
                        .iter()
                        .min_by_key(|(_, v)| v.until)
                        .map(|(k, _)| k.clone())
                {
                    self.lost.remove(&pid);
                }
                self.lost.insert(
                    joined.pid.clone(),
                    Archived {
                        scope: engine.scope.clone(),
                        ns,
                        joined,
                        until: Instant::now() + engine.profile.recovery,
                    },
                );
            }
        }
        self.note(id, "close", "", "", 0)
    }
    fn join(&mut self, e: &mut Engine, name: &str, p: &Value) -> Result<()> {
        if e.spaces.contains_key(name) {
            return Err(BAD_PACKET);
        }
        if e.profile
            .spaces
            .get(name)
            .is_none_or(|n| p["role"] != n.role)
        {
            return e.push(Packet::error(name, "namespace_denied"));
        };

        let (mut state, replay) = match (p.get("pid"), p.get("offset")) {
            (None, None) => (Joined::new(e.profile.replay)?, None),
            (Some(Value::String(pid)), Some(Value::String(cursor))) => {
                let found = self
                    .lost
                    .get(pid)
                    .filter(|v| v.scope == e.scope && v.ns == name && v.until > Instant::now())
                    .and_then(|v| {
                        v.joined
                            .sent
                            .iter()
                            .position(|(offset, _)| offset == cursor)
                    });
                let Some(index) = found else {
                    return e.push(Packet::error(name, "recovery_expired"));
                };
                (self.lost.remove(pid).ok_or(GONE)?.joined, Some(index))
            }
            _ => return e.push(Packet::error(name, "recovery_expired")),
        };
        let mut hello = json!({"sid":state.id});
        if !e.profile.recovery.is_zero() {
            hello["pid"] = json!(state.pid)
        }
        e.push(Packet::simple("connect", 0, name, hello))?;
        if let Some(index) = replay {
            for (_, pkt) in state.sent.iter().skip(index + 1) {
                e.push(pkt.clone())?;
            }
        } else {
            e.push(state.event(name, "ready", &json!({"namespace":name})))?;
        }
        e.spaces.insert(name.into(), state);
        Ok(())
    }
    pub(super) fn broadcast(&mut self, delivery: &Delivery) -> Result<usize> {
        payload(delivery.data)?;
        let n = delivery.ns;
        let bytes = delivery.data.to_string().len() + 180;
        for e in self.engines.values() {
            if e.spaces
                .get(n)
                .is_some_and(|v| delivery.matches(&e.scope, v))
                && !e.has_room(bytes)
            {
                return Err(BUSY);
            }
        }
        let mut count = 0;
        for e in self.engines.values_mut() {
            if let Some(v) = e.spaces.get_mut(n)
                && delivery.matches(&e.scope, v)
            {
                let packet = v.event(n, delivery.name, delivery.data);
                e.push(packet)?;
                count += 1;
            }
        }
        for a in self.lost.values_mut() {
            if a.ns == n && a.until > Instant::now() && delivery.matches(&a.scope, &a.joined) {
                a.joined.event(n, delivery.name, delivery.data);
                count += 1
            }
        }
        Ok(count)
    }
    fn event(&mut self, e: &mut Engine, input: Pending) -> Result<()> {
        let Pending {
            ns,
            event,
            id,
            data,
            bins,
            ..
        } = input;
        let profile = e.profile.clone();
        let channel = profile.spaces.get(&ns).ok_or(DENIED)?;
        if e.queue.len() + 2 > e.profile.capacity || !e.has_room(MAX_TEXT * 2 + 512) {
            return Err(BUSY);
        }
        let joined = e.spaces.get_mut(&ns).ok_or(DENIED)?;
        let Some(rule) = channel.rules.get(&event) else {
            return e.send_ack(&ns, id, json!({"error":"unknown_event"}), vec![], false);
        };
        let def = &rule.event;
        if def.binary == bins.is_empty()
            || rule
                .contract
                .as_ref()
                .is_some_and(|schema| !schema.validate(&data, "", 1).is_ok_and(|v| v.is_empty()))
        {
            return e.send_ack(&ns, id, json!({"error":"invalid_event"}), vec![], false);
        }
        let operation = if def.deduplicate {
            let key = data["request"]
                .as_str()
                .filter(|v| safe(v))
                .ok_or(BAD_PACKET)?;
            let digest = hash(json!([event, data]).to_string().as_bytes());
            if let Some((_, previous, result)) = joined.seen.iter().find(|(v, _, _)| v == key) {
                let ack = if previous == &digest {
                    result.clone()
                } else {
                    json!({"error":"request_conflict"})
                };
                return e.send_ack(&ns, id, ack, vec![], false);
            }
            Some((key.to_owned(), digest))
        } else {
            None
        };
        if def.hold_ack && e.held.len() >= 4 {
            return Err(BUSY);
        }
        let result = match def.action {
            Mode::Echo => return e.send_ack(&ns, id, data, bins, false),
            Mode::Reply => def.body.clone().ok_or(INVALID)?,
            Mode::Join | Mode::Leave => {
                let Some(room) = data.as_str().filter(|name| channel.rooms.contains(*name)) else {
                    return e.send_ack(&ns, id, json!({"error":"room_denied"}), vec![], false);
                };
                if def.action == Mode::Join {
                    joined.rooms.insert(room.into());
                } else {
                    joined.rooms.remove(room);
                }
                json!({"ok":true,"room":room})
            }
            Mode::Room | Mode::Broadcast => {
                let room = if def.action == Mode::Room {
                    let Some(room) = data["room"].as_str().filter(|r| joined.rooms.contains(*r))
                    else {
                        return e.send_ack(&ns, id, json!({"error":"room_denied"}), vec![], false);
                    };
                    Some(room)
                } else {
                    None
                };
                let name = def.output.as_deref().ok_or(INVALID)?;
                let mut delivered = self.broadcast(&Delivery {
                    service: &e.scope.service,
                    run: &e.scope.run,
                    key: Some(e.scope.key),
                    ns: &ns,
                    room,
                    exclude: None,
                    name,
                    data: &data,
                })?;
                if !def.exclude_sender {
                    let packet = joined.event(&ns, name, &data);
                    delivered += 1;
                    e.push(packet)?;
                }
                json!({"ok":true,"recipients":delivered})
            }
        };
        if let Some((key, digest)) = operation {
            let joined = e.spaces.get_mut(&ns).ok_or(DENIED)?;
            if joined.seen.len() >= 32 {
                joined.seen.pop_front();
            }
            joined.seen.push_back((key, digest, result.clone()))
        }
        e.send_ack(&ns, id, result, vec![], def.hold_ack)
    }
    fn ingest(&mut self, sid: &str, e: &mut Engine, frame: Frame) -> Result<bool> {
        match frame {
            Frame::Binary(data) => {
                let pending = e.partial.as_mut().ok_or(BAD_PACKET)?;
                if data.len() > MAX_BINARY {
                    return Err(BAD_PACKET);
                }
                self.note(sid, "binary", &pending.ns, &pending.event, data.len());
                pending.bins.push(data);
                if pending.bins.len() == pending.expected {
                    let ready = e.partial.take().ok_or(BAD_PACKET)?;
                    self.event(e, ready)?;
                }
            }
            Frame::Text(text) => match text.as_str() {
                "1" => return Ok(false),
                "3" if e.pong_due.is_some() => {
                    e.pong_due = None;
                    e.ping_due = Instant::now() + e.profile.beat;
                    self.note(sid, "pong", "", "", 1)
                }
                msg if msg.starts_with('4') && e.partial.is_none() => {
                    let (ns, kind) = wire::parse_message(&msg[1..])?;
                    match kind {
                        Kind::Connect(auth) => {
                            self.note(sid, "connect", &ns, "", msg.len());
                            self.join(e, &ns, &auth)?
                        }
                        Kind::Ack(id, value) => {
                            let (space, until, expected) = e.asks.remove(&id).ok_or(BAD_PACKET)?;
                            let state = if space != ns || !e.spaces.contains_key(&ns) {
                                "wrong_namespace"
                            } else if until <= Instant::now() {
                                "timeout"
                            } else if hash(value.to_string().as_bytes()) == expected {
                                "passed"
                            } else {
                                "failed"
                            };
                            self.ack(id, state);
                            self.note(sid, "ack", &ns, "", msg.len());
                        }
                        Kind::Disconnect => {
                            self.note(sid, "disconnect", &ns, "", msg.len());
                            e.spaces.remove(&ns);
                        }
                        Kind::Event {
                            event,
                            id,
                            data,
                            attachments,
                        } => {
                            self.note(
                                sid,
                                if attachments > 0 {
                                    "binary_event"
                                } else {
                                    "event"
                                },
                                &ns,
                                &event,
                                msg.len(),
                            );
                            let pending = Pending {
                                ns,
                                event,
                                id,
                                data,
                                expected: attachments,
                                bins: vec![],
                                deadline: Instant::now() + e.profile.timeout,
                            };
                            if attachments == 0 {
                                self.event(e, pending)?
                            } else {
                                e.partial = Some(pending)
                            }
                        }
                    }
                }
                _ => return Err(BAD_PACKET),
            },
        }
        Ok(true)
    }
    pub(super) fn receive(
        &mut self,
        sid: &str,
        scope: &ScopeKey,
        frames: Vec<Frame>,
        ws: bool,
    ) -> Result<bool> {
        if (self.engine(sid, scope)?.transport == Transport::WebSocket) != ws {
            return Err(GONE);
        }
        let mut engine = self.engines.remove(sid).ok_or(GONE)?;
        for f in frames {
            match self.ingest(sid, &mut engine, f) {
                Ok(true) => (),
                result => {
                    engine.notify.notify_waiters();
                    self.note(sid, "close", "", "", 0);
                    return result;
                }
            }
        }
        self.engines.insert(sid.to_owned(), engine);
        Ok(true)
    }
    pub(super) fn view(&self) -> Value {
        let sessions=self.engines.iter().map(|(sid,e)|json!({"sid":sid,"service":e.scope.service,
            "run":e.scope.run,"actor":e.scope.actor,"key_id":e.scope.key,"transport":match e.transport{Transport::Poll=>"polling",Transport::Probing=>"upgrading",Transport::WebSocket=>"websocket"},
            "poll_waiting":e.polling,"queued":e.queue.len(),"queued_packets":e.queue.iter().map(|v|v.name.as_str()).collect::<Vec<_>>(),"held":e.held.len(),"partial":e.partial.is_some(),
            "namespaces":e.spaces.iter().map(|(n,j)|json!({"name":n,"id":j.id,"rooms":j.rooms,"history":j.sent.len()})).collect::<Vec<_>>() })).collect::<Vec<_>>();
        json!({"engines":sessions,"acknowledgments":self.acknowledgments,"recoverable":self.lost.len(),"packets":self.timeline,"drained":self.drained})
    }
    pub(super) fn release(&mut self, service: &str, sid: &str) -> Result<()> {
        let e = self
            .engines
            .get_mut(sid)
            .filter(|e| e.scope.service == service)
            .ok_or(GONE)?;
        if !e.has_room(e.held.front().ok_or(GONE)?.bytes()) {
            return Err(BUSY);
        }
        let packet = e.held.pop_front().ok_or(GONE)?;
        e.push(packet)
    }
    pub(super) fn drain(&mut self, service: &str) {
        self.drained.insert(service.to_owned());
        let sessions = self
            .engines
            .iter()
            .filter(|(_, e)| e.scope.service == service)
            .map(|(sid, _)| sid.clone())
            .collect::<Vec<_>>();
        for sid in sessions {
            self.close(&sid, false)
        }
        self.lost.retain(|_, v| v.scope.service != service)
    }
}
