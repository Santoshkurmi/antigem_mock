//! A reviewed protobuf contract on a private, explicitly started h2c listener.
use super::*;
use crate::server::auth::{Keys, random_id};
use prost_reflect::{DescriptorPool, DynamicMessage, MessageDescriptor, prost::Message};
use std::{
    net::Ipv4Addr,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};
mod client;
mod server;
mod wire;

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const BAD: Diagnostic = Diagnostic("invalid_grpc");
const STALE: Diagnostic = Diagnostic("grpc_revision");
const OFF: Diagnostic = Diagnostic("grpc_offline");
const BUSY: Diagnostic = Diagnostic("grpc_capacity");
const DENY: Diagnostic = Diagnostic("grpc_denied");
const UNSUPPORTED_RPC: Diagnostic = Diagnostic("grpc_profile_unsupported");
const REVIEWED: &str = "09bfdea3873966eff8e5e4ade6b8cc39757c9ad34097cec89cc4ec0952b6a69a";
const LIMIT_BYTES: usize = 16384;
const CALLS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    compression: String,
    reflection: bool,
    interval_ms: u64,
    descriptor: Vec<u8>,
}
pub(super) struct Profile {
    sample: MessageDescriptor,
    methods: BTreeMap<String, (bool, bool)>,
    interval: Duration,
}
impl Profile {
    pub(super) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let cfg: Config = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        if cfg.schema != "antigem.grpc/v1" || cfg.compression != "identity" || cfg.reflection {
            return Err(UNSUPPORTED_RPC);
        }
        if cfg.descriptor.len() > 4096 || !(1..=250).contains(&cfg.interval_ms) {
            return Err(BAD);
        }
        let bytes = cfg.descriptor;
        if format!("{:x}", Sha256::digest(&bytes)) != REVIEWED {
            return Err(UNSUPPORTED_RPC);
        }
        let pool = DescriptorPool::decode(bytes.as_slice()).map_err(|_| BAD)?;
        let sample = pool.get_message_by_name("demo.v1.Sample").ok_or(BAD)?;
        let mut methods = BTreeMap::new();
        for m in pool
            .get_service_by_name("demo.v1.Station")
            .ok_or(BAD)?
            .methods()
        {
            if m.input() != sample || m.output() != sample {
                return Err(BAD);
            }
            methods.insert(
                m.name().to_string(),
                (m.is_client_streaming(), m.is_server_streaming()),
            );
        }
        Ok(Self {
            sample,
            methods,
            interval: Duration::from_millis(cfg.interval_ms),
        })
    }
    fn describe(&self) -> Value {
        let fields=self.sample.fields().map(|f|{
            let kind=f.kind();
            let names=kind.as_enum().map(|e|e.values().map(|v|v.name().to_owned()).collect::<Vec<_>>());
            json!({"name":f.name(),"number":f.number(),"type":f.field_descriptor_proto().r#type().as_str_name(),
                "presence":f.supports_presence(),"list":f.is_list(),"map":f.is_map(),"enum":names,
                "oneof":f.containing_oneof().filter(|v|!v.is_synthetic()).map(|v|v.name().to_owned())})
        }).collect::<Vec<_>>();
        json!({"sha256":REVIEWED,"type":self.sample.full_name(),"fields":fields,"methods":self.methods,
            "source":include_str!("station.proto"),"interval_ms":self.interval.as_millis()})
    }
    fn decode(&self, bytes: &[u8]) -> Result<DynamicMessage> {
        if bytes.len() > LIMIT_BYTES {
            return Err(BAD);
        }
        let message = DynamicMessage::decode(self.sample.clone(), bytes).map_err(|_| BAD)?;
        if message.encoded_len() > LIMIT_BYTES
            || message.unknown_fields().take(33).count() > 32
            || message
                .get_field_by_name("readings")
                .and_then(|v| v.as_list().map(<[_]>::len))
                .unwrap_or_default()
                > 256
            || message
                .get_field_by_name("labels")
                .and_then(|v| v.as_map().map(|m| m.len()))
                .unwrap_or_default()
                > 32
        {
            return Err(BAD);
        }
        Ok(message)
    }
}
struct Shared {
    port: u16,
    profile: Arc<Profile>,
    key: u64,
    keys: Arc<Mutex<Keys>>,
    ticket: String,
    slots: Semaphore,
    finished: AtomicUsize,
    cancelled: AtomicUsize,
    lease: tokio::sync::watch::Receiver<()>,
}
impl Shared {
    fn live(&self) -> bool {
        self.lease.has_changed().is_ok() && self.keys.lock().unwrap().is_live(self.key)
    }
    fn status(&self) -> Value {
        json!({"port":self.port,"key_id":self.key,"active":CALLS-self.slots.available_permits(),
            "finished":self.finished.load(Ordering::Relaxed),"cancelled":self.cancelled.load(Ordering::Relaxed)})
    }
}
struct Listener {
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
    hold: Option<tokio::sync::watch::Sender<()>>,
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort()
    }
}
impl Listener {
    fn start(profile: Arc<Profile>, key: u64, keys: Arc<Mutex<Keys>>) -> Result<Self> {
        let listener = std::net::TcpListener::bind((LOCAL, 0)).map_err(|_| OFF)?;
        listener.set_nonblocking(true).map_err(|_| OFF)?;
        let port = listener.local_addr().map_err(|_| OFF)?.port();
        let listener = TcpListener::from_std(listener).map_err(|_| OFF)?;
        let (hold, lease) = tokio::sync::watch::channel(());
        let shared = Arc::new(Shared {
            port,
            profile,
            key,
            keys,
            ticket: random_id("rpc_")?,
            slots: Semaphore::new(CALLS),
            finished: AtomicUsize::new(0),
            cancelled: AtomicUsize::new(0),
            lease,
        });
        let task = tokio::spawn(server::listen(listener, shared.clone()));
        Ok(Self {
            shared,
            task,
            hold: Some(hold),
        })
    }
    async fn stop(mut self) -> Result<Value> {
        self.hold.take();
        (&mut self.task).await.map_err(|_| OFF)?;
        Ok(json!({"closed":true}))
    }
}
#[derive(Default)]
pub(super) struct Hub(BTreeMap<String, Listener>);
impl Hub {
    pub(super) fn reset(&mut self) {
        self.0.clear()
    }
    pub(super) fn sweep(&mut self, live: &impl Fn(u64) -> bool) {
        self.0
            .retain(|_, l| live(l.shared.key) && !l.task.is_finished())
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Action {
    #[serde(rename = "grpc_status")]
    Status {},
    #[serde(rename = "grpc_start")]
    Start {
        service: String,
        expected: u64,
        key_id: u64,
    },
    #[serde(rename = "grpc_stop")]
    Stop { service: String, expected: u64 },
    #[serde(rename = "grpc_ticket")]
    Ticket { service: String, expected: u64 },
    #[serde(rename = "grpc_play")]
    Play {
        service: String,
        expected: u64,
        call: client::Script,
    },
}
async fn execute(s: &State, a: Action, owner: bool) -> Result<Value> {
    use Action::*;
    let registry = s.services.as_ref().ok_or(OFF)?;
    let selected = {
        let keys = s.keys.lock().unwrap();
        let mut book = registry.lock().unwrap();
        let b = &mut *book;
        b.grpc.sweep(&|id| keys.is_live(id));
        let (service, expected) = match &a {
            Status {} => {
                let profiles=b.active.iter().flat_map(|plan|&plan.grpc_profiles).map(|(id,p)|
                    json!({"service":id,"contract":p.describe(),"listener":b.grpc.0.get(id).map(|l|l.shared.status())})).collect::<Vec<_>>();
                return Ok(json!({"revision":b.revision,"profiles":profiles}));
            }
            Start {
                service, expected, ..
            }
            | Stop { service, expected }
            | Ticket { service, expected }
            | Play {
                service, expected, ..
            } => (service, *expected),
        };
        if !owner {
            return Err(DENY);
        }
        if b.revision != expected {
            return Err(STALE);
        }
        let p = b
            .active
            .as_ref()
            .and_then(|plan| plan.grpc_profiles.get(service))
            .cloned()
            .ok_or(OFF)?;
        if let Start { key_id, .. } = a {
            let g = keys.by_id(key_id).ok_or(DENY)?;
            if g.scopes != Some([Scope::Service].into())
                || g.models.is_some()
                || g.provider.is_some()
            {
                return Err(DENY);
            }
            if let Some(v) = b.grpc.0.get(service) {
                if v.shared.key != key_id {
                    return Err(DENY);
                }
            } else {
                b.grpc
                    .0
                    .insert(service.clone(), Listener::start(p, key_id, s.keys.clone())?);
            }
            return Ok(b.grpc.0[service].shared.status());
        }
        if matches!(a, Stop { .. }) {
            Err(b.grpc.0.remove(service).ok_or(OFF)?)
        } else {
            Ok(b.grpc.0.get(service).ok_or(OFF)?.shared.clone())
        }
    };
    let shared = match selected {
        Ok(v) => v,
        Err(listener) => return listener.stop().await,
    };
    match a {
        Ticket { .. } => Ok(json!({"host":"127.0.0.1","port":shared.port,"ticket":shared.ticket})),
        Play { call, .. } => {
            let mut lease = shared.lease.clone();
            tokio::select! {biased;
                _=lease.changed()=>Err(OFF),
                r=timeout(Duration::from_secs(7),client::run(&shared,call))=>r.unwrap_or(Err(BUSY))
            }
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
