//! Volatile, explicitly activated MQTT devices. No uplinks or imported grants.
use super::*;
use crate::server::auth::{Keys, random_id};
use std::{
    net::Ipv4Addr,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
mod book;
mod client;
mod server;
mod wire;

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const BAD: Diagnostic = Diagnostic("invalid_mqtt");
const STALE: Diagnostic = Diagnostic("mqtt_revision");
const OFF: Diagnostic = Diagnostic("mqtt_offline");
const BUSY: Diagnostic = Diagnostic("mqtt_capacity");
const DENY: Diagnostic = Diagnostic("mqtt_denied");
const VERSION: Diagnostic = Diagnostic("mqtt_version");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    tenant: String,
    id: String,
    publish: Vec<String>,
    subscribe: Vec<String>,
    #[serde(default)]
    simulated: bool,
}
impl Rule {
    fn permits(&self, topic: &str, write: bool) -> bool {
        let root = topic.split('/').next().unwrap_or_default();
        let list = if write {
            &self.publish
        } else {
            &self.subscribe
        };
        list.iter().any(|s| s == root)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    schema: String,
    version: String,
    session_seconds: u64,
    devices: Vec<Rule>,
}
impl Profile {
    pub(super) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let p: Self = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        if p.schema != "antigem.mqtt/v1" || p.version != "3.1.1" {
            return Err(VERSION);
        }
        if !(1..=3600).contains(&p.session_seconds) || p.devices.is_empty() || p.devices.len() > 16
        {
            return Err(BAD);
        }
        let mut seen = BTreeSet::new();
        for d in &p.devices {
            if !safe(&d.tenant)
                || !safe(&d.id)
                || d.id.len() > 23
                || !seen.insert((&d.tenant, &d.id))
                || !(1..=16).contains(&(d.publish.len() + d.subscribe.len()))
                || d.publish
                    .iter()
                    .chain(&d.subscribe)
                    .any(|root| root.contains('/') || !wire::topic(root, false))
            {
                return Err(BAD);
            }
        }
        Ok(p)
    }
    fn ttl(&self) -> Duration {
        Duration::from_secs(self.session_seconds)
    }
    fn rule(&self, tenant: &str, id: &str) -> Result<&Rule> {
        self.devices
            .iter()
            .find(|d| d.tenant == tenant && d.id == id)
            .ok_or(DENY)
    }
}
#[derive(Clone)]
struct Shared {
    port: u16,
    profile: Arc<Profile>,
    ledger: Arc<Mutex<BTreeMap<String, book::Tenant>>>,
    key: u64,
    keys: Arc<Mutex<Keys>>,
    lease: tokio::sync::watch::Receiver<()>,
}
impl Shared {
    fn live(&self) -> bool {
        self.lease.has_changed().is_ok() && self.keys.lock().unwrap().is_live(self.key)
    }
    fn status(&self, id: &str) -> Value {
        let mut all = self.ledger.lock().unwrap();
        let tenants = all
            .iter_mut()
            .map(|(k, t)| (k.clone(), t.status()))
            .collect::<BTreeMap<_, _>>();
        json!({"service":id,"port":self.port,"key_id":self.key,"tenants":tenants})
    }
}
struct Broker {
    shared: Shared,
    task: Option<tokio::task::JoinHandle<()>>,
    done: Option<tokio::sync::oneshot::Sender<()>>,
    hold: Option<tokio::sync::watch::Sender<()>>,
}
impl Drop for Broker {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort()
        }
    }
}
impl Broker {
    fn start(profile: Arc<Profile>, key: u64, keys: Arc<Mutex<Keys>>) -> Result<Self> {
        let listener = std::net::TcpListener::bind((LOCAL, 0)).map_err(|_| OFF)?;
        listener.set_nonblocking(true).map_err(|_| OFF)?;
        let port = listener.local_addr().map_err(|_| OFF)?.port();
        let listener = TcpListener::from_std(listener).map_err(|_| OFF)?;
        let ledger = profile
            .devices
            .iter()
            .map(|r| (r.tenant.clone(), book::Tenant::default()))
            .collect();
        let (hold, lease) = tokio::sync::watch::channel(());
        let shared = Shared {
            port,
            profile,
            ledger: Arc::new(Mutex::new(ledger)),
            key,
            keys,
            lease,
        };
        let (done, rx) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(server::listen(listener, shared.clone(), rx));
        Ok(Self {
            shared,
            task: Some(task),
            hold: Some(hold),
            done: Some(done),
        })
    }
    async fn close(mut self) -> Result<Value> {
        self.hold.take();
        self.done.take();
        if let Some(task) = self.task.take() {
            task.await.map_err(|_| OFF)?
        }
        Ok(json!({"closed":true}))
    }
}
#[derive(Default)]
pub(super) struct Hub(BTreeMap<String, Broker>);
impl Hub {
    pub(super) fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        self.0
            .retain(|_, b| live(b.shared.key) && b.task.as_ref().is_some_and(|t| !t.is_finished()))
    }
    pub(super) fn reset(&mut self) {
        self.0.clear()
    }
    fn view(&self, revision: u64) -> Value {
        let brokers = self
            .0
            .iter()
            .map(|(id, b)| b.shared.status(id))
            .collect::<Vec<_>>();
        json!({"revision":revision,"brokers":brokers})
    }
}
fn one() -> u64 {
    1
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    #[serde(rename = "mqtt_status")]
    Status {},
    #[serde(rename = "mqtt_start")]
    Start {
        service: String,
        expected: u64,
        #[serde(default = "one")]
        key_id: u64,
    },
    #[serde(rename = "mqtt_stop")]
    Stop { service: String, expected: u64 },
    #[serde(rename = "mqtt_ticket")]
    Ticket {
        service: String,
        expected: u64,
        tenant: String,
        device: String,
    },
    #[serde(rename = "mqtt_play")]
    Play {
        service: String,
        expected: u64,
        tenant: String,
        device: String,
        filter: Option<String>,
        steps: Vec<client::Step>,
    },
    #[serde(rename = "mqtt_snapshot")]
    Snapshot {
        service: String,
        expected: u64,
        tenant: String,
    },
    #[serde(rename = "mqtt_purge")]
    Purge {
        service: String,
        expected: u64,
        tenant: String,
    },
    #[serde(rename = "mqtt_restore")]
    Restore {
        service: String,
        expected: u64,
        tenant: String,
    },
}
async fn execute(s: &State, action: Action, owner: bool) -> Result<Value> {
    use Action::*;
    let registry = s.services.as_ref().ok_or(OFF)?;
    let (service, expected) = match &action {
        Status {} => {
            let b = registry.lock().unwrap();
            return Ok(b.mqtt.view(b.revision));
        }
        Start {
            service, expected, ..
        }
        | Stop { service, expected }
        | Ticket {
            service, expected, ..
        }
        | Play {
            service, expected, ..
        }
        | Snapshot {
            service, expected, ..
        }
        | Purge {
            service, expected, ..
        }
        | Restore {
            service, expected, ..
        } => (service, *expected),
    };
    if !owner && !matches!(action, Play { .. }) {
        return Err(DENY);
    }
    let selected = {
        let keys = s.keys.lock().unwrap();
        let mut b = registry.lock().unwrap();
        if b.revision != expected {
            return Err(STALE);
        }
        let p = b
            .active
            .as_ref()
            .and_then(|plan| plan.mqtt_profiles.get(service))
            .cloned()
            .ok_or(OFF)?;
        b.mqtt.sweep(&|id| keys.is_live(id));
        if let Start { key_id, .. } = action {
            let g = keys.by_id(key_id).ok_or(DENY)?;
            if g.scopes != Some([Scope::Service].into())
                || g.models.is_some()
                || g.provider.is_some()
            {
                return Err(DENY);
            }
            if let Some(v) = b.mqtt.0.get(service) {
                if v.shared.key != key_id {
                    return Err(DENY);
                }
            } else {
                b.mqtt
                    .0
                    .insert(service.clone(), Broker::start(p, key_id, s.keys.clone())?);
            }
            return Ok(b.mqtt.view(expected));
        }
        if matches!(action, Stop { .. }) {
            Err(b.mqtt.0.remove(service).ok_or(OFF)?)
        } else {
            Ok(b.mqtt.0.get(service).ok_or(OFF)?.shared.clone())
        }
    };
    let shared = match selected {
        Ok(shared) => shared,
        Err(broker) => return broker.close().await,
    };
    match action {
        Play {
            tenant,
            device,
            filter,
            steps,
            ..
        } => {
            let mut lease = shared.lease.clone();
            tokio::select! {
                biased;
                _=lease.changed()=>Err(OFF),
                res=timeout(Duration::from_secs(6),client::run(shared,&tenant,&device,filter,steps))=>res.unwrap_or(Err(BUSY))
            }
        }
        Ticket { tenant, device, .. } => {
            if shared.profile.rule(&tenant, &device)?.simulated {
                return Err(DENY);
            }
            let code = shared
                .ledger
                .lock()
                .unwrap()
                .get_mut(&tenant)
                .ok_or(DENY)?
                .credential(&device)?;
            Ok(
                json!({"host":"127.0.0.1","port":shared.port,"username":tenant,"password":code,"client_id":device}),
            )
        }
        Snapshot { ref tenant, .. } | Purge { ref tenant, .. } | Restore { ref tenant, .. } => {
            let mut all = shared.ledger.lock().unwrap();
            let t = all.get_mut(tenant).ok_or(DENY)?;
            match action {
                Snapshot { .. } => t.checkpoint(),
                Purge { .. } => t.purge(),
                _ => t.restore(shared.profile.ttl())?,
            }
            Ok(t.status())
        }
        _ => Err(BAD),
    }
}
pub(in crate::server) async fn manage(s: &State, bytes: &[u8], owner: bool) -> Reply {
    let result = match parse(bytes, Format::Json) {
        Ok(a) => execute(s, a, owner).await,
        Err(_) => Err(BAD),
    };
    result.map_or_else(
        |e| {
            error(
                match e {
                    DENY => 403,
                    STALE => 409,
                    OFF => 404,
                    BUSY => 429,
                    _ => 400,
                },
                e.0,
            )
        },
        |v| json_reply(200, v),
    )
}
