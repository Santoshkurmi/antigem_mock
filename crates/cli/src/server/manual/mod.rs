//! A bounded queue with one owner capability per action. The data request
//! owns its entry, so loss of the client tears down the held response.
mod delivery;
pub(super) mod render;
use super::{
    State,
    auth::{Grant, Provider, random_id},
    native::Commit,
    routes::{Reply, error, json_reply},
};
use hyper::{body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, input::Turn, session::name};
use render::{Input, Prepared};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

pub type Effects = Arc<Mutex<Vec<Commit>>>;
#[derive(Clone, Default)]
pub struct Stage {
    pub probe: Option<Arc<Mutex<Option<Turn>>>>,
    pub effects: Effects,
}
const BAD: Diagnostic = Diagnostic("manual_command");
const STALE: Diagnostic = Diagnostic("stale_claim");
const MISSING: Diagnostic = Diagnostic("queue_item_closed");
#[derive(Copy, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Automatic,
    Manual,
    Hybrid,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    mode: Mode,
    route: Option<String>,
    account: Option<String>,
    wait_ms: u64,
    lease_ms: u64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Automatic,
            route: None,
            account: None,
            wait_ms: 30000,
            lease_ms: 10000,
        }
    }
}
impl Settings {
    fn eligible(&self, g: &Grant) -> bool {
        self.mode != Mode::Automatic
            && self
                .route
                .as_ref()
                .is_none_or(|v| Some(v) == g.hints.route.as_ref())
            && self
                .account
                .as_ref()
                .is_none_or(|a| Some(a) == g.hints.account.as_ref())
    }
}

