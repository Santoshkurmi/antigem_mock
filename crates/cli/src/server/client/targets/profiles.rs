//! The host supplies a private, bounded allowlist at launch. Nothing in a
//! project, request, URL, redirect or operator message expands its authority.
use super::*;
use hyper::header::{AUTHORIZATION, COOKIE, HeaderValue};
#[cfg(feature = "development")]
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: String,
    targets: Vec<Definition>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition {
    pub id: String,
    pub kind: String,
    pub address: Ipv4Addr,
    pub host: String,
    pub port: u16,
    pub transport: String,
    ca_der: Option<String>,
    pub methods: BTreeSet<String>,
    pub paths: BTreeSet<String>,
    pub effect: String,
    pub data: String,
    pub ttl_seconds: u64,
    pub calls: u64,
    pub per_second: usize,
    pub operators: BTreeSet<String>,
    #[serde(default)]
    pub capture: bool,
    bearer: Option<String>,
    cookie: Option<(String, String)>,
}
pub(super) struct Profile {
    pub spec: Definition,
    #[cfg(feature = "development")]
    pub tls: Option<Arc<ClientConfig>>,
    pub budget: Mutex<VecDeque<Instant>>,
}
fn identifier(s: &str) -> bool {
    mock_core::session::name(s) && !mock_core::pack::sensitive(s)
}
fn valid_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("//")
        && path.len() <= 512
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-~".contains(&b))
        && !path.split('/').any(|s| matches!(s, "." | ".."))
        && !path.starts_with("/control/")
        && !credentials_in(path)
}
fn valid_secret(s: &str) -> bool {
    (8..=512).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && !b";,\\\"".contains(&b))
        && !credentials_in(s)
        && !mock_core::pack::sensitive(s)
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn private(path: &Path) -> Result<Document> {
    use rustix::fs::{Mode, OFlags, open};
    use std::{fs::File, io::Read, os::unix::fs::MetadataExt};
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map_err(|_| POLICY)?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| POLICY)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o177 != 0
        || meta.uid() != rustix::process::geteuid().as_raw()
    {
        return Err(POLICY);
    }
    let mut bytes = vec![];
    file.take(131073)
        .read_to_end(&mut bytes)
        .map_err(|_| POLICY)?;
    if bytes.len() > 131072 {
        return Err(POLICY);
    }
    parse(&bytes, Format::Json).map_err(|_| POLICY)
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn private(_: &Path) -> Result<Document> {
    Err(POLICY)
}

