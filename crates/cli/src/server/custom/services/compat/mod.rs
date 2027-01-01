//! A test-only origin. Its certificate and tickets belong to one running listener.
use super::*;
use crate::server::auth::{Keys, random_id};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rcgen::PublicKeyData;
use rustls::{
    ClientConfig, ServerConfig,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName},
};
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
mod fixture;
mod server;

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const BAD: Diagnostic = Diagnostic("invalid_compat");
const STALE: Diagnostic = Diagnostic("compat_revision");
const DENY: Diagnostic = Diagnostic("compat_denied");
const OFF: Diagnostic = Diagnostic("compat_offline");
const BUSY: Diagnostic = Diagnostic("compat_capacity");
const CALLS: usize = 16;
const LIMIT_BYTES: usize = 32768;
const STANDARD_METHODS: [&str; 7] = ["GET", "POST", "HEAD", "PUT", "PATCH", "DELETE", "OPTIONS"];
const PATHS: [&str; 5] = ["/fixture", "/redirect", "/parts", "/slow", "/broken"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    schema: String,
    protocol: String,
    extensions: Vec<String>,
    representation: String,
    max_age: u32,
}
impl Profile {
    pub(super) fn compile(v: &Value) -> Result<Self> {
        files::screen(v)?;
        let p: Self = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
        let mut seen = BTreeSet::new();
        if p.schema != "antigem.compat/v1"
            || !matches!(p.protocol.as_str(), "both" | "http1" | "http2")
            || p.representation.is_empty()
            || p.representation.len() > 8192
            || p.max_age > 300
            || p.extensions.len() > 8
            || p.extensions.iter().any(|m| {
                !(2..=20).contains(&m.len())
                    || !m.bytes().all(|c| c.is_ascii_uppercase() || c == b'-')
                    || matches!(m.as_str(), "TRACE" | "CONNECT" | "TRACK" | "PRI")
                    || STANDARD_METHODS.contains(&m.as_str())
                    || !seen.insert(m)
            })
        {
            return Err(BAD);
        }
        Ok(p)
    }
    fn methods(&self) -> Vec<&str> {
        STANDARD_METHODS
            .into_iter()
            .chain(self.extensions.iter().map(String::as_str))
            .collect()
    }
    fn describe(&self) -> Value {
        json!({"protocol":self.protocol,"methods":self.methods(),"paths":PATHS,"max_body":LIMIT_BYTES,
        "representation":self.representation,"max_age":self.max_age})
    }
    fn protocols(&self) -> Vec<Vec<u8>> {
        match self.protocol.as_str() {
            "http1" => vec![b"http/1.1".to_vec()],
            "http2" => vec![b"h2".to_vec()],
            _ => vec![b"h2".to_vec(), b"http/1.1".to_vec()],
        }
    }
}
struct Identity {
    server: Arc<ServerConfig>,
    cert: CertificateDer<'static>,
    pem: String,
    spki: String,
}
// Select the same ring provider as the existing local target client.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}
impl Identity {
    fn new(p: &Profile) -> Result<Self> {
        let rcgen::CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(vec![LOCAL.to_string()]).map_err(|_| OFF)?;
        let der = cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(signing_key.serialize_der());
        let mut cfg = ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| OFF)?
            .with_no_client_auth()
            .with_single_cert(vec![der.clone()], key.into())
            .map_err(|_| OFF)?;
        cfg.alpn_protocols = p.protocols();
        Ok(Self {
            server: Arc::new(cfg),
            cert: der,
            pem: cert.pem(),
            spki: STANDARD.encode(Sha256::digest(signing_key.subject_public_key_info())),
        })
    }
    fn client(&self, protocol: &[u8]) -> Result<Arc<ClientConfig>> {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(self.cert.clone()).map_err(|_| OFF)?;
        let mut cfg = ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| OFF)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        cfg.alpn_protocols = vec![protocol.to_vec()];
        Ok(Arc::new(cfg))
    }
}