struct Claim {
    operator: String,
    token: String,
    until: Instant,
}
#[derive(Clone, Copy, PartialEq)]
enum Resolution {
    Accept,
    Decline,
    Send,
}
struct Job {
    id: u64,
    version: u64,
    opened: Instant,
    deadline: Instant,
    lease_ms: u64,
    claim: Option<Claim>,
    input: Arc<Input>,
    prepared: Option<Prepared>,
    resolution: Option<Resolution>,
    cursor: usize,
    permit: usize,
    play: bool,
    end: bool,
    wake: Arc<Notify>,
    waker: Option<std::task::Waker>,
}
impl Job {
    fn refresh(&mut self) {
        if self
            .claim
            .as_ref()
            .is_some_and(|c| c.until <= Instant::now())
            && self.resolution.is_none()
        {
            self.claim = None;
            self.prepared = None;
            self.version += 1;
        }
    }
    fn valid(&mut self, c: &Command) -> Result<()> {
        self.refresh();
        if self.deadline <= Instant::now() || c.expected != self.version || self.end {
            return Err(STALE);
        }
        let grant = self.claim.as_ref().ok_or(STALE)?;
        if grant.until <= Instant::now() || grant.token != c.token || grant.operator != c.operator {
            return Err(STALE);
        }
        Ok(())
    }
    fn remaining(&self) -> u64 {
        self.deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u64
    }
    fn view(&self) -> Value {
        json!({"id":self.id,"version":self.version,"key_id":self.input.grant.id,
            "model":self.input.turn.model,"provider":self.input.provider,"route":self.input.grant.hints.route,
            "stream":self.input.turn.stream,"operator":self.claim.as_ref().map(|v|&v.operator),
            "lease_ms":self.claim.as_ref().map(|v|v.until.saturating_duration_since(Instant::now()).as_millis()),
            "remaining_ms":self.remaining(),"frames":self.prepared.as_ref().map(|p|p.frames.len()),
            "cursor":self.cursor,"started":self.resolution.is_some(),"playing":self.play,
            "offered_tools":self.input.turn.tools.len()})
    }
    fn signal(&mut self) {
        self.wake.notify_one();
        if let Some(w) = self.waker.take() {
            w.wake()
        }
    }
}
#[derive(Default)]
pub struct Desk {
    settings: Settings,
    revision: u64,
    next: u64,
    jobs: BTreeMap<u64, Job>,
    outcomes: VecDeque<Value>,
    saved: BTreeMap<u64, Value>,
}
impl Desk {
    pub fn status(&mut self) -> Value {
        for job in self.jobs.values_mut() {
            job.refresh()
        }
        json!({"settings":self.settings,"revision":self.revision,"queue":self.jobs.values().map(Job::view).collect::<Vec<_>>(),
            "history":self.outcomes,"recordings":self.saved.keys().collect::<Vec<_>>()})
    }
    fn close(&mut self, id: u64, reason: &str) {
        if let Some(job) = self.jobs.remove(&id) {
            let op = job
                .claim
                .as_ref()
                .map(|v| v.operator.as_str())
                .unwrap_or("unclaimed");
            if let Some(plan) = &job.prepared
                && plan.record
                && job.cursor > 0
            {
                if self.saved.len() >= 16 {
                    self.saved.pop_first();
                }
                self.saved.insert(id, plan.save(id, job.cursor, op, reason));
            }
            if self.outcomes.len() >= 128 {
                self.outcomes.pop_front();
            }
            self.outcomes.push_back(
                json!({"id":id,"operator":op,"disposition":reason,"sent":job.cursor,
                "elapsed_ms":job.opened.elapsed().as_millis(),"route":job.input.grant.hints.route}),
            );
        }
    }
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Command {
    action: String,
    id: u64,
    expected: u64,
    operator: String,
    token: String,
    settings: Option<Settings>,
    draft: Value,
    index: usize,
    text: String,
}
fn issue(job: &mut Job, c: &Command, s: &State) -> Result<Value> {
    job.refresh();
    if job.version != c.expected || job.deadline <= Instant::now() || job.end {
        return Err(STALE);
    }
    let first = c.action == "claim";
    let next = random_id("mock-decision-")?;
    if first {
        if job.claim.is_some() || job.resolution.is_some() || !name(&c.operator) {
            return Err(STALE);
        }
        job.claim = Some(Claim {
            token: next.clone(),
            operator: c.operator.clone(),
            until: Instant::now(),
        });
    } else {
        job.valid(c)?
    }
    if !s.keys.lock().unwrap().is_live(job.input.grant.id) {
        return Err(STALE);
    }
    let started = job.resolution.is_some();
    if started && job.resolution != Some(Resolution::Send) {
        return Err(STALE);
    }
    let mut response = json!({});
    match c.action.as_str() {
        "claim" => response["context"] = job.input.public(s),
        "hold" => {}
        "release" if !started => {
            job.claim = None;
            job.prepared = None;
        }
        "preview" if !started => {}
        "accept" if !started && job.input.suggestion.is_some() => {
            job.resolution = Some(Resolution::Accept)
        }
        "decline" if !started => job.resolution = Some(Resolution::Decline),
        "step" | "play" if job.prepared.is_some() => {
            if job.resolution.is_none() {
                job.resolution = Some(Resolution::Send)
            }
            job.play = c.action == "play";
            if !job.play {
                job.permit = (job.cursor.max(job.permit) + 1)
                    .min(job.prepared.as_ref().unwrap().frames.len())
            }
        }
        "pause" if started => {
            job.play = false;
            job.permit = job.cursor;
        }
        "end" if started => {
            job.end = true;
            job.play = false;
        }
        "patch" if !job.play && c.index >= job.cursor && c.index >= job.permit => {
            let plan = job.prepared.as_mut().ok_or(BAD)?;
            plan.patch(c.index, c.text.clone())?;
            response["preview"] = json!(plan.frames);
        }
        _ => return Err(BAD),
    }
    job.version += 1;
    if let Some(claim) = job.claim.as_mut() {
        claim.token = next;
        claim.until = job
            .deadline
            .min(Instant::now() + Duration::from_millis(job.lease_ms));
        if !job.end
            && !matches!(
                job.resolution,
                Some(Resolution::Accept | Resolution::Decline)
            )
        {
            response["token"] = json!(claim.token)
        }
    }
    response["job"] = job.view();
    job.signal();
    Ok(response)
}
async fn apply(s: &State, c: Command) -> Result<Value> {
    if c.action == "configure" {
        let mut desk = s.manual.lock().unwrap();
        if c.expected != desk.revision {
            return Err(Diagnostic("stale_revision"));
        }
        let settings = c.settings.ok_or(BAD)?;
        if !(100..=55000).contains(&settings.wait_ms)
            || !(100..=settings.wait_ms).contains(&settings.lease_ms)
            || settings.account.as_ref().is_some_and(|v| !name(v))
            || settings.route.as_deref().is_some_and(|v| {
                !matches!(
                    v,
                    "chat" | "responses" | "messages" | "generate_content" | "interactions"
                )
            })
        {
            return Err(BAD);
        }
        desk.settings = settings;
        desk.revision += 1;
        return Ok(desk.status());
    }
    if c.action == "recording" || c.action == "forget" {
        let mut desk = s.manual.lock().unwrap();
        return if c.action == "forget" {
            desk.saved.remove(&c.id).ok_or(MISSING)?;
            Ok(json!({"removed":true}))
        } else {
            desk.saved.get(&c.id).cloned().ok_or(MISSING)
        };
    }
    if c.action == "preview" {
        let input = {
            let mut desk = s.manual.lock().unwrap();
            let job = desk.jobs.get_mut(&c.id).ok_or(MISSING)?;
            job.valid(&c)?;
            if job.resolution.is_some() {
                return Err(STALE);
            }
            job.input.clone()
        };
        let plan = render::prepare(s, c.id, &input, c.draft.clone()).await?;
        let mut desk = s.manual.lock().unwrap();
        let job = desk.jobs.get_mut(&c.id).ok_or(MISSING)?;
        let mut response = issue(job, &c, s)?;
        response["preview"] = json!(plan.frames);
        response["mime"] = json!(plan.mime);
        response["status"] = json!(plan.status);
        response["editable"] = json!(plan.editable);
        job.prepared = Some(plan);
        response["job"] = job.view();
        return Ok(response);
    }
    let mut desk = s.manual.lock().unwrap();
    issue(desk.jobs.get_mut(&c.id).ok_or(MISSING)?, &c, s)
}
pub async fn command(s: &State, bytes: &[u8]) -> Reply {
    let Ok(c) = mock_core::parse(bytes, Format::Json) else {
        return error(400, BAD.0);
    };
    match apply(s, c).await {
        Ok(v) => json_reply(200, v),
        Err(e) => error(
            if e == MISSING {
                404
            } else if e == STALE || e.0 == "stale_revision" {
                409
            } else {
                400
            },
            e.0,
        ),
    }
}

pub async fn offer(
    s: &State,
    parts: &Parts,
    bytes: &Bytes,
    p: Provider,
    g: &mut Grant,
) -> Option<Reply> {
    let settings = s.manual.lock().unwrap().settings.clone();
    if !settings.eligible(g) {
        return None;
    }
    let problem =
        |code: &str, status: u16| json_reply(status, super::discovery::problem(p, status, code));
    if g.incident.is_some() {
        return Some(problem("manual_fault_conflict", 409));
    }
    let input = match Input::parse(s, parts, bytes, p, g) {
        Ok(v) => v,
        Err(e) => return Some(problem(e.0, 400)),
    };
    g.pinned = input.grant.pinned.clone();
    if settings.mode == Mode::Hybrid && input.suggestion.is_some() {
        return None;
    }
    let opened = Instant::now();
    let deadline = opened
        + Duration::from_millis(
            settings.wait_ms.min(
                s.connection_timeout
                    .saturating_mul(1000)
                    .saturating_sub(100),
            ),
        );
    let wake = Arc::new(Notify::new());
    let input = Arc::new(input);
    let id = {
        let mut desk = s.manual.lock().unwrap();
        if desk.jobs.len() >= 16 {
            return Some(problem("manual_capacity", 429));
        }
        desk.next += 1;
        let id = desk.next;
        desk.jobs.insert(
            id,
            Job {
                id,
                version: 1,
                opened,
                deadline,
                lease_ms: settings.lease_ms,
                claim: None,
                prepared: None,
                input: input.clone(),
                resolution: None,
                cursor: 0,
                permit: 0,
                play: false,
                end: false,
                wake: wake.clone(),
                waker: None,
            },
        );
        id
    };
    let mut guard = delivery::Guard::new(s, id);
    loop {
        let action = s
            .manual
            .lock()
            .unwrap()
            .jobs
            .get(&id)
            .and_then(|j| j.resolution);
        if !s.keys.lock().unwrap().is_live(g.id) {
            guard.close("revoked");
            return Some(problem("invalid_credentials", 401));
        }
        if Instant::now() >= deadline {
            guard.close("timed_out");
            return Some(problem("manual_timeout", 504));
        }
        match action {
            Some(Resolution::Accept) => {
                let current = s
                    .scenario
                    .lock()
                    .unwrap()
                    .source()
                    .map(|v| v.fingerprint.clone());
                let selected = scenario_again(s, &input);
                if current != input.source || input.suggestion != selected {
                    guard.close("stale_suggestion");
                    return Some(problem("stale_suggestion", 409));
                }
                guard.close("suggestion");
                return None;
            }
            Some(Resolution::Decline) => {
                guard.close("declined");
                return Some(problem("operator_declined", 403));
            }
            Some(Resolution::Send) => return Some(delivery::send(s, g, input, guard)),
            None => tokio::select! {
                _=wake.notified()=>{},
                _=g.revoked.notified()=>{},
                _=tokio::time::sleep(Duration::from_millis(50))=>{}
            },
        }
    }
}
fn scenario_again(state: &State, input: &Input) -> Option<Value> {
    let provider = match input.provider {
        Provider::Openai => "openai",
        Provider::Anthropic => "anthropic",
        Provider::Gemini => "gemini",
    };
    super::scenario::choose_for(provider, &input.turn, &input.grant, state, false).and_then(|d| {
        d.plan
            .map(|plan| json!({"winner":d.winner,"plan":plan,"revision":d.revision}))
    })
}
