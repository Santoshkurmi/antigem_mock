//! Resolve a declarative request into exactly one owner-approved local peer.
//! URL selection never uses DNS, ambient credentials, redirects or proxies.
use super::*;
use hyper::{
    HeaderMap,
    header::{HeaderName, HeaderValue},
};
use std::net::{Ipv4Addr, SocketAddrV4};

pub(super) type Pairs = Vec<(String, String)>;
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    pub url: String,
    pub method: String,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub path: BTreeMap<String, String>,
    #[serde(default)]
    pub query: Pairs,
    #[serde(default)]
    pub headers: Pairs,
    #[serde(default)]
    pub cookies: Pairs,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub body: Body,
    pub key_id: Option<u64>,
    #[serde(default = "timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub keep: bool,
}
fn timeout_ms() -> u64 {
    5000
}
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Auth {
    #[default]
    None,
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        value: String,
    },
    ApiKey {
        value: String,
    },
}
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Body {
    #[default]
    Empty,
    Json {
        value: Value,
    },
    Text {
        value: String,
    },
    Raw {
        media: String,
        value: String,
    },
    Binary {
        media: String,
        base64: String,
    },
    Form {
        fields: Pairs,
    },
    Multipart {
        parts: Vec<Part>,
    },
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Part {
    pub(super) name: String,
    pub(super) filename: Option<String>,
    pub(super) media: Option<String>,
    pub(super) value: Option<String>,
    pub(super) base64: Option<String>,
}

pub(super) struct Prepared {
    pub address: SocketAddrV4,
    pub method: String,
    pub target: String,
    pub headers: HeaderMap,
    pub data: Bytes,
    pub preview: Value,
    pub deadline: Duration,
    pub protected: Vec<String>,
}

fn checked_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn component(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char)
        } else {
            write!(out, "%{b:02X}").unwrap()
        }
    }
    out
}
pub(super) fn private_name(key: &str) -> bool {
    let name = key.to_ascii_lowercase();
    name == "key"
        || [
            "authorization",
            "api-key",
            "api_key",
            "apikey",
            "access-key",
            "service-key",
            "token",
            "secret",
            "password",
            "credential",
            "cookie",
            "signature",
        ]
        .iter()
        .any(|s| name.contains(s))
}

fn header_value(s: &str) -> Result<HeaderValue> {
    if s.len() > 4096 || s.bytes().any(|b| !b.is_ascii_graphic() && b != b' ') {
        return Err(INVALID);
    }
    HeaderValue::from_str(s).map_err(|_| INVALID)
}
pub(super) fn ordinary_header(name: &str) -> Result<HeaderName> {
    let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| INVALID)?;
    let k = name.as_str();
    if private_name(k)
        || k.starts_with("x-forwarded-")
        || credentials_in(k)
        || k.len() > 128
        || k.starts_with("sec-")
        || k.starts_with("proxy-")
        || matches!(
            k,
            "x-mock-resume"
                | "x-mock-cursor"
                | "content-length"
                | "host"
                | "connection"
                | "upgrade"
                | "content-type"
                | "transfer-encoding"
                | "origin"
                | "te"
                | "trailer"
                | "expect"
                | "forwarded"
                | "x-http-method-override"
        )
    {
        return Err(DENIED);
    }
    Ok(name)
}
fn cookie(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && !b";,\"\\".contains(&b))
}
pub(super) fn mime(s: &str) -> Result<&str> {
    let kind = if let Some((kind, charset)) = s.split_once(';') {
        if !matches!(
            charset.to_ascii_lowercase().as_str(),
            "charset=utf-8" | " charset=utf-8"
        ) {
            return Err(INVALID);
        }
        kind
    } else {
        s
    };
    if !kind.split_once('/').is_some_and(|(a, b)| {
        checked_name(a)
            && !b.is_empty()
            && b.len() <= 96
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
    }) {
        return Err(INVALID);
    }
    Ok(s)
}