pub(super) fn load(
    path: Option<&Path>,
    development: bool,
) -> Result<BTreeMap<String, Arc<Profile>>> {
    let Some(path) = path else {
        return Ok(BTreeMap::new());
    };
    let doc = private(path)?;
    if doc.schema != "antigem.targets/v1" || doc.targets.is_empty() || doc.targets.len() > 12 {
        return Err(POLICY);
    }
    let mut profiles = BTreeMap::new();
    for spec in doc.targets {
        let id = spec.id.clone();
        let profile = Profile::new(spec, development)?;
        if profiles.insert(id, Arc::new(profile)).is_some() {
            return Err(POLICY);
        }
    }
    Ok(profiles)
}
impl Profile {
    fn new(spec: Definition, development: bool) -> Result<Self> {
        let loopback = spec.address == Ipv4Addr::LOCALHOST;
        if !identifier(&spec.id)
            || spec.port == 0
            || spec.ttl_seconds == 0
            || spec.ttl_seconds > 3600
            || !(1..=1000).contains(&spec.calls)
            || !(1..=50).contains(&spec.per_second)
            || spec.operators.is_empty()
            || spec.operators.len() > 9
            || !spec.operators.iter().all(|v| identifier(v))
            || spec.methods.is_empty()
            || !spec.methods.iter().all(|m| match spec.effect.as_str() {
                "read" => matches!(m.as_str(), "GET" | "HEAD" | "OPTIONS"),
                "write" => matches!(m.as_str(), "POST" | "PATCH" | "PUT" | "DELETE"),
                _ => false,
            })
            || spec.paths.is_empty()
            || spec.paths.len() > 32
            || !spec.paths.iter().all(|p| valid_path(p))
            || spec.data != "synthetic"
            || spec.bearer.as_deref().is_some_and(|v| !valid_secret(v))
            || spec
                .cookie
                .as_ref()
                .is_some_and(|(k, v)| !identifier(k) || !valid_secret(v))
        {
            return Err(POLICY);
        }
        match spec.kind.as_str() {
            "fixture"
                if loopback
                    && spec.host == "127.0.0.1"
                    && spec.transport == "http"
                    && spec.ca_der.is_none() => {}
            "development"
                if development
                    && cfg!(feature = "development")
                    && spec.transport == "https"
                    && (loopback || spec.address.is_private())
                    && spec.host.contains('.')
                    && spec.host.len() <= 253
                    && !spec.host.ends_with('.')
                    && spec.host.parse::<Ipv4Addr>().is_err()
                    && spec.host.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || b".-".contains(&c)
                    })
                    && spec.ca_der.is_some() => {}
            _ => return Err(POLICY),
        }
        #[cfg(feature = "development")]
        let tls = if let Some(root) = spec.ca_der.as_ref() {
            ServerName::try_from(spec.host.as_str()).map_err(|_| POLICY)?;
            let der = STANDARD.decode(root).map_err(|_| POLICY)?;
            if der.len() > 16384 {
                return Err(POLICY);
            }
            let mut store = RootCertStore::empty();
            store.add(CertificateDer::from(der)).map_err(|_| POLICY)?;
            // Keep the explicit ring provider shared with the distribution build.
            #[allow(deprecated)]
            let mut config = ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_safe_default_protocol_versions()
            .map_err(|_| POLICY)?
            .with_root_certificates(store)
            .with_no_client_auth();
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            config.resumption = rustls::client::Resumption::disabled();
            Some(Arc::new(config))
        } else {
            None
        };
        Ok(Self {
            spec,
            #[cfg(feature = "development")]
            tls,
            budget: Mutex::default(),
        })
    }
    pub fn address(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.spec.address, self.spec.port)
    }
    pub fn authority(&self) -> String {
        format!("{}:{}", self.spec.host, self.spec.port)
    }
    pub fn origin(&self) -> String {
        format!("{}://{}", self.spec.transport, self.authority())
    }
    pub fn view(&self) -> Value {
        let p = &self.spec;
        json!({"id":p.id,"kind":p.kind,"origin":self.origin(),"address":self.address().to_string(),"methods":p.methods,
            "paths":p.paths,"effect":p.effect,"data":p.data,"calls":p.calls,"per_second":p.per_second,"ttl_seconds":p.ttl_seconds,
            "capture_allowed":p.capture,"credential":p.bearer.is_some(),"cookie":p.cookie.is_some(),
            "redirects":"deny","retries":0,"cancellation":"close_connection","tls":p.ca_der.as_ref().map(|_|"private_ca")})
    }
    pub fn prepare(&self, s: &State, mut spec: Box<Spec>) -> Result<Prepared> {
        let p = &self.spec;
        if !matches!(spec.auth, request::Auth::None)
            || !spec.cookies.is_empty()
            || spec.key_id.is_some()
            || spec.keep
            || !p.methods.contains(&spec.method)
            || !spec.path.is_empty()
            || spec.headers.iter().any(|(k, _)| {
                let key = k.to_ascii_lowercase();
                !matches!(
                    key.as_str(),
                    "accept"
                        | "accept-language"
                        | "if-match"
                        | "if-none-match"
                        | "idempotency-key"
                        | "x-request-id"
                ) && !key.starts_with("x-fixture-")
            })
        {
            return Err(DENIED);
        }
        let relative = if spec.url.starts_with('/') {
            spec.url.as_str()
        } else {
            spec.url
                .strip_prefix(&self.origin())
                .filter(|tail| tail.starts_with('/'))
                .ok_or(DENIED)?
        };
        let path = relative.split('?').next().ok_or(DENIED)?;
        if !valid_path(path) || !p.paths.contains(path) {
            return Err(DENIED);
        }
        spec.url = format!("http://127.0.0.1:{}{relative}", p.port);
        let mut prepared = spec.prepare(s, false, Some(p.port))?;
        if prepared.preview["local"] != false
            || !p
                .paths
                .contains(prepared.target.split('?').next().ok_or(DENIED)?)
        {
            return Err(DENIED);
        }
        collection::screen_target(&prepared.data)?;
        let body = String::from_utf8_lossy(&prepared.data);
        if credentials_in(&body)
            || serde_json::from_slice::<Value>(&prepared.data).is_ok_and(|v| hidden(&v))
            || !safe_result(&prepared.data, &[])
            || prepared.data.len() > 65536
        {
            return Err(DENIED);
        }
        if let Some(v) = &p.bearer {
            let value = format!("Bearer {v}");
            prepared.headers.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&value).map_err(|_| POLICY)?,
            );
            prepared.protected.extend([v.clone(), value])
        }
        if let Some((k, v)) = &p.cookie {
            let value = format!("{k}={v}");
            prepared
                .headers
                .insert(COOKIE, HeaderValue::from_str(&value).map_err(|_| POLICY)?);
            prepared.protected.extend([v.clone(), value])
        }
        prepared.address = self.address();
        prepared.preview["url"] = json!(format!("{}{}", self.origin(), prepared.target));
        for secret in &prepared.protected {
            if prepared.preview.to_string().contains(secret) {
                return Err(DENIED);
            }
        }
        prepared.preview["auth"] = json!(if p.bearer.is_some() {
            "[host credential]"
        } else {
            "none"
        });
        prepared.preview["cookies"] = json!(if p.cookie.is_some() {
            "[host cookie]"
        } else {
            "none"
        });
        Ok(prepared)
    }
    pub fn admit(&self) -> Result<()> {
        let mut history = self.budget.lock().unwrap();
        let now = Instant::now();
        history.retain(|at| now.duration_since(*at) < Duration::from_secs(1));
        if history.len() >= self.spec.per_second {
            return Err(RATE);
        }
        history.push_back(now);
        Ok(())
    }
}
