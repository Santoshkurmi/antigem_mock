use super::*;
use crate::server::auth::Keys;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};

type Shared = Arc<Mutex<Entry>>;
#[derive(Default)]
pub(super) struct Queue {
    entries: Mutex<VecDeque<Shared>>,
}
struct Entry {
    id: String,
    revision: u64,
    service: String,
    route: String,
    status: u16,
    actor: Option<String>,
    expires: Instant,
    lease: Instant,
    state: &'static str,
    terminal: bool,
    step: bool,
    text: String,
    suggested: Option<String>,
    cursor: usize,
    frames: usize,
    size: usize,
    monitor: behavior::Monitor,
}
fn content(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 4096 || mock_core::pack::sensitive(value) {
        return Err(BAD);
    }
    Ok(())
}
impl Entry {
    fn stop(&mut self, state: &'static str) {
        if !self.terminal {
            self.terminal = true;
            self.state = state;
            self.actor = None;
            self.suggested = None;
            self.revision += 1;
            self.monitor.mark(state, self.cursor, self.frames);
        }
    }
    fn expire(&mut self) {
        if self.terminal {
            return;
        }
        let now = Instant::now();
        if now >= self.expires {
            self.stop("expired")
        } else if self.actor.is_some() && now >= self.lease {
            self.release()
        }
    }
    fn release(&mut self) {
        self.actor = None;
        self.suggested = None;
        self.step = false;
        self.state = "waiting";
        self.revision += 1;
        self.monitor.mark("waiting", self.cursor, self.frames)
    }
    fn view(&self) -> Value {
        json!({"id":self.id,"revision":self.revision,"service":self.service,"route":self.route,
            "status":self.status,"actor":self.actor,"remaining_ms":self.expires.saturating_duration_since(Instant::now()).as_millis(),
            "state":self.state,"finished":self.terminal,"sent":self.cursor,"frames":self.frames,
            "pending":if self.terminal{None}else{Some(&self.text[self.cursor..])},
            "suggested":self.suggested})
    }
    fn replace(&mut self, next: &str) -> Result<()> {
        let mut text = self.text[..self.cursor].to_owned();
        text.push_str(next);
        content(&text)?;
        self.text = text;
        self.suggested = None;
        Ok(())
    }
    fn capture(&self, op: &Value) -> Result<Value> {
        if self.state != "produced" {
            return Err(CONFLICT);
        }
        let output = json!({"service":self.service,"route":self.route,
            "rule":{"id":"reviewed","choices":[{"encoding":"text","body":self.text,"status":self.status}]},
            "test":{"id":"reviewed","request":"manual","status":self.status,"json":self.text}});
        let digest = hash(output.to_string().as_bytes());
        if let Some(approved) = op.get("reviewed")
            && approved != &digest
        {
            return Err(REVIEW);
        }
        Ok(json!({"draft":output,"review":digest,"accepted":op.get("reviewed").is_some()}))
    }
    fn update(&mut self, actor: &str, until: Instant, op: &Value) -> Result<Value> {
        self.expire();
        if op["expected"].as_u64() != Some(self.revision) {
            return Err(CONFLICT);
        }
        if op["action"] == "capture" {
            return self.capture(op);
        }
        if self.terminal {
            return Err(CONFLICT);
        }
        let command = op["op"].as_str().ok_or(BAD)?;
        let owner = actor == "owner";
        if command == "takeover" && owner {
            let suggestion = self.suggested.take();
            self.release();
            self.suggested = suggestion;
            self.actor = Some(actor.into());
            self.state = "paused";
        } else if command == "claim" && self.actor.is_none() {
            self.actor = Some(actor.into());
            self.state = "paused";
        } else if owner && command == "cancel" {
            self.stop("cancelled");
        } else if self.actor.as_deref() != Some(actor) {
            return Err(DENY);
        } else {
            match command {
                "pause" => {
                    self.state = "paused";
                    self.step = false
                }
                "resume" => {
                    self.state = "playing";
                    self.step = false
                }
                "step" if !self.step => {
                    self.step = true;
                    self.state = "paused"
                }
                "release" => self.release(),
                "cancel" => self.stop("cancelled"),
                "reject" => self.stop("rejected"),
                "suggest" if self.state == "paused" => {
                    let value = op["text"].as_str().ok_or(BAD)?;
                    content(value)?;
                    self.suggested = Some(value.to_owned())
                }
                "edit" if self.state == "paused" => {
                    self.replace(op["text"].as_str().ok_or(BAD)?)?
                }
                "approve" if self.state == "paused" => {
                    let next = self.suggested.clone().ok_or(CONFLICT)?;
                    self.replace(&next)?
                }
                _ => return Err(CONFLICT),
            }
        }
        self.lease = until.min(Instant::now() + Duration::from_secs(15));
        self.revision += 1;
        Ok(self.view())
    }
}