impl Spec {
    pub(super) fn resolve(&self, text: &str, escape: bool) -> Result<String> {
        let mut pending = text;
        let mut out = String::new();
        while let Some((left, rest)) = pending.split_once("{{") {
            let (name, right) = rest.split_once("}}").ok_or(INVALID)?;
            let v = self
                .variables
                .get(name)
                .ok_or(Diagnostic("unresolved_variable"))?;
            if out.len() + left.len() + v.len() > 65536 {
                return Err(LIMIT);
            }
            out.push_str(left);
            if escape {
                out.push_str(&component(v))
            } else {
                out.push_str(v)
            }
            pending = right;
        }
        out.push_str(pending);
        if out.len() > 65536 {
            return Err(LIMIT);
        }
        Ok(out)
    }
    fn json(&self, value: &mut Value, budget: &mut usize) -> Result<()> {
        match value {
            Value::String(v) => {
                *v = self.resolve(v, false)?;
                *budget = budget.checked_sub(v.len()).ok_or(LIMIT)?
            }
            Value::Array(a) => {
                for child in a {
                    self.json(child, budget)?
                }
            }
            Value::Object(m) => {
                for child in m.values_mut() {
                    self.json(child, budget)?
                }
            }
            _ => (),
        }
        Ok(())
    }
    fn body(&self) -> Result<(Option<String>, Vec<u8>, Value)> {
        const BOUNDARY: &str = "antigem-client-form-v1";
        let (ty, bytes, summary) = match &self.body {
            Body::Empty => return Ok((None, vec![], Value::Null)),
            Body::Json { value } => {
                let mut v = value.clone();
                self.json(&mut v, &mut 262144)?;
                let raw = v.to_string().into_bytes();
                let preview = if hidden(&v) { json!("[redacted]") } else { v };
                ("application/json".into(), raw, preview)
            }
            Body::Raw { value, .. } | Body::Text { value } => {
                let raw = self.resolve(value, false)?;
                let media = if let Body::Raw { media, .. } = &self.body {
                    mime(media)?
                } else {
                    "text/plain"
                };
                (
                    media.to_owned(),
                    raw.as_bytes().to_vec(),
                    json!({"bytes":raw.len()}),
                )
            }
            Body::Binary { media, base64 } => {
                let raw = STANDARD.decode(base64).map_err(|_| INVALID)?;
                (mime(media)?.into(), raw, json!({"binary":true}))
            }
            Body::Form { fields } => {
                if fields.len() > 128 {
                    return Err(LIMIT);
                }
                let mut form = form_urlencoded::Serializer::new(String::new());
                let mut keys = vec![];
                let mut remaining = MAX_RESPONSE;
                for (k, v) in fields {
                    if !checked_name(k) {
                        return Err(INVALID);
                    }
                    let value = self.resolve(v, false)?;
                    remaining = remaining
                        .checked_sub(value.len() + k.len() + 1)
                        .ok_or(LIMIT)?;
                    form.append_pair(k, &value);
                    keys.push(k)
                }
                (
                    "application/x-www-form-urlencoded".into(),
                    form.finish().into_bytes(),
                    json!({"fields":keys}),
                )
            }
            Body::Multipart { parts } => {
                if parts.is_empty() || parts.len() > 16 {
                    return Err(LIMIT);
                }
                let mut out = vec![];
                let mut details = vec![];
                for part in parts {
                    if !checked_name(&part.name) {
                        return Err(INVALID);
                    }
                    let mut head = format!(
                        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"",
                        part.name
                    );
                    if let Some(file) = &part.filename {
                        if file.is_empty()
                            || file.starts_with('.')
                            || file.contains("..")
                            || file.len() > 96
                            || !file
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                        {
                            return Err(INVALID);
                        }
                        head += &format!("; filename=\"{file}\"");
                    }
                    if let Some(media) = &part.media {
                        head += &format!("\r\nContent-Type: {}", mime(media)?)
                    }
                    let content = match (&part.value, &part.base64) {
                        (Some(v), None) => self.resolve(v, false)?.into_bytes(),
                        (None, Some(v)) => STANDARD.decode(v).map_err(|_| INVALID)?,
                        _ => return Err(INVALID),
                    };
                    if content
                        .windows(BOUNDARY.len())
                        .any(|w| w == BOUNDARY.as_bytes())
                    {
                        return Err(INVALID);
                    }
                    details.push(json!({"name":part.name,"bytes":content.len(),"media":part.media,"file":part.filename.is_some()}));
                    out.extend(head.as_bytes());
                    out.extend(b"\r\n\r\n");
                    out.extend(content);
                    out.extend(b"\r\n");
                    if out.len() > 262144 {
                        return Err(LIMIT);
                    }
                }
                out.extend(format!("--{BOUNDARY}--\r\n").as_bytes());
                (
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                    out,
                    Value::Array(details),
                )
            }
        };
        if bytes.len() > 262144 {
            return Err(LIMIT);
        }
        Ok((Some(ty), bytes, summary))
    }