struct Shared {
    port: u16,
    profile: Arc<Profile>,
    key: u64,
    keys: Arc<Mutex<Keys>>,
    ticket: String,
    tls: Identity,
    origin: Option<String>,
    h1: AtomicUsize,
    h2: AtomicUsize,
    rejected: AtomicUsize,
    transfers: AtomicUsize,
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
        json!({"port":self.port,"origin":self.origin,"fingerprint":hash(self.tls.cert.as_ref()),
        "http1":self.h1.load(Ordering::Relaxed),"http2":self.h2.load(Ordering::Relaxed),
        "invalid_tls":self.rejected.load(Ordering::Relaxed),"transfers":self.transfers.load(Ordering::Relaxed),"key_id":self.key,"active":CALLS-self.slots.available_permits(),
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
    fn start(
        profile: Arc<Profile>,
        key: u64,
        keys: Arc<Mutex<Keys>>,
        origin: Option<String>,
    ) -> Result<Self> {
        let listener = std::net::TcpListener::bind((LOCAL, 0)).map_err(|_| OFF)?;
        listener.set_nonblocking(true).map_err(|_| OFF)?;
        let port = listener.local_addr().map_err(|_| OFF)?.port();
        let listener = TcpListener::from_std(listener).map_err(|_| OFF)?;
        let (hold, lease) = tokio::sync::watch::channel(());
        let shared = Arc::new(Shared {
            port,
            tls: Identity::new(&profile)?,
            origin,
            h1: AtomicUsize::new(0),
            h2: AtomicUsize::new(0),
            rejected: AtomicUsize::new(0),
            transfers: AtomicUsize::new(0),
            profile,
            key,
            keys,
            ticket: random_id("web_")?,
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
    #[serde(rename = "compat_status")]
    Status {},
    #[serde(rename = "compat_start")]
    Start {
        service: String,
        expected: u64,
        key_id: u64,
        origin_port: Option<u16>,
    },
    #[serde(rename = "compat_stop")]
    Stop { service: String, expected: u64 },
    #[serde(rename = "compat_ticket")]
    Ticket { service: String, expected: u64 },
    #[serde(rename = "compat_play")]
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
        b.compat.sweep(&|id| keys.is_live(id));
        let (service, expected) = match &a {
            Status {} => {
                let profiles=b.active.iter().flat_map(|plan|&plan.compat_profiles).map(|(id,p)|
                    json!({"service":id,"contract":p.describe(),"listener":b.compat.0.get(id).map(|l|l.shared.status())})).collect::<Vec<_>>();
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
            .and_then(|plan| plan.compat_profiles.get(service))
            .cloned()
            .ok_or(OFF)?;
        if let Start {
            key_id,
            origin_port,
            ..
        } = a
        {
            if origin_port.is_some_and(|v| v < 1024) {
                return Err(BAD);
            }
            let origin = origin_port.map(|port| format!("http://127.0.0.1:{port}"));
            let g = keys.by_id(key_id).ok_or(DENY)?;
            authorize_service(&g, b, DENY)?;
            if let Some(v) = b.compat.0.get(service) {
                if v.shared.key != key_id || v.shared.origin != origin {
                    return Err(DENY);
                }
            } else {
                b.compat.0.insert(
                    service.clone(),
                    Listener::start(p, key_id, s.keys.clone(), origin)?,
                );
            }
            return Ok(b.compat.0[service].shared.status());
        }
        if matches!(a, Stop { .. }) {
            Err(b.compat.0.remove(service).ok_or(OFF)?)
        } else {
            Ok(b.compat.0.get(service).ok_or(OFF)?.shared.clone())
        }
    };
    let shared = match selected {
        Ok(v) => v,
        Err(listener) => return listener.stop().await,
    };
    match a {
        Ticket { .. } => Ok(
            json!({"host":"127.0.0.1","port":shared.port,"ticket":shared.ticket,"certificate":shared.tls.pem,"spki":shared.tls.spki}),
        ),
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
