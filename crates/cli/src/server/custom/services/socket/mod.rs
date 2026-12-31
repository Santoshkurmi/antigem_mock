//! Loopback application WebSockets. The existing provider peer is independent.
use super::*;
use crate::server::auth::random_id;
use futures_util::{SinkExt, StreamExt};
use hyper_util::rt::TokioIo;
use mock_core::matching::{Bindings, Context, Guard, Hints};
use mock_core::validation::Schema;
use std::{sync::atomic::Ordering, time::Duration};
use tokio::{sync::Notify, time::timeout};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message,
        protocol::{CloseFrame, Role, WebSocketConfig},
    },
};
mod transport;
pub(in crate::server) use transport::open;

const INVALID_SOCKET: Diagnostic = Diagnostic("invalid_socket");
pub(super) const FULL: Diagnostic = Diagnostic("socket_queue_full");
pub(super) const STALE: Diagnostic = Diagnostic("socket_cursor_expired");
const LIMIT_BODY: usize = 8192;
const HISTORY: usize = 128;

fn ttl() -> u64 {
    60000
}
fn heartbeat() -> u64 {
    15000
}
fn capacity() -> usize {
    16
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    path: String,
    protocol: String,
    auth: String,
    rooms: BTreeSet<String>,
    #[serde(default = "ttl")]
    ttl_ms: u64,
    #[serde(default = "heartbeat")]
    heartbeat_ms: u64,
    #[serde(default = "capacity")]
    window: usize,
    #[serde(default = "capacity")]
    replay: usize,
    #[serde(default = "capacity")]
    capacity: usize,
    #[serde(default)]
    rules: Vec<Rule>,
    #[serde(default)]
    text: BTreeMap<String, String>,
    #[serde(default)]
    binary: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    event: String,
    output: String,
    #[serde(default)]
    target: Target,
    schema: Option<Value>,
    when: Option<Value>,
    data: Option<Value>,
    #[serde(default)]
    delivery: Delivery,
}
#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Target {
    #[default]
    Sender,
    Room,
    Broadcast,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default, deny_unknown_fields)]
struct Delivery {
    delay_ms: u64,
    duplicate: bool,
    drop: bool,
    hold: bool,
    close_after: bool,
}
impl Delivery {
    fn validate(&self) -> Result<()> {
        if self.delay_ms > 60000 || self.drop && (self.duplicate || self.hold || self.close_after) {
            return Err(INVALID_SOCKET);
        }
        Ok(())
    }
}
struct Pattern {
    rule: Rule,
    guard: Option<Guard>,
    schema: Option<Schema>,
}
pub(super) struct Profile {
    spec: Spec,
    patterns: BTreeMap<String, Pattern>,
    hooks: scripts::Hooks,
}
fn payload(value: &Value) -> Result<()> {
    let bytes = value.to_string();
    if bytes.len() > LIMIT_BODY || mock_core::pack::sensitive(&bytes) {
        return Err(INVALID_SOCKET);
    }
    Ok(())
}
impl Profile {
    pub fn has_event(&self, event: &str) -> bool {
        self.patterns.contains_key(event)
    }
    pub fn compile(config: &Value, hooks: scripts::Hooks) -> Result<Self> {
        let mut spec: Spec = serde_json::from_value(config.clone()).map_err(|_| INVALID_SOCKET)?;
        if !safe(&spec.protocol)
            || !safe(&spec.auth)
            || spec.rooms.len() > 32
            || spec.rooms.iter().any(|r| !safe(r))
            || !parts(&spec.path)?.iter().all(|part| safe(part))
            || !(100..=3600000).contains(&spec.ttl_ms)
            || !(100..=60000).contains(&spec.heartbeat_ms)
            || !(1..=32).contains(&spec.window)
            || !(1..=32).contains(&spec.replay)
            || !(1..=32).contains(&spec.capacity)
            || spec.rules.len() > 32
            || spec.text.len() > 32
        {
            return Err(INVALID_SOCKET);
        }
        for (key, value) in &spec.text {
            if !safe(key) || value.len() > 1024 || mock_core::pack::sensitive(value) {
                return Err(INVALID_SOCKET);
            }
        }
        let mut patterns = BTreeMap::new();
        for rule in std::mem::take(&mut spec.rules) {
            if !safe(&rule.event) || !safe(&rule.output) || patterns.contains_key(&rule.event) {
                return Err(INVALID_SOCKET);
            }
            if let Some(data) = &rule.data {
                payload(data)?
            }
            rule.delivery.validate()?;
            let guard = rule
                .when
                .as_ref()
                .map(Guard::service)
                .transpose()?
                .map(|v| v.0);
            let schema = rule.schema.as_ref().map(Schema::compile).transpose()?;
            patterns.insert(
                rule.event.clone(),
                Pattern {
                    rule,
                    guard,
                    schema,
                },
            );
        }
        Ok(Self {
            spec,
            patterns,
            hooks,
        })
    }
    fn apply(
        &self,
        service: &str,
        event: &str,
        data: &Value,
        turn: u32,
        now: u64,
    ) -> Result<(String, Value, Target, Delivery)> {
        let p = self.patterns.get(event).ok_or(MISS)?;
        payload(data)?;
        if let Some(schema) = &p.schema
            && !schema.validate(data, "/event", 1)?.is_empty()
        {
            return Err(Diagnostic("invalid_message"));
        }
        if let Some(guard) = &p.guard {
            let hints = Hints {
                turn,
                time_ms: now,
                ..Default::default()
            };
            let mut context = Context::service(&json!({"message":data}), &hints);
            if !guard.evaluate(&mut context, &mut Bindings::default(), &mut vec![])? {
                return Err(Diagnostic("socket_miss"));
            }
        }
        let mut value = p.rule.data.clone().unwrap_or_else(|| data.clone());
        if let Some(rule) = self.hooks.get("socket", service, event) {
            value = rule
                .live(scripts::Input {
                    event: json!({"name":event,"data":data,"turn":turn}),
                    value,
                    ..Default::default()
                })?
                .value;
            payload(&value)?;
        }
        Ok((
            p.rule.output.clone(),
            value,
            p.rule.target,
            p.rule.delivery.clone(),
        ))
    }
}

