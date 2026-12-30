//! Virtual local model hosts. Only fixed in-memory identities exist here.
//! Server settings, model weights and external runtimes are never consulted.
mod wire;
use super::{
    State,
    auth::{Grant, Scope},
    routes::{Reply, error, full, json_reply},
};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use mock_core::{Diagnostic, Format, Result, decode, parse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
};
use tokio::sync::Notify;

const BAD: Diagnostic = Diagnostic("invalid_local_request");
const BUSY: Diagnostic = Diagnostic("local_busy");
const DENIED: Diagnostic = Diagnostic("local_scope");
const UNKNOWN: Diagnostic = Diagnostic("unknown_local_model");
const LIMIT: Diagnostic = Diagnostic("local_capacity");
const COLD: Diagnostic = Diagnostic("model_not_loaded");
const STOP: Diagnostic = Diagnostic("local_stopped");
const STALE: Diagnostic = Diagnostic("stale_local_state");
const NAMES: [&str; 3] = ["tiny", "medium", "broken"];
type Shared = Arc<Mutex<Hub>>;

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Stage {
    Unloaded,
    Loading,
    Available,
    Busy,
    Evicted,
    Failed,
    Stopped,
}
use Stage::*;
struct Model {
    installed: bool,
    stage: Stage,
    used: u64,
    size: u32,
    instance: u64,
}
impl Model {
    fn resident(&self) -> bool {
        matches!(self.stage, Loading | Available | Busy)
    }
}
struct Node {
    epoch: u64,
    memory: u32,
    metrics: bool,
    models: BTreeMap<String, Model>,
    sessions: BTreeMap<String, (String, u64, bool)>,
    stopped: bool,
    queued: u8,
    canceled: u64,
    completed: u64,
    evictions: u64,
    changed: Arc<Notify>,
    reset: Arc<Notify>,
}
impl Node {
    fn new(epoch: u64, memory: u32, metrics: bool) -> Self {
        let models = NAMES
            .into_iter()
            .map(|id| {
                (
                    id.into(),
                    Model {
                        installed: id == "tiny",
                        stage: Unloaded,
                        used: 0,
                        size: if id == "medium" { 4 } else { 2 },
                        instance: 0,
                    },
                )
            })
            .collect();
        Self {
            epoch,
            memory,
            metrics,
            models,
            sessions: BTreeMap::new(),
            stopped: false,
            queued: 0,
            canceled: 0,
            completed: 0,
            evictions: 0,
            changed: Arc::default(),
            reset: Arc::default(),
        }
    }
    fn reserved(&self) -> u32 {
        self.models
            .values()
            .filter(|m| m.resident())
            .map(|m| m.size)
            .sum()
    }
    fn status(&self) -> Value {
        let models: BTreeMap<_, _> = self
            .models
            .iter()
            .map(|(name, m)| {
                (
                    name,
                    json!({"installed":m.installed,
            "state":m.stage,"units":m.size,"instance":m.instance}),
                )
            })
            .collect();
        json!({"epoch":self.epoch,"models":models,"stopped":self.stopped,"memory":self.memory,"reserved":self.reserved(),
            "metrics":self.metrics,"queue_depth":self.queued,"canceled":self.canceled,"completed":self.completed,
            "evictions":self.evictions,"sessions":self.sessions.len()})
    }
    fn retire(&mut self, id: &str, state: Stage) {
        let model = self.models.get_mut(id).expect("known model");
        model.stage = state;
        model.instance = 0;
        self.sessions.retain(|_, (name, _, _)| name != id);
    }
    fn reserve(&mut self, id: &str, seq: u64) -> Result<()> {
        let needed = self.models[id].size;
        if needed > self.memory {
            return Err(LIMIT);
        }
        let mut total = self.reserved() + needed;
        let mut victims: Vec<_> = self
            .models
            .iter()
            .filter(|(_, m)| m.stage == Available)
            .map(|(name, m)| (m.used, name.clone(), m.size))
            .collect();
        victims.sort();
        if total > self.memory + victims.iter().map(|v| v.2).sum::<u32>() {
            return Err(BUSY);
        }
        for (_, name, size) in victims {
            if total <= self.memory {
                break;
            }
            self.retire(&name, Evicted);
            self.evictions += 1;
            total -= size;
        }
        let m = self.models.get_mut(id).ok_or(UNKNOWN)?;
        m.stage = Loading;
        m.used = seq;
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Hub {
    revision: u64,
    seq: u64,
    nodes: BTreeMap<u64, Node>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    action: String,
    expected: u64,
    key_id: u64,
    memory: Option<u32>,
    metrics: Option<bool>,
}
impl Hub {
    pub(super) fn retain(&mut self, alive: impl Fn(u64) -> bool) {
        self.nodes.retain(|id, n| {
            if alive(*id) {
                true
            } else {
                n.reset.notify_waiters();
                n.changed.notify_waiters();
                false
            }
        })
    }
    fn view(&self) -> Value {
        json!({"revision":self.revision,"nodes":self.nodes.iter().map(|(k,n)|(k,n.status())).collect::<BTreeMap<_,_>>()})
    }
    fn manage(&mut self, g: &Grant, c: Command) -> Result<()> {
        if c.expected != self.revision {
            return Err(STALE);
        }
        if g.provider.is_some() || g.models.is_some() || g.scopes != Some([Scope::Local].into()) {
            return Err(DENIED);
        }
        if c.action != "start" && (c.memory.is_some() || c.metrics.is_some()) {
            return Err(BAD);
        }
        let epoch = self.revision + 1;
        if c.action == "start" {
            if self.nodes.contains_key(&g.id) {
                return Err(STALE);
            }
            if self.nodes.len() >= 32 {
                return Err(LIMIT);
            }
            let memory = c.memory.unwrap_or(6);
            if !(2..=8).contains(&memory) {
                return Err(BAD);
            }
            self.nodes
                .insert(g.id, Node::new(epoch, memory, c.metrics.unwrap_or(false)));
        } else {
            let n = self.nodes.get(&g.id).ok_or(UNKNOWN)?;
            let mut replacement = Node::new(epoch, n.memory, n.metrics);
            match c.action.as_str() {
                "reset" | "drop" => {}
                "stop" | "restart" => {
                    replacement.stopped = c.action == "stop";
                    for (id, m) in &mut replacement.models {
                        m.installed = n.models[id].installed;
                        if replacement.stopped {
                            m.stage = Stopped
                        }
                    }
                }
                _ => return Err(BAD),
            }
            n.changed.notify_waiters();
            n.reset.notify_waiters();
            if c.action == "drop" {
                self.nodes.remove(&g.id);
            } else {
                self.nodes.insert(g.id, replacement);
            }
        }
        self.revision = epoch;
        Ok(())
    }
}
fn fail(d: Diagnostic) -> Reply {
    error(
        match d {
            BAD => 400,
            STALE => 409,
            BUSY => 429,
            COLD | STOP => 503,
            DENIED => 403,
            LIMIT => 507,
            UNKNOWN => 404,
            _ => 400,
        },
        d.0,
    )
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    if method == "POST" {
        let Ok(c) = parse::<Command>(body, Format::Json) else {
            return fail(BAD);
        };
        let Some(g) = s.keys.lock().unwrap().by_id(c.key_id) else {
            return fail(DENIED);
        };
        if let Err(e) = s.local.lock().unwrap().manage(&g, c) {
            return fail(e);
        }
    }
    json_reply(200, s.local.lock().unwrap().view())
}

// A running job or queue entry owns a single epoch-bound reservation.
// Disconnecting a client drops its reservation even with a paused clock.
enum Work {
    Load { install: bool },
    Generate { store: Option<(String, bool)> },
}
struct Ticket {
    shared: Shared,
    key: u64,
    epoch: u64,
    model: String,
    seq: u64,
    prior: Stage,
    work: Option<Work>,
}
impl Ticket {
    fn finish(&mut self, commit: bool) -> Result<()> {
        let Some(work) = self.work.take() else {
            return Ok(());
        };
        let mut hub = self.shared.lock().unwrap();
        let n = hub
            .nodes
            .get_mut(&self.key)
            .filter(|n| n.epoch == self.epoch)
            .ok_or(STALE)?;
        let m = n.models.get_mut(&self.model).ok_or(UNKNOWN)?;
        n.changed.notify_waiters();
        if !commit {
            m.stage = self.prior;
            n.canceled += 1;
            return Ok(());
        }
        match work {
            Work::Load { install } => {
                if self.model == "broken" {
                    m.stage = Failed;
                    return Err(Diagnostic("simulated_load_failure"));
                }
                m.installed |= install;
                m.instance = self.seq;
            }
            Work::Generate { store } => {
                if let Some((id, red)) = store {
                    n.sessions.insert(id, (self.model.clone(), m.instance, red));
                }
            }
        }
        m.stage = Available;
        m.used = self.seq;
        n.completed += 1;
        Ok(())
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = self.finish(false);
    }
}
struct Queue {
    shared: Shared,
    key: u64,
    epoch: u64,
}
impl Drop for Queue {
    fn drop(&mut self) {
        let mut hub = self.shared.lock().unwrap();
        if let Some(n) = hub
            .nodes
            .get_mut(&self.key)
            .filter(|n| n.epoch == self.epoch)
        {
            n.queued -= 1;
        }
    }
}

struct Flight {
    ticket: Ticket,
    prefix: Option<Bytes>,
    end: Option<Bytes>,
    timer: super::clock::Timer,
    signal: Pin<Box<dyn std::future::Future<Output = ()> + Send + Sync>>,
    keys: Arc<Mutex<super::auth::Keys>>,
}
impl Body for Flight {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let f = self.get_mut();
        if f.end.is_none() {
            return Poll::Ready(None);
        }
        if let Some(prefix) = f.prefix.take() {
            return Poll::Ready(Some(Ok(Frame::data(prefix))));
        }
        let canceled = f.signal.as_mut().poll(cx).is_ready();
        if !canceled {
            std::task::ready!(f.timer.as_mut().poll(cx))
        }
        let end = f.end.take().expect("terminal bytes");
        if canceled
            || !f.keys.lock().unwrap().is_live(f.ticket.key)
            || f.ticket.finish(true).is_err()
        {
            return Poll::Ready(Some(Err(io::ErrorKind::ConnectionAborted.into())));
        }
        Poll::Ready(Some(Ok(Frame::data(end))))
    }
}
struct Delivery {
    mime: &'static str,
    start: Option<Bytes>,
    end: Bytes,
    work: Work,
}
enum Action {
    Now(Reply),
    Later(Delivery),
}
fn signal(
    g: &Grant,
    n: &Node,
    queued: bool,
) -> Pin<Box<dyn std::future::Future<Output = ()> + Send + Sync>> {
    let mut reset = Box::pin(
        (if queued { &n.changed } else { &n.reset })
            .clone()
            .notified_owned(),
    );
    reset.as_mut().enable();
    let mut revoked = Box::pin(g.revoked.clone().notified_owned());
    revoked.as_mut().enable();
    Box::pin(async move {
        tokio::select! {_=&mut reset=>{},_=&mut revoked=>{}}
    })
}
pub(super) async fn dispatch(s: &State, g: &Grant, head: &Parts, data: &[u8]) -> Reply {
    if head.uri.query().is_some() || data.len() > 65536 {
        return fail(BAD);
    }
    let v = if data.is_empty() {
        Value::Null
    } else {
        match decode(data, Format::Json) {
            Ok(v) => v,
            Err(_) => return fail(BAD),
        }
    };
    let queued = match head.headers.get("x-mock-queue").map(|h| h.as_bytes()) {
        Some(b"wait") if head.headers.get_all("x-mock-queue").iter().count() == 1 => true,
        None => false,
        _ => return fail(BAD),
    };
    let mut waiting: Option<Queue> = None;
    loop {
        if !s.keys.lock().unwrap().is_live(g.id) {
            return fail(DENIED);
        }
        let (decision, wake) = {
            let mut hub = s.local.lock().unwrap();
            hub.seq += 1;
            let seq = hub.seq;
            let Some(node) = hub.nodes.get_mut(&g.id) else {
                return fail(DENIED);
            };
            if node.stopped {
                return fail(STOP);
            }
            if waiting.as_ref().is_some_and(|w| w.epoch != node.epoch) {
                return fail(STALE);
            }
            let result = wire::admit(node, seq, head, &v);
            let wake = signal(g, node, matches!(&result,Err(e) if *e==BUSY));
            match result {
                Ok(Action::Now(reply)) => return reply,
                Err(BUSY) if queued => {
                    if waiting.is_none() {
                        if node.queued >= 1 {
                            return fail(BUSY);
                        }
                        node.queued += 1;
                        waiting = Some(Queue {
                            shared: s.local.clone(),
                            key: g.id,
                            epoch: node.epoch,
                        });
                    }
                    (None, wake)
                }
                Err(e) => return fail(e),
                Ok(Action::Later(delivery)) => {
                    let model = v["model"].as_str().expect("admitted model").to_owned();
                    let m = node.models.get_mut(&model).expect("known model");
                    let prior = m.stage;
                    let ms = match &delivery.work {
                        Work::Load { .. } => {
                            if let Err(e) = node.reserve(&model, seq) {
                                return fail(e);
                            }
                            100
                        }
                        Work::Generate { .. } => {
                            m.stage = Busy;
                            30
                        }
                    };
                    let ticket = Ticket {
                        shared: s.local.clone(),
                        key: g.id,
                        epoch: node.epoch,
                        model,
                        seq,
                        prior,
                        work: Some(delivery.work),
                    };
                    (
                        Some((ticket, delivery.start, delivery.end, delivery.mime, ms)),
                        wake,
                    )
                }
            }
        };
        let Some((mut ticket, start, end, mime, ms)) = decision else {
            wake.await;
            continue;
        };
        drop(waiting);
        let timer = s.clock.timer(s.clock.now() + ms, None);
        let response = Response::builder()
            .status(200)
            .header("content-type", mime)
            .header("cache-control", "no-store")
            .header("x-content-type-options", "nosniff");
        if start.is_some() {
            let stream = Flight {
                ticket,
                prefix: start,
                end: Some(end),
                timer,
                signal: wake,
                keys: s.keys.clone(),
            };
            return response.body(stream.boxed()).expect("static response");
        }
        tokio::select! {_ = timer=>{},_ = wake=>return fail(STALE)}
        if !s.keys.lock().unwrap().is_live(g.id) {
            return fail(DENIED);
        }
        if let Err(e) = ticket.finish(true) {
            return fail(e);
        }
        return response.body(full(end)).expect("static response");
    }
}
