//! Bounded metadata feed for the studio. Changes to the same request
//! coalesce. Readers see an explicit gap if any unseen row was evicted.
use super::{
    State,
    auth::random_id,
    inspect::Inspector,
    routes::{Reply, error, json_reply},
};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex, atomic::Ordering},
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::Sleep,
};

#[derive(Clone)]
pub struct Viewer {
    pub id: u64,
    expires: Instant,
}
struct Access {
    token: String,
    viewer: Viewer,
}
pub struct Live {
    pub(super) connected: Arc<tokio::sync::Notify>,
    permits: Arc<Semaphore>,
    serial: u64,
    viewers: Vec<Access>,
}
impl Default for Live {
    fn default() -> Self {
        Self {
            connected: Default::default(),
            permits: Arc::new(Semaphore::new(2)),
            serial: 0,
            viewers: vec![],
        }
    }
}
impl Live {
    pub(super) fn create(&mut self, seconds: u64) -> mock_core::Result<(u64, String)> {
        let token = random_id("mock-viewer-")?;
        self.serial += 1;
        self.viewers.push(Access {
            token: token.clone(),
            viewer: Viewer {
                id: self.serial,
                expires: Instant::now() + Duration::from_secs(seconds),
            },
        });
        Ok((self.serial, token))
    }
    pub fn lookup(&self, key: &str) -> Option<Viewer> {
        self.viewers
            .iter()
            .find(|v| v.token == key && v.viewer.expires > Instant::now())
            .map(|v| v.viewer.clone())
    }
    pub fn manage(&mut self, bytes: &[u8]) -> Reply {
        #[derive(Deserialize)]
        #[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
        enum Command {
            Create { seconds: u64 },
            Revoke { id: u64 },
        }
        self.viewers.retain(|v| v.viewer.expires > Instant::now());
        match mock_core::parse(bytes, mock_core::Format::Json) {
            Ok(Command::Create { seconds })
                if (1..=3600).contains(&seconds) && self.viewers.len() < 16 =>
            {
                let Ok((_, token)) = self.create(seconds) else {
                    return error(503, "entropy");
                };
                json_reply(
                    201,
                    json!({"id":self.serial,"viewer":token,"seconds":seconds}),
                )
            }
            Ok(Command::Revoke { id }) => {
                let n = self.viewers.len();
                self.viewers.retain(|v| v.viewer.id != id);
                if n == self.viewers.len() {
                    error(404, "unknown_viewer")
                } else {
                    json_reply(200, json!({"revoked":id}))
                }
            }
            _ => error(400, "invalid_viewer_request"),
        }
    }
    fn viewers(&self) -> Value {
        json!({"viewers":self.viewers.iter().filter(|v|v.viewer.expires>Instant::now()).map(|v|json!({"id":v.viewer.id,"seconds":v.viewer.expires.saturating_duration_since(Instant::now()).as_secs()})).collect::<Vec<_>>()})
    }
}
fn remaining(view: &Option<Viewer>, live: &Arc<Mutex<Live>>) -> bool {
    view.as_ref().is_none_or(|reader| {
        reader.expires > Instant::now()
            && live
                .lock()
                .unwrap()
                .viewers
                .iter()
                .any(|v| v.viewer.id == reader.id)
    })
}

struct Feed {
    _permit: OwnedSemaphorePermit,
    events: Arc<Mutex<Inspector>>,
    live: Arc<Mutex<Live>>,
    viewer: Option<Viewer>,
    last: Option<u64>,
    wait: Option<Pin<Box<Sleep>>>,
    start: Instant,
    sent: Instant,
}
impl Body for Feed {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = self.get_mut();
        if let Some(sleep) = &mut this.wait {
            std::task::ready!(sleep.as_mut().poll(cx));
        }
        if this.start.elapsed() >= Duration::from_secs(45) || !remaining(&this.viewer, &this.live) {
            return Poll::Ready(None);
        }
        let inspector = this.events.lock().unwrap();
        let cursor = inspector.cursor;
        let next = if this.last != Some(cursor) {
            let page = inspector.updates(this.last);
            this.last = Some(cursor);
            Some(format!("id: {cursor}\nevent: page\ndata: {page}\n\n"))
        } else if this.sent.elapsed() >= Duration::from_secs(4) {
            Some(": heartbeat\n\n".to_owned())
        } else {
            None
        };
        drop(inspector);
        let mut delay = Box::pin(tokio::time::sleep(Duration::from_millis(140)));
        let _ = delay.as_mut().poll(cx);
        this.wait = Some(delay);
        if let Some(data) = next {
            this.sent = Instant::now();
            Poll::Ready(Some(Ok(Frame::data(Bytes::from(data)))))
        } else {
            Poll::Pending
        }
    }
}

pub fn read(parts: &Parts, state: &State, viewer: Option<Viewer>) -> Option<Reply> {
    if parts.method != "GET" {
        return None;
    }
    let path = parts.uri.path();
    Some(match path {
        "/control/v1/events" => {
            let mut values = parts.headers.get_all("last-event-id").iter();
            let last = if let Some(v) = values.next() {
                let Some(n) = v
                    .to_str()
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|_| values.next().is_none())
                else {
                    return Some(error(400, "invalid_cursor"));
                };
                Some(n)
            } else {
                None
            };
            let Ok(permit) = state
                .live
                .lock()
                .unwrap()
                .permits
                .clone()
                .try_acquire_owned()
            else {
                return Some(error(429, "reader_limit"));
            };
            state.live.lock().unwrap().connected.notify_one();
            let feed = Feed {
                _permit: permit,
                events: state.inspector.clone(),
                live: state.live.clone(),
                viewer,
                last,
                wait: None,
                start: Instant::now(),
                sent: Instant::now(),
            };
            Response::builder()
                .header("content-type", "text/event-stream")
                .header("cache-control", "no-store")
                .header("x-content-type-options", "nosniff")
                .body(feed.boxed())
                .expect("constant headers")
        }
        "/control/v1/workspace" => {
            let project = state.scenario.lock().unwrap().status();
            let catalog = state.registry.lock().unwrap().current.clone();
            let sessions = state.sessions.lock().unwrap().list();
            let active = sessions["sessions"].as_array().map_or(0, Vec::len);
            json_reply(
                200,
                json!({"role":if viewer.is_some(){"viewer"}else{"owner"},
                "service":state.endpoint.get(),"services":state.services.is_some(),"files":state.service_root.is_some(),"lan":state.lan,"offline":!state.targets.external(),"client_targets":state.targets.configured(),"instance":state.id,
                "project":project,"clock":state.clock.status(),"catalog":catalog.revision,
                "models":catalog.snapshot.models.len(),"sessions":active,
                "active":state.metrics.active.load(Ordering::Relaxed),"version":crate::VERSION}),
            )
        }
        "/control/v1/requests" => json_reply(200, state.inspector.lock().unwrap().list()),
        _ if path.starts_with("/control/v1/requests/") => {
            let Some(id) = path
                .rsplit('/')
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| path == format!("/control/v1/requests/{n}"))
            else {
                return Some(error(400, "invalid_id"));
            };
            let data = state.inspector.lock().unwrap().detail(id, viewer.is_none());
            data.map_or_else(
                || error(404, "request_evicted_or_unknown"),
                |row| json_reply(200, row),
            )
        }
        "/control/v1/viewers" if viewer.is_none() => {
            json_reply(200, state.live.lock().unwrap().viewers())
        }
        _ => return None,
    })
}
