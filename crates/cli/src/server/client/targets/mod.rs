//! Outbound client grants are independent of incoming simulation routes.
//! An owner approves a target and (separately) retention for one client lane.
use super::*;
use crate::server::auth::random_id;
use profiles::Profile;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        Weak,
        atomic::{AtomicBool, Ordering},
    },
};
mod profiles;
mod transfer;
const POLICY: Diagnostic = Diagnostic("client_target_policy");
pub(super) const STALE: Diagnostic = Diagnostic("client_grant_stale");
pub(super) const RATE: Diagnostic = Diagnostic("client_rate_limit");
const RETENTION: usize = 32;
fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string().as_bytes()))
}
pub(in crate::server) struct Host {
    profiles: BTreeMap<String, Arc<Profile>>,
    window: Mutex<Window>,
}
#[derive(Default)]
struct Window {
    next: u64,
    requests: BTreeMap<u64, Ticket>,
}
struct Ticket {
    session: Weak<Session>,
    actor: String,
    epoch: u64,
    profile: Arc<Profile>,
    state: &'static str,
    capture: Option<u64>,
    expiry: Instant,
}
impl Ticket {
    fn view(&self, id: u64) -> Value {
        let session = self.session.upgrade();
        let book = session.as_ref().map(|s| s.book.lock().unwrap());
        let grant = book
            .as_ref()
            .and_then(|b| b.grants.get(&self.capture.unwrap_or(id)));
        json!({"id":id,"actor":self.actor,"profile":self.profile.spec.id,"state":self.state,"capture_for":self.capture,
            "seconds":self.expiry.saturating_duration_since(Instant::now()).as_secs(),
            "used":grant.map_or(0,|g|g.used)})
    }
}
pub(super) struct Session {
    actor: String,
    book: Mutex<Book>,
}
impl Session {
    pub fn new(actor: &str) -> Self {
        Self {
            actor: actor.to_owned(),
            book: Mutex::default(),
        }
    }
    pub fn clear(&self) {
        let mut b = self.book.lock().unwrap();
        b.epoch += 1;
        b.grants.clear();
        b.previews.clear();
        b.running.clear();
        b.results.clear();
    }
}
#[derive(Default)]
struct Book {
    epoch: u64,
    next: u64,
    grants: BTreeMap<u64, Grant>,
    previews: BTreeMap<String, Preview>,
    running: BTreeMap<u64, Task>,
    results: VecDeque<ResultRow>,
}
struct Grant {
    profile: Arc<Profile>,
    until: Instant,
    capture: Option<u64>,
    used: u64,
}
struct Preview {
    grant: u64,
    request_hash: String,
    expires: Instant,
    capture: bool,
}
struct Task {
    grant: u64,
    stop: oneshot::Sender<()>,
    meta: Value,
    sent: Arc<AtomicBool>,
    progress: Arc<Mutex<Value>>,
}
struct ResultRow {
    grant: u64,
    id: u64,
    metadata: Value,
    body: Option<Bytes>,
    keep: bool,
    until: Instant,
}
impl Book {
    fn grant(&self, id: u64) -> Result<&Grant> {
        self.grants
            .get(&id)
            .filter(|g| g.until > Instant::now())
            .ok_or(STALE)
    }
    fn stop(&mut self, id: u64, reason: &str) -> Result<()> {
        let task = self.running.remove(&id).ok_or(MISSING)?;
        let _ = task.stop.send(());
        let mut meta = task.meta;
        meta["state"] = json!(reason);
        meta["sent"] = json!(task.sent.load(Ordering::Acquire));
        meta["uncertain"] = json!(meta["effect"] == "write" && meta["sent"] == true);
        meta["progress"] = task.progress.lock().unwrap().clone();
        self.push(ResultRow {
            id,
            grant: task.grant,
            metadata: meta,
            body: None,
            keep: false,
            until: Instant::now(),
        });
        Ok(())
    }
    fn retire(&mut self, id: u64, capture: Option<u64>) {
        let base = capture.unwrap_or(id);
        self.previews
            .retain(|_, p| p.grant != base || capture.is_some() && !p.capture);
        if let Some(parent) = capture {
            if let Some(grant) = self.grants.get_mut(&parent)
                && grant.capture == Some(id)
            {
                grant.capture = None
            }
        } else {
            self.grants.remove(&base);
        }
        let inflight = self
            .running
            .iter()
            .filter(|(_, v)| v.grant == base && (capture.is_none() || v.meta["capture"] == true))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in inflight {
            let _ = self.stop(id, "revoked");
        }
        for r in self
            .results
            .iter_mut()
            .filter(|r| r.grant == base && (capture.is_none() || r.keep))
        {
            r.body = None;
            r.keep = false
        }
    }
    fn push(&mut self, row: ResultRow) {
        if self.results.len() >= RETENTION {
            self.results.pop_front();
        }
        self.results.push_back(row)
    }
    fn prune(&mut self) {
        let now = Instant::now();
        self.previews.retain(|_, p| p.expires > now);
        for v in &mut self.results {
            if v.until <= now {
                v.body = None;
                v.keep = false
            }
        }
    }
    fn get(&mut self, id: u64) -> Result<Value> {
        if let Some(task) = self.running.get(&id) {
            let mut meta = task.meta.clone();
            meta["progress"] = task.progress.lock().unwrap().clone();
            return Ok(meta);
        }
        let row = self
            .results
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or(MISSING)?;
        let mut out = row.metadata.clone();
        if let Some(bytes) = &row.body {
            out["base64"] = json!(STANDARD.encode(bytes));
            if !row.keep {
                row.body = None
            }
        }
        Ok(out)
    }
}
impl Window {
    fn sweep(&mut self) {
        let now = Instant::now();
        for (&id, t) in &mut self.requests {
            if !matches!(t.state, "pending" | "approved") {
                continue;
            }
            let Some(session) = t.session.upgrade() else {
                t.state = "revoked";
                continue;
            };
            let mut book = session.book.lock().unwrap();
            book.prune();
            if book.epoch != t.epoch || t.capture.is_some_and(|g| book.grant(g).is_err()) {
                t.state = "revoked"
            } else if now >= t.expiry {
                if t.state == "approved" {
                    book.retire(id, t.capture)
                }
                t.state = "expired"
            }
        }
    }
    fn request(
        &mut self,
        session: &Arc<Session>,
        profile: Arc<Profile>,
        capture: Option<u64>,
    ) -> Result<Value> {
        if !profile.spec.operators.contains(&session.actor) {
            return Err(DENIED);
        }
        let book = session.book.lock().unwrap();
        if let Some(id) = capture {
            let grant = book.grant(id)?;
            if !Arc::ptr_eq(&grant.profile, &profile)
                || !profile.spec.capture
                || grant.capture.is_some()
            {
                return Err(DENIED);
            }
        }
        if self.requests.values().any(|t| {
            matches!(t.state, "pending" | "approved")
                && t.capture == capture
                && t.profile.spec.id == profile.spec.id
                && t.session.ptr_eq(&Arc::downgrade(session))
        }) {
            return Err(STALE);
        }
        if self.requests.len() >= 64 {
            let key = self
                .requests
                .iter()
                .find(|(_, t)| !matches!(t.state, "pending" | "approved"))
                .map(|(id, _)| *id)
                .ok_or(LIMIT)?;
            self.requests.remove(&key);
        }
        self.next += 1;
        let id = self.next;
        let ticket = Ticket {
            profile,
            session: Arc::downgrade(session),
            actor: session.actor.clone(),
            epoch: book.epoch,
            capture,
            state: "pending",
            expiry: Instant::now() + Duration::from_secs(60),
        };
        drop(book);
        let result = ticket.view(id);
        self.requests.insert(id, ticket);
        Ok(result)
    }
    fn decide(&mut self, id: u64, allow: bool) -> Result<Value> {
        let t = self
            .requests
            .get_mut(&id)
            .filter(|t| t.state == "pending")
            .ok_or(STALE)?;
        let session = t.session.upgrade().ok_or(STALE)?;
        let mut book = session.book.lock().unwrap();
        let now = Instant::now();
        if book.epoch != t.epoch || t.expiry <= now {
            return Err(STALE);
        }
        if allow {
            t.expiry = now + Duration::from_secs(t.profile.spec.ttl_seconds);
            if let Some(grant) = t.capture {
                let access = book
                    .grants
                    .get_mut(&grant)
                    .filter(|g| g.until > now && g.capture.is_none())
                    .ok_or(STALE)?;
                t.expiry = access.until;
                access.capture = Some(id)
            } else {
                book.grants.insert(
                    id,
                    Grant {
                        profile: t.profile.clone(),
                        until: t.expiry,
                        used: 0,
                        capture: None,
                    },
                );
            }
            t.state = "approved";
        } else {
            t.state = "denied"
        }
        drop(book);
        Ok(t.view(id))
    }
    fn revoke(&mut self, id: u64, session: &Arc<Session>, owner: bool) -> Result<Value> {
        let t = self
            .requests
            .get_mut(&id)
            .filter(|t| matches!(t.state, "pending" | "approved"))
            .ok_or(STALE)?;
        let claimant = t.session.upgrade().ok_or(STALE)?;
        if !owner && !Arc::ptr_eq(&claimant, session) {
            return Err(DENIED);
        }
        if t.state == "approved" {
            claimant.book.lock().unwrap().retire(id, t.capture)
        }
        t.state = "revoked";
        Ok(t.view(id))
    }
}
impl Host {
    pub fn load(path: Option<&Path>, enabled: bool) -> Result<Self> {
        Ok(Self {
            profiles: profiles::load(path, enabled)?,
            window: Mutex::default(),
        })
    }
    pub fn check(&self, data: u16, control: u16, peer: Option<u16>) -> Result<()> {
        if self
            .profiles
            .values()
            .any(|p| [data, control].contains(&p.spec.port) || Some(p.spec.port) == peer)
        {
            return Err(POLICY);
        }
        Ok(())
    }
    pub fn configured(&self) -> bool {
        !self.profiles.is_empty()
    }
    pub fn external(&self) -> bool {
        self.profiles
            .values()
            .any(|p| !p.spec.address.is_loopback())
    }
    pub fn sweep(&self) {
        self.window.lock().unwrap().sweep()
    }
    fn status(&self, session: &Arc<Session>, owner: bool) -> Value {
        let profiles = self
            .profiles
            .values()
            .filter(|p| owner || p.spec.operators.contains(&session.actor))
            .map(|p| {
                let mut v = p.view();
                v["can_request"] = json!(p.spec.operators.contains(&session.actor));
                v
            })
            .collect::<Vec<_>>();
        let tickets = self
            .window
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|(_, t)| owner || t.session.ptr_eq(&Arc::downgrade(session)))
            .map(|(id, t)| t.view(*id))
            .collect::<Vec<_>>();
        let mut b = session.book.lock().unwrap();
        b.prune();
        let receipts = b
            .results
            .iter()
            .rev()
            .map(|row| &row.metadata)
            .collect::<Vec<_>>();
        json!({"profiles":profiles,"tickets":tickets,"owner":owner,"actor":session.actor,"receipts":receipts,
            "running":b.running.keys().collect::<Vec<_>>(),"tls":cfg!(feature="development"),"outside":self.external()})
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Operation {
    #[serde(rename = "client_target_status")]
    Status {},
    #[serde(rename = "client_target_request")]
    Request {
        profile: String,
        capture_for: Option<u64>,
    },
    #[serde(rename = "client_target_decide")]
    Decide { id: u64, allow: bool },
    #[serde(rename = "client_target_revoke")]
    Revoke { id: u64 },
    #[serde(rename = "client_target_preview")]
    Preview {
        grant: u64,
        request: Box<Spec>,
        #[serde(default)]
        capture: bool,
    },
    #[serde(rename = "client_target_send")]
    Send {
        grant: u64,
        request: Box<Spec>,
        reviewed: String,
        #[serde(default)]
        capture: bool,
    },
    #[serde(rename = "client_target_result")]
    Result { id: u64 },
    #[serde(rename = "client_target_halt")]
    Halt {},
    #[serde(rename = "client_target_stop")]
    Stop { id: Option<u64> },
}
pub(super) fn command(s: &Arc<State>, lab: &Arc<Lab>, op: Value) -> Result<Value> {
    let host = &s.targets;
    let session = &lab.target;
    let owner = Arc::ptr_eq(lab, &s.client);
    let operation: Operation = serde_json::from_value(op).map_err(|_| INVALID)?;
    host.sweep();
    match operation {
        Operation::Status {} => Ok(host.status(session, owner)),
        Operation::Request {
            profile,
            capture_for,
        } => {
            let target = host.profiles.get(&profile).ok_or(DENIED)?.clone();
            host.window
                .lock()
                .unwrap()
                .request(session, target, capture_for)
        }
        Operation::Decide { id, allow } if owner => host.window.lock().unwrap().decide(id, allow),
        Operation::Decide { .. } => Err(DENIED),
        Operation::Revoke { id } => host.window.lock().unwrap().revoke(id, session, owner),
        Operation::Preview {
            grant,
            request,
            capture,
        } => transfer::preview(s, session, grant, request, capture),
        Operation::Send {
            grant,
            request,
            reviewed,
            capture,
        } => transfer::send(s, session, grant, request, reviewed, capture),
        Operation::Result { id } => session.book.lock().unwrap().get(id),
        Operation::Halt {} if owner => {
            let mut window = host.window.lock().unwrap();
            let mut revoked = vec![];
            for (id, t) in &mut window.requests {
                if matches!(t.state, "pending" | "approved") {
                    if t.state == "approved"
                        && let Some(claimant) = t.session.upgrade()
                    {
                        claimant.book.lock().unwrap().retire(*id, t.capture)
                    }
                    t.state = "revoked";
                    revoked.push(id)
                }
            }
            Ok(json!({"revoked":revoked}))
        }
        Operation::Halt {} => Err(DENIED),
        Operation::Stop { id } => {
            let mut book = session.book.lock().unwrap();
            let ids = if let Some(id) = id {
                vec![id]
            } else {
                book.previews.clear();
                book.running.keys().copied().collect()
            };
            for id in &ids {
                book.stop(*id, "cancelled")?
            }
            Ok(json!({"stopped":ids}))
        }
    }
}

pub(super) fn proposal(s: &State, lab: &Lab, op: &Value) -> Result<Value> {
    let mut summary = json!({"action":op["action"],"id":op["id"].as_u64()});
    match serde_json::from_value(op.clone()).map_err(|_| INVALID)? {
        Operation::Request {
            profile,
            capture_for,
        } => {
            let p = s
                .targets
                .profiles
                .get(&profile)
                .filter(|p| p.spec.operators.contains(&lab.target.actor))
                .ok_or(DENIED)?;
            summary["target"] = p.view();
            summary["capture_for"] = json!(capture_for);
        }
        Operation::Send {
            grant,
            request,
            capture,
            ..
        } => {
            let book = lab.target.book.lock().unwrap();
            let p = &book.grant(grant)?.profile;
            let prepared = p.prepare(s, request)?;
            summary["profile"] = json!(p.spec.id);
            summary["grant"] = json!(grant);
            summary["effect"] = json!(p.spec.effect);
            summary["url"] = prepared.preview["url"].clone();
            summary["method"] = json!(prepared.method);
            summary["bytes"] = json!(prepared.data.len());
            summary["capture"] = json!(capture);
        }
        _ => (),
    }
    Ok(summary)
}

// A scheduler can only prepare the same individually reviewed request the
// interactive owner client could send to a single-path loopback fixture.
pub(in crate::server) fn webhook(
    s: &State,
    lab: &Arc<Lab>,
    profile: &str,
    grant: u64,
    payload: Value,
    reviewed: Option<String>,
) -> Result<Value> {
    s.targets.sweep();
    let path = {
        let book = lab.target.book.lock().unwrap();
        let p = &book.grant(grant)?.profile.spec;
        if p.kind != "fixture"
            || p.id != profile
            || p.effect != "write"
            || !p.methods.contains("POST")
            || p.paths.len() != 1
        {
            return Err(DENIED);
        }
        p.paths.first().ok_or(DENIED)?.clone()
    };
    let request: Spec =
        serde_json::from_value(json!({"method":"POST","url":path,"timeout_ms":5000,
        "headers":[["Idempotency-Key",payload["id"]]],"body":{"kind":"json","value":payload}}))
        .map_err(|_| INVALID)?;
    if let Some(token) = reviewed {
        transfer::send(s, &lab.target, grant, Box::new(request), token, false)
    } else {
        transfer::preview(s, &lab.target, grant, Box::new(request), false)
    }
}
pub(in crate::server) fn webhook_result(lab: &Lab, id: u64, stop: bool) -> Result<Value> {
    let mut book = lab.target.book.lock().unwrap();
    if stop && book.running.contains_key(&id) {
        book.stop(id, "cancelled")?
    }
    book.get(id)
}
