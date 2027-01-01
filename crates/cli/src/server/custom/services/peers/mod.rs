//! Dedicated loopback fixtures. No imported project can start a listener.
use super::*;
use crate::server::auth::{Keys, random_id};
use std::{
    net::Ipv4Addr,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::oneshot,
    time::timeout,
};
mod playback;
mod transport;
mod wire;
pub(super) use wire::Profile;
use wire::{MAX, hex, unhex};
const TICKET: usize = 48;
const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const BAD: Diagnostic = Diagnostic("invalid_peer");
const DENY: Diagnostic = Diagnostic("peer_denied");
const STALE: Diagnostic = Diagnostic("peer_revision");
const OFF: Diagnostic = Diagnostic("peer_offline");
const BUSY: Diagnostic = Diagnostic("peer_capacity");
const WAIT: Diagnostic = Diagnostic("peer_timeout");
#[derive(Clone)]
struct Log {
    ledger: Arc<Mutex<Ledger>>,
    keys: Arc<Mutex<Keys>>,
    key: u64,
    stopped: tokio::sync::watch::Receiver<()>,
}
impl Log {
    fn lock(&self) -> std::sync::LockResult<std::sync::MutexGuard<'_, Ledger>> {
        self.ledger.lock()
    }
    fn live(&self) -> bool {
        self.stopped.has_changed().is_ok() && self.keys.lock().unwrap().is_live(self.key)
    }
}

