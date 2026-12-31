//! Interactive local client. Separate admission, budgets and in-memory history
//! from all data handlers. An unmatched route can never start a client call.
pub(super) mod collection;
mod request;
pub(super) mod targets;
#[cfg(feature = "realtime")]
mod websocket;
use super::{
    State,
    routes::{Reply, error, json_reply},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use http_body_util::{BodyExt, Full};
use hyper::{Request, body::Bytes, client::conn::http1};
use hyper_util::rt::TokioIo;
use mock_core::{Diagnostic, Format, Result, parse};
use request::{Prepared, Spec};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{net::TcpStream, sync::oneshot, time::timeout};

const INVALID: Diagnostic = Diagnostic("client_request_invalid");
const DENIED: Diagnostic = Diagnostic("client_destination_denied");
const LIMIT: Diagnostic = Diagnostic("client_limit");
const NETWORK: Diagnostic = Diagnostic("client_connection");
const MISSING: Diagnostic = Diagnostic("client_result_missing");
const MAX_RESPONSE: usize = 262144;
const MAX_HISTORY: usize = 24;

pub(super) fn credentials_in(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "mock-owner-",
        "mock-test-",
        "mock-viewer-",
        "mock-mcp-",
        "mock-decision-",
        "bw9jay10zxn0lwfw",
        "secret_sentinel",
        "private_marker",
        "bearer ",
        "authorization:",
        "private key-----",
        "password=",
        "access_token",
        "refresh_token",
    ]
    .iter()
    .any(|keyword| lower.contains(keyword))
}
fn hidden(value: &Value) -> bool {
    match value {
        Value::String(s) => credentials_in(s),
        Value::Array(entries) => entries.iter().any(hidden),
        Value::Object(fields) => fields
            .iter()
            .any(|(k, v)| request::private_name(k) || hidden(v)),
        _ => false,
    }
}
fn safe_result(raw: &[u8], secrets: &[String]) -> bool {
    if raw.is_empty() {
        return true;
    }
    if secrets
        .iter()
        .any(|s| !s.is_empty() && raw.windows(s.len()).any(|slice| slice == s.as_bytes()))
    {
        return false;
    }
    let text = String::from_utf8_lossy(raw);
    if credentials_in(&text) {
        return false;
    }
    if let Ok(v) = serde_json::from_slice::<Value>(raw) {
        return !hidden(&v);
    }
    true
}

pub(super) struct Lab {
    pub peer: Option<u16>,
    peer_capture: bool,
    target: Arc<targets::Session>,
    http: Mutex<History>,
    suites: Mutex<collection::suite::Desk>,
    collections: Mutex<collection::Desk>,
    #[cfg(feature = "realtime")]
    sockets: Mutex<websocket::Sessions>,
}
impl Lab {
    pub fn sweep(&self) {
        self.collections.lock().unwrap().sweep()
    }
    pub fn clear(&self) {
        let mut h = self.http.lock().unwrap();
        self.target.clear();
        h.results.clear();
        h.pending.clear();
        self.suites.lock().unwrap().clear();
        self.collections.lock().unwrap().clear();
        #[cfg(feature = "realtime")]
        self.sockets.lock().unwrap().clear();
    }
    pub fn new(peer: Option<u16>, peer_capture: bool) -> Self {
        Self {
            peer_capture,
            ..Self::for_actor(peer, "owner")
        }
    }
    pub fn for_actor(peer: Option<u16>, actor: &str) -> Self {
        Self {
            target: Arc::new(targets::Session::new(actor)),
            peer_capture: false,
            peer,
            http: Mutex::default(),
            suites: Mutex::default(),
            collections: Mutex::default(),
            #[cfg(feature = "realtime")]
            sockets: Mutex::default(),
        }
    }
}

#[derive(Default)]
struct History {
    next: u64,
    pending: BTreeMap<u64, Running>,
    results: VecDeque<Finished>,
}
struct Running {
    cancel: oneshot::Sender<()>,
    method: String,
    progress: Arc<Mutex<Value>>,
}
struct Finished {
    id: u64,
    meta: Value,
    body: Option<Bytes>,
    keep: bool,
}
impl Finished {
    fn get(&mut self) -> Value {
        let mut response = self.meta.clone();
        if let Some(body) = self.body.as_ref() {
            response["base64"] = json!(STANDARD.encode(body));
            if !self.keep {
                self.body = None;
            }
        }
        response
    }
}
struct Transfer {
    status: u16,
    headers: Vec<(String, String)>,
    cookies: Vec<String>,
    jar: Vec<(String, String)>,
    data: Vec<u8>,
    connect: u64,
    first: u64,
    received: u64,
    frames: Vec<usize>,
    count: usize,
    outcome: &'static str,
    redacted: bool,
}

