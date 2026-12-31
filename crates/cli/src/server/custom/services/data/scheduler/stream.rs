//! Per-job replay and a bounded live SSE tail with access checks on every poll.
use super::*;
use http_body_util::BodyExt;
use hyper::body::{Body, Frame};
use std::{
    pin::Pin,
    sync::Weak,
    task::{Context, Poll},
    time::{Duration, Instant},
};
use tokio::time::Sleep;

struct Tail {
    state: Weak<State>,
    key: u64,
    version: u64,
    scope: ScopeId,
    id: String,
    after: u64,
    timer: Option<Pin<Box<Sleep>>>,
    expiry: Instant,
    end: bool,
}
fn chunk(data: Value) -> Frame<Bytes> {
    Frame::data(Bytes::from(format!(
        "id: {}\nevent: progress\ndata: {}\n\n",
        data["cursor"], data
    )))
}
fn packet(status: &Value, id: &str, after: u64) -> Result<Value> {
    let job = status["jobs"]
        .as_array()
        .and_then(|v| v.iter().find(|j| j["id"] == id))
        .ok_or(MISSING)?;
    let history = status["history"].as_array().ok_or(INVALID)?;
    let gap = history.first().is_some_and(|v| {
        v["sequence"]
            .as_u64()
            .is_some_and(|n| n > after.saturating_add(1))
    });
    let records = history
        .iter()
        .filter(|v| v["id"] == id && v["sequence"].as_u64().is_some_and(|seq| seq > after))
        .collect::<Vec<_>>();
    Ok(
        json!({"job":job,"records":records,"cursor":status["cursor"],"gap":gap,"version":status["version"]}),
    )
}
impl Body for Tail {
    type Data = Bytes;
    type Error = std::io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, Self::Error>>> {
        let this = self.as_mut().get_mut();
        if this.end || Instant::now() >= this.expiry {
            return Poll::Ready(None);
        }
        if let Some(time) = &mut this.timer {
            std::task::ready!(time.as_mut().poll(cx));
        }
        let Some(state) = this.state.upgrade() else {
            return Poll::Ready(None);
        };
        if !state.keys.lock().unwrap().is_live(this.key) {
            return Poll::Ready(None);
        }
        let mut book = state.services.as_ref().unwrap().lock().unwrap();
        if book.revision != this.version {
            return Poll::Ready(None);
        }
        let view = control::apply(&mut book, &this.scope, Action::Poll, state.clock.now())
            .and_then(|status| packet(&status, &this.id, this.after));
        let Ok(value) = view else {
            return Poll::Ready(None);
        };
        let immediate = this.timer.is_none();
        this.end = value["job"]["terminal"] == true;
        this.after = value["cursor"].as_u64().unwrap_or_default();
        let mut timer = Box::pin(tokio::time::sleep(Duration::from_millis(100)));
        let _ = timer.as_mut().poll(cx);
        this.timer = Some(timer);
        if immediate || this.end || value["records"].as_array().is_some_and(|q| !q.is_empty()) {
            Poll::Ready(Some(Ok(chunk(value))))
        } else {
            Poll::Pending
        }
    }
}