#[derive(Clone)]
struct Pending {
    id: String,
    event: String,
    data: Value,
    due: u64,
    room: Option<String>,
    hold: bool,
    duplicate: bool,
    close: bool,
}
struct Connection {
    key: u64,
    run: String,
    actor: String,
    service: String,
    profile: Arc<Profile>,
    expires: u64,
    heartbeat: u64,
    connected: bool,
    closed: Option<u16>,
    notify: Arc<Notify>,
    blocked: BTreeSet<String>,
    rooms: BTreeSet<String>,
    pending: Vec<Pending>,
    history: VecDeque<Value>,
    sequence: u64,
    acked: u64,
    turn: u32,
    seen: VecDeque<(String, String)>,
}
impl Connection {
    fn close(&mut self, code: u16) {
        self.closed = Some(code);
        self.pending.clear();
        self.history.clear();
        self.rooms.clear();
        self.notify.notify_one();
    }
    fn remove_room(&mut self, room: &str) {
        self.rooms.remove(room);
        self.pending.retain(|p| p.room.as_deref() != Some(room));
        self.history.retain(|v| v["room"] != room);
        self.notify.notify_one();
    }
    fn view(&self, id: &str) -> Value {
        json!({"session":id,"service":self.service,"rooms":self.rooms,"expires_ms":self.expires,
            "connected":self.connected,"close":self.closed,"sequence":self.sequence,"ack":self.acked,"turn":self.turn,
            "queued":self.pending.iter().map(|p|json!({"id":p.id,"event":p.event,"room":p.room,
                "due_ms":p.due,"held":p.hold,"bytes":p.data.to_string().len()})).collect::<Vec<_>>()})
    }
    fn next(&self) -> Option<usize> {
        if self.sequence - self.acked >= self.profile.spec.window as u64 {
            return None;
        }
        self.pending
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.hold)
            .min_by_key(|(_, p)| p.due)
            .map(|(i, _)| i)
    }
    fn next_time(&self) -> u64 {
        let due = self.next().map_or(u64::MAX, |i| self.pending[i].due);
        due.min(self.expires).min(self.heartbeat)
    }
    fn emit(&mut self, now: u64) -> Option<(Value, bool, bool)> {
        let index = self.next()?;
        if self.pending[index].due > now {
            return None;
        }
        let msg = self.pending.remove(index);
        self.sequence += 1;
        let event = json!({"type":"event","event":msg.event,"data":msg.data,"room":msg.room,"id":msg.id,"sequence":self.sequence});
        self.history.push_back(event.clone());
        if self.history.len() > self.profile.spec.replay {
            self.history.pop_front();
        }
        Some((event, msg.duplicate, msg.close))
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Subscribe {
        room: String,
    },
    Unsubscribe {
        room: String,
    },
    Ack {
        sequence: u64,
    },
    Publish {
        event: String,
        data: Value,
        room: Option<String>,
        id: String,
    },
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Send {
        service: String,
        session: Option<String>,
        room: Option<String>,
        event: String,
        data: Value,
        #[serde(default)]
        delivery: Delivery,
    },
    Close {
        session: String,
        code: u16,
    },
    Revoke {
        session: String,
        room: String,
    },
    Release {
        session: String,
        id: String,
        data: Option<Value>,
        #[serde(default)]
        delay_ms: u64,
    },
    Cancel {
        session: String,
        id: String,
    },
    Drain {
        service: String,
    },
}
#[derive(Default)]
pub(super) struct Hub {
    sessions: BTreeMap<String, Connection>,
    trace: VecDeque<Value>,
    serial: u64,
    confirmed: VecDeque<(String, String)>,
}
impl Hub {
    fn record(
        &mut self,
        session: &str,
        now: u64,
        direction: &str,
        event: &str,
        id: Option<&str>,
        bytes: usize,
    ) {
        if self.trace.len() >= HISTORY {
            self.trace.pop_front();
        }
        self.trace.push_back(json!({"session":session,"at_ms":now,"direction":direction,"event":event,"id":id,"bytes":bytes}))
    }
    pub fn status(&self) -> Value {
        json!({"sessions":self.sessions.iter().map(|(k,v)|v.view(k)).collect::<Vec<_>>(),"timeline":self.trace})
    }
    pub fn sweep(&mut self, now: u64, live: &impl Fn(u64) -> bool) {
        self.sessions.retain(|_, s| {
            if s.closed.is_none() && (s.expires <= now || !live(s.key)) {
                s.close(1008)
            }
            s.connected || s.closed.is_none()
        })
    }
    pub fn reset(&mut self) {
        for s in self.sessions.values_mut() {
            s.close(1001)
        }
        self.sessions.retain(|_, s| s.connected);
        self.trace.clear();
        self.confirmed.clear();
    }
    fn targets(
        &self,
        service: &str,
        session: Option<&str>,
        room: Option<&str>,
        now: u64,
    ) -> Result<Vec<String>> {
        if session.is_some() && room.is_some() {
            return Err(BAD);
        }
        let ids = self
            .sessions
            .iter()
            .filter(|(id, p)| {
                p.service == service
                    && p.closed.is_none()
                    && p.expires > now
                    && session.is_none_or(|s| s == id.as_str())
                    && room.is_none_or(|r| p.rooms.contains(r))
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err(MISS);
        }
        Ok(ids)
    }
    fn queue(
        &mut self,
        ids: Vec<String>,
        event: &str,
        data: Value,
        room: Option<String>,
        policy: Delivery,
        now: u64,
    ) -> Result<Value> {
        if !safe(event) {
            return Err(BAD);
        }
        payload(&data)?;
        policy.validate()?;
        if !policy.drop
            && ids.iter().any(|id| {
                self.sessions[id].pending.len() >= self.sessions[id].profile.spec.capacity
            })
        {
            return Err(FULL);
        }
        self.serial += 1;
        let id = format!("event-{}", self.serial);
        for key in &ids {
            let p = self.sessions.get_mut(key).ok_or(MISS)?;
            if !policy.drop {
                p.pending.push(Pending {
                    id: id.clone(),
                    event: event.to_owned(),
                    data: data.clone(),
                    room: room.clone(),
                    due: now + policy.delay_ms,
                    hold: policy.hold,
                    duplicate: policy.duplicate,
                    close: policy.close_after,
                });
                p.notify.notify_one();
            }
            self.record(
                key,
                now,
                if policy.drop { "drop" } else { "queue" },
                event,
                Some(&id),
                data.to_string().len(),
            );
        }
        Ok(json!({"id":id,"recipients":ids.len(),"dropped":policy.drop}))
    }
    pub fn control(&mut self, input: Value, now: u64) -> Result<Value> {
        let op: Control = serde_json::from_value(input).map_err(|_| INVALID_SOCKET)?;
        match op {
            Control::Send {
                service,
                session,
                room,
                event,
                data,
                delivery,
            } => {
                let ids = self.targets(&service, session.as_deref(), room.as_deref(), now)?;
                return self.queue(ids, &event, data, room, delivery, now);
            }
            Control::Close { session, code } => {
                if !matches!(code, 1000 | 1001 | 1008 | 1011 | 4000..=4999) {
                    return Err(INVALID_SOCKET);
                }
                self.sessions.get_mut(&session).ok_or(MISS)?.close(code);
            }
            Control::Revoke { session, room } => {
                let s = self.sessions.get_mut(&session).ok_or(MISS)?;
                if !s.profile.spec.rooms.contains(&room) {
                    return Err(MISS);
                }
                s.blocked.insert(room.clone());
                s.remove_room(&room)
            }
            Control::Drain { service } => {
                for p in self.sessions.values_mut().filter(|p| p.service == service) {
                    p.close(1001)
                }
            }
            Control::Release {
                session,
                id,
                data,
                delay_ms,
            } => {
                if delay_ms > 60000 {
                    return Err(INVALID_SOCKET);
                }
                let s = self.sessions.get_mut(&session).ok_or(MISS)?;
                let p = s
                    .pending
                    .iter_mut()
                    .find(|p| p.id == id && p.hold)
                    .ok_or(MISS)?;
                if let Some(data) = data {
                    payload(&data)?;
                    p.data = data
                }
                p.hold = false;
                p.due = now + delay_ms;
                s.notify.notify_one();
            }
            Control::Cancel { session, id } => {
                let s = self.sessions.get_mut(&session).ok_or(MISS)?;
                let n = s.pending.len();
                s.pending.retain(|p| p.id != id);
                if n == s.pending.len() {
                    return Err(MISS);
                }
            }
        }
        Ok(self.status())
    }
}

pub(super) struct Publication<'a> {
    pub key: u64,
    pub run: &'a str,
    pub actor: &'a str,
    pub service: &'a str,
    pub room: &'a str,
    pub event: &'a str,
    pub id: &'a str,
    pub data: Value,
    pub maximum: usize,
}
impl Profile {
    pub(super) fn channel(&self, room: &str) -> Result<(&str, &str, &str)> {
        if !self.spec.rooms.contains(room) || !self.patterns.is_empty() {
            return Err(INVALID_SOCKET);
        }
        Ok((&self.spec.auth, &self.spec.protocol, &self.spec.path))
    }
}
impl Hub {
    pub(super) fn committed(&mut self, m: Publication<'_>, now: u64) -> Result<Vec<String>> {
        payload(&m.data)?;
        let ids = self
            .sessions
            .iter()
            .filter(|(_, s)| {
                s.key == m.key
                    && s.service == m.service
                    && s.run == m.run
                    && s.actor == m.actor
                    && s.rooms.contains(m.room)
                    && s.expires > now
                    && s.closed.is_none()
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err(MISS);
        }
        if ids.len() > m.maximum
            || ids.iter().any(|id| {
                self.sessions[id].pending.len() >= self.sessions[id].profile.spec.capacity
            })
        {
            return Err(FULL);
        }
        for id in &ids {
            let session = self.sessions.get_mut(id).ok_or(MISS)?;
            if session.pending.iter().any(|v| v.id == m.id)
                || session.history.iter().any(|v| v["id"] == m.id)
            {
                continue;
            }
            session.pending.push(Pending {
                id: m.id.into(),
                event: m.event.into(),
                data: m.data.clone(),
                due: now,
                room: Some(m.room.into()),
                hold: false,
                duplicate: false,
                close: false,
            });
            session.notify.notify_one();
            self.record(
                id,
                now,
                "queue",
                m.event,
                Some(m.id),
                m.data.to_string().len(),
            );
        }
        Ok(ids)
    }
    pub(super) fn confirmed(&self, id: &str, event: &str) -> bool {
        self.confirmed
            .iter()
            .any(|(session, e)| session == id && e == event)
    }
    pub(super) fn withdraw(&mut self, run: &str, actor: &str, key: u64) {
        for session in self
            .sessions
            .values_mut()
            .filter(|v| v.run == run && v.actor == actor && v.key == key)
        {
            session.close(1008)
        }
    }
}

impl Hub {
    pub(super) fn end_exercise(&mut self, id: &str, key: u64, run: &str) {
        if self
            .sessions
            .get(id)
            .is_some_and(|s| s.key == key && s.run == run)
            && let Some(s) = self.sessions.remove(id)
        {
            s.notify.notify_one()
        }
    }
    pub(super) fn retained(&self, id: &str, event: &str, now: u64) -> bool {
        self.sessions.get(id).is_some_and(|s| {
            s.closed.is_none()
                && s.expires > now
                && (s.pending.iter().any(|item| item.id == event)
                    || s.history.iter().any(|item| item["id"] == event))
        })
    }
}