fn micros(clock: Instant) -> u64 {
    clock.elapsed().as_micros().min(u64::MAX as u128) as u64
}
struct Driver(tokio::task::JoinHandle<()>);
impl Drop for Driver {
    fn drop(&mut self) {
        self.0.abort()
    }
}
async fn exchange(p: &Prepared, started: Instant, progress: &Mutex<Value>) -> Result<Transfer> {
    let socket = TcpStream::connect(p.address).await.map_err(|_| NETWORK)?;
    transmit(socket, p, &p.address.to_string(), started, progress, None).await
}
async fn transmit<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(
    socket: T,
    p: &Prepared,
    authority: &str,
    started: Instant,
    progress: &Mutex<Value>,
    guard: Option<(&std::sync::atomic::AtomicBool, Instant)>,
) -> Result<Transfer> {
    let connected = micros(started);
    let (mut sender, connection) = http1::handshake(TokioIo::new(socket))
        .await
        .map_err(|_| NETWORK)?;
    let _driver = Driver(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let mut request = Request::builder()
        .method(p.method.as_str())
        .uri(&p.target)
        .header("host", authority)
        .header("connection", "close")
        .body(Full::new(p.data.clone()))
        .map_err(|_| INVALID)?;
    for (name, value) in &p.headers {
        request.headers_mut().append(name, value.clone());
    }
    if let Some((sent, until)) = guard {
        if Instant::now() >= until {
            return Err(targets::STALE);
        }
        sent.store(true, std::sync::atomic::Ordering::Release);
    }
    let response = sender.send_request(request).await.map_err(|_| NETWORK)?;
    let first = micros(started);
    let mut result = Transfer {
        status: response.status().as_u16(),
        headers: vec![],
        cookies: vec![],
        jar: vec![],
        data: vec![],
        connect: connected,
        first,
        received: first,
        frames: vec![],
        count: 0,
        outcome: "complete",
        redacted: false,
    };
    let mut protected = p.protected.clone();
    for value in response.headers().get_all("set-cookie") {
        if let Ok(cookie) = value.to_str()
            && let Some((_, rest)) = cookie.split_once('=')
        {
            let raw = rest.split(';').next().unwrap_or_default().trim();
            if !raw.is_empty() {
                protected.push(raw.into())
            }
        }
    }
    for (name, value) in response.headers().iter().take(64) {
        let key = name.as_str();
        let v = value.to_str().unwrap_or("[binary]");
        if key == "set-cookie"
            && let Some((k, _)) = v.split_once('=')
            && safe_result(k.as_bytes(), &protected)
            && k.len() < 64
            && k.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            result.cookies.push(k.into());
            if let Some((_, rest)) = v.split_once('=') {
                let value = rest.split(';').next().unwrap_or_default();
                if value.len() <= 1024 {
                    result.jar.push((k.to_owned(), value.into()))
                }
            }
        }
        let allowed = matches!(
            key,
            "content-type"
                | "x-service-revision"
                | "x-service-dispatch-us"
                | "content-length"
                | "cache-control"
                | "etag"
                | "vary"
                | "retry-after"
                | "content-language"
                | "allow"
                | "content-encoding"
                | "transfer-encoding"
        ) || key.starts_with("x-fixture-");
        let text = if allowed && v.len() <= 256 && safe_result(v.as_bytes(), &protected) {
            v
        } else {
            "[redacted]"
        };
        if key.len() <= 100 && safe_result(key.as_bytes(), &protected) {
            result.headers.push((key.into(), text.into()));
        }
    }
    let mut body = response.into_body();
    while let Some(next) = body.frame().await {
        let Ok(frame) = next else {
            result.outcome = "interrupted";
            break;
        };
        let Ok(bytes) = frame.into_data() else {
            result.outcome = "trailers_unsupported";
            break;
        };
        if result.count == 0 {
            result.received = micros(started)
        }
        result.count += 1;
        if result.frames.len() < 64 {
            result.frames.push(bytes.len())
        }
        let remaining = MAX_RESPONSE - result.data.len();
        if bytes.len() > remaining {
            result.data.extend_from_slice(&bytes[..remaining]);
            result.outcome = "truncated";
            break;
        }
        result.data.extend_from_slice(&bytes);
        *progress.lock().unwrap() =
            json!({"bytes":result.data.len(),"chunks":result.count,"status":result.status});
        if result.count >= 8192 {
            result.outcome = "chunk_limit";
            break;
        }
    }
    result.redacted = !safe_result(&result.data, &protected);
    Ok(result)
}