struct Ledger {
    start: Instant,
    active: usize,
    permits: BTreeMap<u16, (String, Instant)>,
    history: VecDeque<Value>,
}
impl Ledger {
    fn note(&mut self, port: u16, event: &str, bytes: usize) {
        if self.history.len() >= 64 {
            self.history.pop_front();
        }
        self.history.push_back(json!({"ms":self.start.elapsed().as_millis() as u64,"port":port,"event":event,"bytes":bytes}));
    }
    fn prune(&mut self) {
        self.permits.retain(|_, (_, until)| *until > Instant::now());
    }
    fn claim(&mut self, port: u16, ticket: &[u8]) -> bool {
        self.prune();
        if !self
            .permits
            .get(&port)
            .is_some_and(|(code, _)| code.as_bytes() == ticket)
        {
            return false;
        }
        self.permits.remove(&port);
        self.active += 1;
        self.note(port, "admitted", 0);
        true
    }
}
#[derive(Clone)]
struct Endpoint {
    profile: Arc<Profile>,
    port: u16,
    log: Log,
}
impl Endpoint {
    fn permit(&self, port: u16) -> Result<String> {
        if port < 1024 || port == self.port {
            return Err(BAD);
        }
        let mut log = self.log.lock().unwrap();
        log.prune();
        if log.active + log.permits.len() >= self.profile.capacity
            || log.permits.contains_key(&port)
        {
            return Err(BUSY);
        }
        let ticket = random_id("")?;
        log.permits.insert(
            port,
            (ticket.clone(), Instant::now() + Duration::from_secs(10)),
        );
        Ok(ticket)
    }
}
struct Running {
    endpoint: Endpoint,
    key: u64,
    lease: Option<tokio::sync::watch::Sender<()>>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for Running {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort()
        }
    }
}
impl Running {
    fn bind(p: Arc<Profile>, key: u64, keys: Arc<Mutex<Keys>>) -> Result<Self> {
        let (lease, stopped) = tokio::sync::watch::channel(());
        let ledger = Arc::new(Mutex::new(Ledger {
            start: Instant::now(),
            active: 0,
            permits: Default::default(),
            history: Default::default(),
        }));
        let log = Log {
            keys,
            key,
            stopped,
            ledger,
        };
        let (stop, done) = oneshot::channel();
        let (port, task) = if p.udp() {
            let sock = std::net::UdpSocket::bind((LOCAL, 0)).map_err(|_| OFF)?;
            sock.set_nonblocking(true).map_err(|_| OFF)?;
            let port = sock.local_addr().map_err(|_| OFF)?.port();
            let sock = UdpSocket::from_std(sock).map_err(|_| OFF)?;
            (
                port,
                tokio::spawn(transport::udp(sock, p.clone(), log.clone(), done)),
            )
        } else {
            let sock = std::net::TcpListener::bind((LOCAL, 0)).map_err(|_| OFF)?;
            sock.set_nonblocking(true).map_err(|_| OFF)?;
            let port = sock.local_addr().map_err(|_| OFF)?.port();
            let sock = TcpListener::from_std(sock).map_err(|_| OFF)?;
            (
                port,
                tokio::spawn(transport::tcp(sock, p.clone(), log.clone(), done)),
            )
        };
        Ok(Self {
            endpoint: Endpoint {
                profile: p,
                port,
                log,
            },
            key,
            lease: Some(lease),
            stop: Some(stop),
            task: Some(task),
        })
    }
    async fn close(mut self) -> Result<Value> {
        self.lease.take();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(t) = self.task.take() {
            t.await.map_err(|_| OFF)?
        }
        Ok(json!({"closed":true,"port":self.endpoint.port}))
    }
}
#[derive(Default)]
pub(super) struct Hub(BTreeMap<String, Running>);
impl Hub {
    pub(super) fn reset(&mut self) {
        self.0.clear()
    }
    pub(super) fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        self.0
            .retain(|_, r| live(r.key) && r.task.as_ref().is_some_and(|t| !t.is_finished()))
    }
    fn view(&self, revision: u64) -> Value {
        let mut listeners = vec![];
        for (id, r) in &self.0 {
            let e = &r.endpoint;
            let mut l = e.log.lock().unwrap();
            l.prune();
            listeners.push(
                json!({"service":id,"port":e.port,"transport":e.profile.transport,"key_id":r.key,
    "active":l.active,"pending":l.permits.len(),"events":l.history,"capacity":e.profile.capacity}),
            );
        }
        json!({"revision":revision,"host":"127.0.0.1","listeners":listeners})
    }
}
fn one() -> u64 {
    1
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    #[serde(rename = "peer_status")]
    Status {},
    #[serde(rename = "peer_start")]
    Start {
        service: String,
        expected: u64,
        #[serde(default = "one")]
        key_id: u64,
    },
    #[serde(rename = "peer_stop")]
    Stop { service: String, expected: u64 },
    #[serde(rename = "peer_permit")]
    Permit {
        service: String,
        expected: u64,
        source_port: u16,
    },
    #[serde(rename = "peer_client")]
    Client {
        service: String,
        expected: u64,
        packets: Vec<playback::Packet>,
    },
}
async fn execute(s: &State, a: Action, host: bool) -> Result<Value> {
    let registry = s.services.as_ref().ok_or(OFF)?;
    let (service, expected) = match &a {
        Action::Status {} => {
            let b = registry.lock().unwrap();
            return Ok(b.peers.view(b.revision));
        }
        Action::Start {
            service, expected, ..
        }
        | Action::Stop { service, expected }
        | Action::Permit {
            service, expected, ..
        }
        | Action::Client {
            service, expected, ..
        } => (service, *expected),
    };
    enum Request {
        Stop(Running),
        Use(Endpoint),
    }
    let running = {
        let keys = s.keys.lock().unwrap();
        let mut b = registry.lock().unwrap();
        if b.revision != expected {
            return Err(STALE);
        }
        let p = b
            .active
            .as_ref()
            .and_then(|plan| plan.peer_profiles.get(service))
            .ok_or(OFF)?
            .clone();
        b.peers.sweep(&|id| keys.is_live(id));
        if let Action::Start { key_id, .. } = a {
            let g = keys.by_id(key_id).ok_or(DENY)?;
            if g.scopes != Some([Scope::Service].into())
                || g.provider.is_some()
                || g.models.is_some()
            {
                return Err(DENY);
            }
            if !b.peers.0.contains_key(service) {
                b.peers
                    .0
                    .insert(service.clone(), Running::bind(p, key_id, s.keys.clone())?);
            }
            if b.peers.0[service].key != key_id {
                return Err(DENY);
            }
            return Ok(b.peers.view(expected));
        }
        if matches!(a, Action::Stop { .. }) {
            Request::Stop(b.peers.0.remove(service).ok_or(OFF)?)
        } else {
            Request::Use(b.peers.0.get(service).ok_or(OFF)?.endpoint.clone())
        }
    };
    let endpoint = match running {
        Request::Stop(listener) => return listener.close().await,
        Request::Use(endpoint) => endpoint,
    };
    match a {
        Action::Permit { source_port, .. } if host => Ok(
            json!({"ticket":endpoint.permit(source_port)?,"port":endpoint.port,"expires_ms":10000}),
        ),
        Action::Client { packets, .. } => {
            let mut stopped = endpoint.log.stopped.clone();
            tokio::select! {
                biased;
                _=stopped.changed()=>Err(OFF),
                result=timeout(Duration::from_secs(6), playback::play(endpoint, packets))=>result.unwrap_or(Err(WAIT))
            }
        }
        _ => Err(DENY),
    }
}
pub(in crate::server) async fn manage(s: &State, bytes: &[u8], host: bool) -> Reply {
    let result = match parse(bytes, Format::Json) {
        Ok(a) => execute(s, a, host).await,
        Err(_) => Err(BAD),
    };
    result.map_or_else(
        |e| {
            error(
                match e {
                    STALE => 409,
                    DENY => 403,
                    OFF => 404,
                    BUSY => 429,
                    WAIT => 408,
                    _ => 400,
                },
                e.0,
            )
        },
        |v| json_reply(200, v),
    )
}