impl Queue {
    fn push(&self, item: Shared) -> Result<()> {
        let mut list = self.entries.lock().unwrap();
        if list.iter().filter(|e| !e.lock().unwrap().terminal).count() >= 8 {
            return Err(LIMIT);
        }
        if list.len() >= 24 {
            let old = list
                .iter()
                .position(|e| e.lock().unwrap().terminal)
                .ok_or(LIMIT)?;
            list.remove(old);
        }
        list.push_back(item);
        Ok(())
    }
    pub fn view(&self) -> Value {
        let list = self.entries.lock().unwrap();
        let items = list
            .iter()
            .rev()
            .map(|item| {
                let mut item = item.lock().unwrap();
                item.expire();
                item.view()
            })
            .collect::<Vec<_>>();
        json!({"items":items})
    }
    pub fn revoke(&self, name: &str) {
        for item in self.entries.lock().unwrap().iter() {
            let mut job = item.lock().unwrap();
            if job.actor.as_deref() == Some(name) && !job.terminal {
                job.release()
            }
        }
    }
    pub fn execute(&self, name: &str, until: Instant, op: &Value) -> Result<Value> {
        let id = op["id"].as_str().ok_or(BAD)?;
        let list = self.entries.lock().unwrap();
        for item in list.iter() {
            let mut job = item.lock().unwrap();
            if job.id == id {
                return job.update(name, until, op);
            }
        }
        Err(MISS)
    }
}

struct Manual {
    job: Shared,
    keys: Arc<Mutex<Keys>>,
    key: u64,
    tick: Pin<Box<tokio::time::Sleep>>,
}
impl Drop for Manual {
    fn drop(&mut self) {
        self.job.lock().unwrap().stop("cancelled")
    }
}
impl Body for Manual {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let me = self.get_mut();
        std::task::ready!(me.tick.as_mut().poll(cx));
        let live = me.keys.lock().unwrap().is_live(me.key);
        let mut row = me.job.lock().unwrap();
        row.expire();
        if !live {
            row.stop("revoked")
        }
        if row.terminal {
            if row.state == "produced" {
                return Poll::Ready(None);
            }
            return Poll::Ready(Some(Err(io::ErrorKind::Interrupted.into())));
        }
        let send = row.step || row.state == "playing";
        me.tick.as_mut().reset(
            tokio::time::Instant::now() + Duration::from_millis(if send { 100 } else { 25 }),
        );
        if !send {
            let _ = me.tick.as_mut().poll(cx);
            return Poll::Pending;
        }
        let mut end = (row.cursor + row.size).min(row.text.len());
        while !row.text.is_char_boundary(end) {
            end += 1
        }
        let data = Bytes::copy_from_slice(&row.text.as_bytes()[row.cursor..end]);
        row.cursor = end;
        row.frames += 1;
        // Edits are forbidden during playback. Keep the lease version stable
        // while playing so a human can pause a fast stream between polls.
        if row.step {
            row.revision += 1;
        }
        row.step = false;
        row.monitor.mark("producing", row.cursor, row.frames);
        if end == row.text.len() {
            row.stop("produced")
        }
        Poll::Ready(Some(Ok(Frame::data(data))))
    }
}
pub(in crate::server::custom::services) async fn hold(
    state: &State,
    key: u64,
    mut response: Reply,
    target: (String, String),
    body: Bytes,
    chunk: usize,
    monitor: behavior::Monitor,
) -> Reply {
    let Ok(text) = std::str::from_utf8(&body) else {
        return error(400, "manual_requires_text");
    };
    if content(text).is_err() {
        return error(400, "manual_content");
    }
    let Ok(id) = crate::server::auth::random_id("held-") else {
        return error(503, "unavailable");
    };
    let now = Instant::now();
    monitor.mark("waiting", 0, 0);
    let row = Arc::new(Mutex::new(Entry {
        id,
        revision: 1,
        service: target.0,
        route: target.1,
        status: response.status().as_u16(),
        actor: None,
        expires: now + Duration::from_secs(45),
        lease: now,
        state: "waiting",
        step: false,
        terminal: false,
        text: text.to_owned(),
        suggested: None,
        cursor: 0,
        frames: 0,
        size: chunk.clamp(1, 4096),
        monitor,
    }));
    if state.service_ops.queue.push(row.clone()).is_err() {
        return error(429, "manual_capacity");
    }
    let stream = Manual {
        job: row.clone(),
        keys: state.keys.clone(),
        key,
        tick: Box::pin(tokio::time::sleep(Duration::ZERO)),
    };
    loop {
        let live = state.keys.lock().unwrap().is_live(key);
        {
            let mut job = row.lock().unwrap();
            job.expire();
            if !live {
                job.stop("revoked")
            }
            if job.terminal {
                return match job.state {
                    "expired" => error(504, "manual_timeout"),
                    "revoked" => error(401, "invalid_credentials"),
                    "rejected" => error(403, "manual_rejected"),
                    _ => error(409, "manual_cancelled"),
                };
            }
            if job.step || job.state == "playing" {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    *response.body_mut() = stream.boxed();
    response
}