async fn execute(
    lab: Arc<Lab>,
    id: u64,
    p: Prepared,
    keep: bool,
    progress: Arc<Mutex<Value>>,
    mut cancel: oneshot::Receiver<()>,
) {
    let started = Instant::now();
    let value = tokio::select! {
        biased;
        _=&mut cancel=>Err(Diagnostic("cancelled")),
        r=timeout(p.deadline,exchange(&p,started,&progress))=>r.unwrap_or(Err(Diagnostic("timeout"))),
    };
    let mut meta = json!({"id":id,"method":p.method,"elapsed_us":micros(started),"kept":keep});
    let body = match value {
        Ok(result) => {
            let safe = !result.redacted;
            meta["status"] = json!(result.status);
            meta["state"] = json!(result.outcome);
            meta["bytes"] = json!(result.data.len());
            meta["chunks"] = json!(result.count);
            meta["frame_sizes"] = json!(result.frames);
            meta["headers"] = json!(result.headers);
            meta["cookies"] = json!(result.cookies);
            meta["redacted"] = json!(!safe);
            meta["timing_us"] = json!({"connect":result.connect,"headers":result.first,"first_data":result.received});
            safe.then(|| Bytes::from(result.data))
        }
        Err(e) => {
            meta["state"] = json!(e.0);
            meta["progress"] = progress.lock().unwrap().clone();
            None
        }
    };
    let mut history = lab.http.lock().unwrap();
    if history.pending.remove(&id).is_some() {
        if history.results.len() >= MAX_HISTORY {
            history.results.pop_front();
        }
        history.results.push_back(Finished {
            id,
            meta,
            keep,
            body,
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    #[serde(rename = "client_preview")]
    Preview { request: Box<Spec> },
    #[serde(rename = "client_send")]
    Send { request: Box<Spec> },
    #[serde(rename = "client_result")]
    Result { id: u64 },
    #[serde(rename = "client_cancel")]
    Cancel { id: u64 },
    #[serde(rename = "client_history")]
    History {},
    #[serde(rename = "client_compare")]
    Compare { first: u64, second: u64 },
    #[serde(rename = "client_clear")]
    Clear {},
}
impl Lab {
    fn command(self: &Arc<Self>, s: &State, command: Command) -> Result<Value> {
        let mut h = self.http.lock().unwrap();
        match command {
            Command::Preview { request } => Ok(request.prepare(s, false, self.peer)?.preview),
            Command::Send { request } => {
                if h.pending.len() >= 8 {
                    return Err(LIMIT);
                }
                let prepared = request.prepare(s, false, self.peer)?;
                h.next += 1;
                let id = h.next;
                let (tx, rx) = oneshot::channel();
                let progress = Arc::new(Mutex::new(json!({"bytes":0,"chunks":0})));
                h.pending.insert(
                    id,
                    Running {
                        method: prepared.method.clone(),
                        cancel: tx,
                        progress: progress.clone(),
                    },
                );
                tokio::spawn(execute(
                    self.clone(),
                    id,
                    prepared,
                    request.keep,
                    progress,
                    rx,
                ));
                Ok(json!({"id":id,"state":"pending"}))
            }
            Command::Result { id } => {
                if let Some(job) = h.pending.get(&id) {
                    return Ok(
                        json!({"id":id,"state":"pending","method":job.method,"progress":job.progress.lock().unwrap().clone()}),
                    );
                }
                h.results
                    .iter_mut()
                    .find(|r| r.id == id)
                    .map(Finished::get)
                    .ok_or(MISSING)
            }
            Command::Cancel { id } => {
                let row = h.pending.remove(&id).ok_or(MISSING)?;
                let _ = row.cancel.send(());
                let meta = json!({"id":id,"state":"cancelled","method":row.method,"progress":row.progress.lock().unwrap().clone()});
                if h.results.len() >= MAX_HISTORY {
                    h.results.pop_front();
                }
                h.results.push_back(Finished {
                    id,
                    meta: meta.clone(),
                    body: None,
                    keep: false,
                });
                Ok(meta)
            }
            Command::History {} => {
                let entries=h.results.iter().rev().map(|item|json!({"id":item.id,"method":item.meta["method"],
                    "state":item.meta["state"],"status":item.meta["status"],"bytes":item.meta["bytes"],
                    "elapsed_us":item.meta["elapsed_us"],"available":item.body.is_some()&&item.keep})).collect::<Vec<_>>();
                Ok(
                    json!({"entries":entries,"running":h.pending.keys().collect::<Vec<_>>(),
                    "local":s.endpoint.get(),"peer":self.peer,"peer_capture":self.peer_capture,"websocket":cfg!(feature="realtime")}),
                )
            }
            Command::Compare { first, second } => {
                let get = |id| {
                    h.results
                        .iter()
                        .find(|entry| entry.id == id && entry.keep && entry.body.is_some())
                        .ok_or(MISSING)
                };
                let a = get(first)?;
                let b = get(second)?;
                let left = a.body.as_ref().unwrap();
                let right = b.body.as_ref().unwrap();
                let index = left
                    .iter()
                    .zip(right.iter())
                    .position(|(x, y)| x != y)
                    .or_else(|| (left.len() != right.len()).then_some(left.len().min(right.len())));
                Ok(
                    json!({"same_status":a.meta["status"]==b.meta["status"],"same_headers":a.meta["headers"]==b.meta["headers"],
                    "same_body":index.is_none(),"first_byte":index,"bytes":[left.len(),right.len()]}),
                )
            }
            Command::Clear {} => {
                drop(h);
                self.clear();
                Ok(json!({"cleared":true}))
            }
        }
    }
}

pub(super) fn proposal(s: &State, lab: &Lab, op: &Value) -> Result<Value> {
    if op["action"] == "client_suite_run" {
        return collection::suite::proposal(s, lab, op);
    }
    if op["action"]
        .as_str()
        .is_some_and(|name| name.starts_with("client_target_"))
    {
        return targets::proposal(s, lab, op);
    }
    if op["action"]
        .as_str()
        .is_some_and(|op| op.starts_with("client_collection_"))
    {
        return collection::proposal(op);
    }
    let mut view = json!({"action":op["action"],"id":op["id"].as_u64()});
    if matches!(
        op["action"].as_str(),
        Some("client_send" | "client_ws_open")
    ) {
        let spec: Spec = parse(op["request"].to_string().as_bytes(), Format::Json)?;
        let preview = spec
            .prepare(s, op["action"] == "client_ws_open", None)?
            .preview;
        view["method"] = preview["method"].clone();
        view["target"] = preview["target"].clone();
        view["bytes"] = preview["bytes"].clone();
        view["key_id"] = json!(spec.key_id.unwrap_or(1));
    }
    view["payload"] = json!("[private]");
    Ok(view)
}

pub(super) fn control(s: &Arc<State>, lab: &Arc<Lab>, bytes: &[u8]) -> Reply {
    if s.services.is_none() {
        return error(404, "unknown_route");
    }
    let result = (|| {
        let input = mock_core::decode(bytes, Format::Json)?;
        let op = input["action"].as_str().ok_or(INVALID)?;
        if op.starts_with("client_suite_") {
            return collection::suite::command(s, lab, input);
        }
        if op.starts_with("client_target_") {
            return targets::command(s, lab, input);
        }
        if op.starts_with("client_collection_") || op.starts_with("client_exchange_") {
            return collection::command(s, lab, input);
        }
        #[cfg(feature = "realtime")]
        if op.starts_with("client_ws_") {
            return websocket::command(s, lab, bytes);
        }
        lab.command(s, parse(bytes, Format::Json)?)
    })();
    match result {
        Ok(v) => json_reply(200, v),
        Err(e) => error(
            match e {
                DENIED => 403,
                LIMIT => 413,
                MISSING => 404,
                targets::RATE => 429,
                targets::STALE | collection::STALE | Diagnostic("service_revision") => 409,
                _ => 400,
            },
            e.0,
        ),
    }
}

#[cfg(feature = "realtime")]
pub(in crate::server) async fn journey_post(s: &State, spec: Value) -> Result<(u16, Value)> {
    let spec: Spec = serde_json::from_value(spec).map_err(|_| INVALID)?;
    let prepared = spec.prepare(s, false, None)?;
    let transfer = exchange(&prepared, Instant::now(), &Mutex::new(Value::Null)).await?;
    if transfer.outcome != "complete" || transfer.redacted {
        return Err(NETWORK);
    }
    Ok((
        transfer.status,
        serde_json::from_slice(&transfer.data).map_err(|_| NETWORK)?,
    ))
}