fn handle(
    s: &Arc<State>,
    g: &Grant,
    request: &Parts,
    bytes: &[u8],
    service: &str,
    tail: &str,
) -> Result<Reply> {
    let mut book = s.services.as_ref().ok_or(MISSING)?.lock().unwrap();
    let rules = book
        .active
        .as_ref()
        .and_then(|v| v.models.get(service))
        .and_then(|v| v.scheduler.clone())
        .ok_or(MISSING)?;
    if g.scopes != Some([Scope::Service].into()) || g.models.is_some() || g.provider.is_some() {
        return Err(FORBIDDEN);
    }
    if g.expected.is_some_and(|n| n != book.revision) {
        return Err(STALE);
    }
    let scope = ScopeId {
        service: service.into(),
        tenant: rules.tenant.clone(),
        run: g.hints.run.clone().unwrap_or_else(|| "main".into()),
    };
    let now = s.clock.now();
    if let Some(topic) = tail.strip_prefix("_callbacks/") {
        if g.hints.account.as_ref() != Some(&rules.callback_account) {
            return Err(FORBIDDEN);
        }
        if request.method != "POST"
            || request.uri.query().is_some()
            || !safe(topic)
            || request
                .headers
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_none_or(|v| v.split(';').next() != Some("application/json"))
        {
            return Err(INVALID);
        }
        let callback = parse(bytes, Format::Json)?;
        let answer = control::apply(
            &mut book,
            &scope,
            Action::Receive {
                topic: topic.to_owned(),
                callback,
            },
            now,
        )?;
        return Ok(json_reply(200, answer));
    }
    if g.hints.account.as_ref() != Some(&rules.tenant) {
        return Err(FORBIDDEN);
    }
    #[cfg(feature = "realtime")]
    if !book.journeys.can_read(g) {
        return Err(FORBIDDEN);
    }
    let path = tail.strip_prefix("_jobs/").ok_or(MISSING)?;
    if let Some(rest) = path.strip_prefix("attach/") {
        let fields = rest.split('/').collect::<Vec<_>>();
        let [table, row, name] = fields.as_slice() else {
            return Err(INVALID);
        };
        if request.method != "POST"
            || request.uri.query().is_some()
            || fields.iter().any(|k| !safe(k))
            || request.headers.contains_key("content-encoding")
            || request.headers.get_all("content-type").iter().count() != 1
        {
            return Err(INVALID);
        }
        if bytes.len() > 65536 {
            return Err(CAPACITY);
        }
        let mime = request
            .headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .filter(|m| matches!(*m, "image/png" | "image/jpeg"))
            .ok_or(INVALID)?;
        let asset = columns::Asset {
            table: (*table).into(),
            row: (*row).into(),
            mime: mime.into(),
            sha256: hash(bytes),
            base64: STANDARD.encode(bytes),
        };
        let Registry {
            database, active, ..
        } = &mut *book;
        let model = active
            .as_ref()
            .and_then(|p| p.models.get(service))
            .ok_or(MISSING)?;
        let result = database.upload_job(model, &scope, name, asset, now)?;
        return Ok(json_reply(
            if result["duplicate"] == true {
                200
            } else {
                202
            },
            result,
        ));
    }
    let (id, live) = path
        .strip_suffix("/events")
        .map_or((path, false), |id| (id, true));
    if request.method != "GET" || !safe(id) || !bytes.is_empty() {
        return Err(INVALID);
    }
    let after = match request.uri.query() {
        Some(q) => q
            .strip_prefix("after=")
            .and_then(|n| n.parse::<u64>().ok())
            .ok_or(INVALID)?,
        None => 0,
    };
    let status = control::apply(&mut book, &scope, Action::Poll, now)?;
    if after > status["cursor"].as_u64().ok_or(INVALID)? {
        return Err(STALE);
    }
    let view = packet(&status, id, after)?;
    if !live {
        return Ok(json_reply(200, view));
    }
    let body = Tail {
        state: Arc::downgrade(s),
        key: g.id,
        version: book.revision,
        scope,
        id: id.into(),
        after,
        timer: None,
        expiry: Instant::now() + Duration::from_secs(12),
        end: false,
    };
    Ok(hyper::Response::builder()
        .status(200)
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(body.boxed())
        .unwrap())
}
pub(in crate::server) fn route(
    s: &Arc<State>,
    g: &Grant,
    request: &Parts,
    bytes: &[u8],
) -> Option<Reply> {
    let (service, path) = request.uri.path().strip_prefix(PREFIX)?.split_once('/')?;
    if !path.starts_with("_jobs/") && !path.starts_with("_callbacks/") {
        return None;
    }
    if !s
        .services
        .as_ref()?
        .lock()
        .unwrap()
        .active
        .as_ref()?
        .models
        .get(service)
        .is_some_and(|m| m.scheduler.is_some())
    {
        return None;
    }
    Some(handle(s, g, request, bytes, service, path).unwrap_or_else(failure))
}