    pub fn prepare(&self, s: &State, websocket: bool, peer: Option<u16>) -> Result<Prepared> {
        if !(20..=60000).contains(&self.timeout_ms)
            || self.headers.len() > 32
            || self.cookies.len() > 16
            || self.query.len() > 128
            || self.path.len() > 24
            || self.variables.len() > 64
            || self
                .variables
                .iter()
                .any(|(k, v)| !checked_name(k) || v.len() > 4096 || v.contains("{{"))
            || !matches!(
                self.method.as_str(),
                "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS"
            )
        {
            return Err(INVALID);
        }
        let base = s.endpoint.get().ok_or(DENIED)?;
        let local = base
            .strip_prefix("http://127.0.0.1:")
            .ok_or(DENIED)?
            .parse::<u16>()
            .map_err(|_| DENIED)?;
        let (port, tail) = if self.url.starts_with('/') {
            (local, self.url.clone())
        } else {
            let scheme = if websocket {
                "ws://127.0.0.1:"
            } else {
                "http://127.0.0.1:"
            };
            let (address, path) = self
                .url
                .strip_prefix(scheme)
                .and_then(|t| t.split_once('/'))
                .ok_or(DENIED)?;
            let port = address.parse::<u16>().map_err(|_| DENIED)?;
            if port.to_string() != address || port == 0 || port != local && Some(port) != peer {
                return Err(DENIED);
            }
            (port, format!("/{path}"))
        };
        if port != local && (websocket || self.keep) && !s.client.peer_capture {
            return Err(DENIED);
        }
        if tail.starts_with("//") || tail.contains(['#', '\\']) || tail.len() > 8192 {
            return Err(DENIED);
        }
        let mut target = self.resolve(&tail, true)?;
        if target.len() > 8192 {
            return Err(LIMIT);
        }
        for (key, value) in &self.path {
            let needle = format!("{{{key}}}");
            if !checked_name(key) || !target.contains(&needle) {
                return Err(INVALID);
            }
            let replacement = component(&self.resolve(value, false)?);
            let growth = replacement.len().saturating_sub(needle.len());
            if growth.saturating_mul(target.matches(&needle).count()) > 8192 - target.len() {
                return Err(LIMIT);
            }
            target = target.replace(&needle, &replacement);
        }
        if target.starts_with("//")
            || target.contains(['{', '}'])
            || target.split('?').next().is_none_or(|path| {
                path.split('/').any(|segment| matches!(segment, "." | ".."))
                    || path.starts_with("/control/")
            })
        {
            return Err(DENIED);
        }
        for (key, value) in &self.query {
            if key.is_empty() || key.len() > 128 || private_name(key) {
                return Err(INVALID);
            }
            target.push(if target.contains('?') { '&' } else { '?' });
            target += &component(key);
            target.push('=');
            target += &component(&self.resolve(value, false)?);
            if target.len() > 8192 {
                return Err(LIMIT);
            }
        }
        if port == local && !target.starts_with("/services/v1/") || credentials_in(&target) {
            return Err(DENIED);
        }
        let uri: hyper::Uri = target.parse().map_err(|_| DENIED)?;
        if uri.scheme().is_some()
            || uri.authority().is_some()
            || uri.to_string() != target
            || target.len() > 8192
        {
            return Err(DENIED);
        }
        if let Some(q) = uri.query()
            && form_urlencoded::parse(q.as_bytes())
                .any(|(k, v)| private_name(&k) || mock_core::pack::sensitive(&v))
        {
            return Err(DENIED);
        }
        let mut headers = HeaderMap::new();
        let mut protected = vec![];
        let mut preview_headers = vec![];
        for (name, value) in &self.headers {
            let name = ordinary_header(name)?;
            let k = name.as_str();
            let value = self.resolve(value, false)?;
            if mock_core::pack::sensitive(&value) {
                return Err(DENIED);
            }
            preview_headers.push(json!([k, value]));
            headers.append(name, header_value(&value)?);
        }
        let (media, data, body) = self.body()?;
        if (matches!(self.method.as_str(), "GET" | "HEAD" | "OPTIONS") || websocket)
            && media.is_some()
        {
            return Err(INVALID);
        }
        if websocket && self.method != "GET" {
            return Err(INVALID);
        }
        if let Some(ty) = &media {
            headers.insert("content-type", header_value(ty)?);
        }
        if !self.cookies.is_empty() {
            let mut jar = vec![];
            for (k, value) in &self.cookies {
                let v = self.resolve(value, false)?;
                if !checked_name(k) || credentials_in(k) || !cookie(&v) {
                    return Err(INVALID);
                }
                protected.push(v.clone());
                jar.push(format!("{k}={v}"))
            }
            headers.insert("cookie", header_value(&jar.join("; "))?);
        }
        if port == local {
            let id = self.key_id.unwrap_or(1);
            let keys = s.keys.lock().unwrap();
            let grant = keys.by_id(id).ok_or(DENIED)?;
            if !grant.scopes.is_some_and(|scopes| {
                scopes.len() == 1 && scopes.contains(&crate::server::auth::Scope::Service)
            }) {
                return Err(DENIED);
            }
            let key = keys.token_for_test(id).ok_or(DENIED)?;
            if self.auth.is_none() {
                headers.insert("authorization", header_value(&format!("Bearer {key}"))?);
            } else {
                if !target.starts_with("/services/v1/") {
                    return Err(DENIED);
                }
                headers.insert("x-mock-service-key", header_value(&key)?);
            }
            protected.push(key)
        } else if self.key_id.is_some() {
            return Err(DENIED);
        }
        let pair = match &self.auth {
            Auth::None => None,
            Auth::Bearer { value } => {
                let token = self.resolve(value, false)?;
                if token.is_empty() || token.contains(' ') {
                    return Err(INVALID);
                }
                Some(("authorization", format!("Bearer {token}")))
            }
            Auth::ApiKey { value } => Some(("x-api-key", self.resolve(value, false)?)),
            Auth::Basic { username, password } => {
                let u = self.resolve(username, false)?;
                let p = self.resolve(password, false)?;
                if u.contains(':') || u.is_empty() || p.is_empty() {
                    return Err(INVALID);
                }
                let raw = format!("{u}:{p}");
                protected.extend([u, p]);
                protected.push(raw.clone());
                Some(("authorization", format!("Basic {}", STANDARD.encode(raw))))
            }
        };
        if let Some((k, v)) = pair {
            if v.is_empty() || port != local && v.contains("mock-") {
                return Err(DENIED);
            }
            protected.push(v.clone());
            if let Some((_, inner)) = v.split_once(' ') {
                protected.push(inner.to_owned())
            }
            headers.insert(k, header_value(&v)?);
        }
        if port != local
            && (protected
                .iter()
                .any(|v| v.to_ascii_lowercase().contains("mock-"))
                || String::from_utf8_lossy(&data)
                    .to_ascii_lowercase()
                    .contains("mock-"))
        {
            return Err(DENIED);
        }
        if protected
            .iter()
            .any(|secret| secret.contains("mock-owner-") || secret.contains("mock-viewer-"))
        {
            return Err(DENIED);
        }
        if port != local && credentials_in(&String::from_utf8_lossy(&data)) {
            return Err(DENIED);
        }
        let head: usize = headers
            .iter()
            .map(|(k, v)| k.as_str().len() + v.len() + 4)
            .sum();
        if head > 12288 {
            return Err(LIMIT);
        }
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let mut preview = json!({"method":self.method,"url":format!("{}://{address}{target}",if websocket{"ws"}else{"http"}),
             "target":target,"local":port==local,"headers":preview_headers,"cookies":self.cookies.iter().map(|(k,_)|k).collect::<Vec<_>>(),
             "auth":if matches!(self.auth,Auth::None) && port!=local{"none"}else{"[redacted]"},
             "media":media,"bytes":data.len(),"body":body,"timeout_ms":self.timeout_ms});
        for key in ["url", "target", "headers", "cookies", "body"] {
            let field = preview[key].to_string();
            if credentials_in(&field)
                || protected.iter().any(|secret| {
                    !secret.is_empty()
                        && (field.contains(secret) || field.contains(&component(secret)))
                })
            {
                preview[key] = json!("[redacted]");
            }
        }
        Ok(Prepared {
            address,
            method: self.method.clone(),
            target,
            headers,
            data: data.into(),
            preview,
            deadline: Duration::from_millis(self.timeout_ms),
            protected,
        })
    }
}

impl Auth {
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}
