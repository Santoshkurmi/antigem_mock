//! Provider time is controllable. Admission, credentials and wall limits
//! always remain on the host's monotonic clock.
use super::routes::{Reply, error, json_reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;
pub(super) type Timer = Pin<Box<dyn Future<Output = ()> + Send + Sync>>;
const MAX: u64 = 365 * 24 * 60 * 60 * 1000;

#[derive(Default, Clone)]
pub(super) struct Clock(Arc<Inner>);
#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    changed: Notify,
}
struct State {
    automatic: bool,
    offset: u64,
    live: Option<Instant>,
    revision: u64,
    next: u64,
    pending: BTreeMap<u64, u64>,
    recent: VecDeque<(Change, Value)>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            automatic: false,
            offset: 0,
            live: Some(Instant::now()),
            revision: 0,
            next: 0,
            pending: BTreeMap::new(),
            recent: VecDeque::new(),
        }
    }
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Change {
    id: String,
    expected: u64,
    op: String,
    ms: Option<u64>,
}
impl State {
    fn now(&self) -> u64 {
        self.offset
            + self
                .live
                .map(|t| t.elapsed().as_millis() as u64)
                .unwrap_or(0)
    }
    fn snapshot(&self) -> Value {
        let now = self.now();
        let mut waits = self
            .pending
            .values()
            .filter(|t| **t > now)
            .copied()
            .collect::<Vec<_>>();
        waits.sort_unstable();
        json!({"clock":"provider-v1","now_ms":now,"paused":self.live.is_none(),"revision":self.revision,
           "waiting":waits.len(),"next_ms":waits.first(),"last_ms":waits.last()})
    }
    fn change(&mut self, c: Change) -> Reply {
        if let Some((old, reply)) = self.recent.iter().find(|(cmd, _)| cmd.id == c.id) {
            return if c == *old {
                json_reply(200, reply.clone())
            } else {
                error(409, "command_conflict")
            };
        }
        if self.revision != c.expected {
            return error(409, "clock_revision");
        }
        let now = self.now();
        match (c.op.as_str(), c.ms) {
            ("pause", None) => {
                self.live = None;
                self.offset = now;
            }
            ("resume", None) => {
                self.live = Some(Instant::now());
                self.offset = now;
            }
            ("step" | "idle" | "advance" | "until", _) if self.live.is_some() => {
                return error(409, "pause_clock_first");
            }
            ("step" | "idle", None) => {
                let waits = self.pending.values().copied().filter(|ms| *ms > now);
                let Some(due) = (if c.op == "step" {
                    waits.min()
                } else {
                    waits.max()
                }) else {
                    return error(409, "clock_idle");
                };
                self.offset = due;
            }
            ("advance", Some(delta)) if delta <= MAX.saturating_sub(now) => self.offset += delta,
            ("until", Some(ms)) if (now..=MAX).contains(&ms) => self.offset = ms,
            _ => return error(400, "invalid_clock_command"),
        }
        self.revision += 1;
        let snapshot = self.snapshot();
        if self.recent.len() >= 128 {
            self.recent.pop_front();
        }
        self.recent.push_back((c, snapshot.clone()));
        json_reply(200, snapshot)
    }
}
struct Registration(Clock, u64);
impl Drop for Registration {
    fn drop(&mut self) {
        self.0.unregister(self.1);
    }
}
impl Clock {
    // Only the isolated, single-client protocol driver can fast-forward waits.
    pub(super) fn simulated(start: u64) -> Self {
        let clock = Self::default();
        {
            let mut s = clock.0.state.lock().unwrap();
            s.live = None;
            s.offset = start;
            s.automatic = true;
        }
        clock
    }
    fn unregister(&self, id: u64) {
        self.0.state.lock().unwrap().pending.remove(&id);
    }
    pub fn now(&self) -> u64 {
        self.0.state.lock().unwrap().now()
    }
    pub fn status(&self) -> Value {
        self.0.state.lock().unwrap().snapshot()
    }
    pub fn command(&self, bytes: &[u8]) -> Reply {
        let Ok(c) = mock_core::parse::<Change>(bytes, mock_core::Format::Json) else {
            return error(400, "invalid_clock_command");
        };
        if !mock_core::session::name(&c.id) {
            return error(400, "invalid_clock_command");
        }
        let result = self.0.state.lock().unwrap().change(c);
        if result.status().is_success() {
            self.0.changed.notify_waiters();
        }
        result
    }
    pub fn delay(&self, ms: u64) -> Timer {
        self.timer(self.now() + ms, None)
    }
    pub fn timer(&self, until: u64, deadline: Option<Instant>) -> Timer {
        let clock = self.clone();
        Box::pin(async move {
            let future = clock.wait(until);
            if let Some(when) = deadline {
                let _ = tokio::time::timeout_at(when.into(), future).await;
            } else {
                future.await
            }
        })
    }
    async fn wait(&self, until: u64) {
        let _guard = {
            let mut s = self.0.state.lock().unwrap();
            if until <= s.now() {
                return;
            }
            if s.automatic {
                s.offset = until;
                return;
            }
            s.next += 1;
            let id = s.next;
            s.pending.insert(id, until);
            Registration(self.clone(), id)
        };
        loop {
            let wake = self.0.changed.notified();
            tokio::pin!(wake);
            wake.as_mut().enable();
            let (now, live) = {
                let s = self.0.state.lock().unwrap();
                (s.now(), s.live.is_some())
            };
            if now >= until {
                return;
            }
            if live {
                tokio::select! {_=&mut wake=>{},_=tokio::time::sleep(Duration::from_millis(until-now))=>{}}
            } else {
                wake.await
            }
        }
    }
}
