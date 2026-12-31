use super::*;
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::body::{Body, Frame, SizeHint};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};
pub(in crate::server::custom::services) struct Incoming<'a> {
    pub service: &'a str,
    pub revision: u64,
    pub plan: &'a Plan,
    pub parts: &'a Parts,
    pub body: &'a [u8],
    pub grant: &'a Grant,
    pub previous: Option<&'a behavior::Log>,
    pub start: Instant,
}
pub(super) fn projection(value: &Value, allow: &BTreeSet<String>) -> Result<(Value, usize)> {
    let map = value.as_object().ok_or(ACCESS)?;
    if map.len() > 64 || crate::server::client::credentials_in(&value.to_string()) {
        return Err(ACCESS);
    }
    let mut out = json!({});
    let mut skipped = 0;
    for (k, v) in map {
        if !field(k) {
            return Err(ACCESS);
        }
        if !allow.contains(k) {
            skipped += 1;
            continue;
        }
        // An explicitly selected top-level object includes its children.
        scripts::screen(v)?;
        files::screen(v)?;
        out[k] = v.clone()
    }
    Ok((out, skipped))
}
fn prepare(input: &Incoming, decision: &Decision, policy: &Policy) -> Result<Record> {
    let Incoming {
        grant: g,
        parts,
        body,
        plan,
        service,
        ..
    } = input;
    if decision.mime != "application/json"
        || body.len() > 16384
        || decision.payload.len() > 16384
        || parts.headers.contains_key("cookie")
        || parts.headers.contains_key("x-mock-service-key")
        || decision
            .action
            .as_ref()
            .is_some_and(|v| v.timing.manual || v.headers.contains_key("set-cookie"))
        || matches!(parts.method.as_str(), "HEAD" | "OPTIONS")
    {
        return Err(ACCESS);
    }
    let path = parts
        .uri
        .path()
        .strip_prefix(&format!("{PREFIX}{service}"))
        .ok_or(INVALID)?;
    if path.len() > 512
        || !path.trim_start_matches('/').split('/').all(safe)
        || mock_core::pack::sensitive(path.trim_start_matches('/'))
    {
        return Err(ACCESS);
    }
    let (request, mut masked) = if body.is_empty() {
        (None, 0)
    } else {
        let (v, n) = projection(&decode(body, Format::Json)?, &policy.request)?;
        (Some(v), n)
    };
    let mut query = vec![];
    for (k, v) in form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes()) {
        if !field(&k) || mock_core::pack::sensitive(&v) || v.len() > 256 || query.len() >= 32 {
            return Err(ACCESS);
        }
        if policy.query.contains(k.as_ref()) {
            query.push((k.into_owned(), v.into_owned()))
        } else {
            masked += 1
        }
    }
    let mut headers = vec![];
    for (k, v) in &parts.headers {
        let name = k.as_str();
        if !policy.headers.contains(name) {
            if name.starts_with("x-fixture-") || name == "x-client-locale" {
                masked += 1
            }
            continue;
        }
        let text = v.to_str().map_err(|_| ACCESS)?;
        if mock_core::pack::sensitive(text) || text.len() > 256 || headers.len() >= 16 {
            return Err(ACCESS);
        }
        headers.push((name.to_owned(), text.to_owned()))
    }
    let response = decode(&decision.payload, Format::Json)?;
    let codes = validation_codes(decision);
    let (response, masked_outputs) = if decision.invalid {
        (json!({}), response.as_object().map_or(1, |m| m.len()))
    } else {
        projection(&response, &policy.response)?
    };
    let Service::Http {
        contracts,
        behaviors,
        conditions,
        ..
    } = http_service(plan, service)?
    else {
        return Err(ACCESS);
    };
    let scope = hash(
        json!([g.id, g.hints.account, policy.actor])
            .to_string()
            .as_bytes(),
    );
    let timing = json!({"turn":input.previous.map_or(1,|v|v.turn.saturating_add(1)),"attempt":g.hints.attempt.max(1),
        "time_ms":g.hints.time_ms,"seed":g.hints.seed,"actor":policy.actor,"run":policy.run,
        "last_rule":input.previous.map(|v|v.last.as_str()).filter(|v|safe(v))});
    let row = Record {
        id: 0,
        revision: input.revision,
        project: plan.source.id.clone(),
        service: service.to_string(),
        route: decision.route.id.clone(),
        scope,
        account: g.hints.account.clone().ok_or(ACCESS)?,
        contract: hash(
            json!([
                decision.route,
                contracts.get(&decision.route.id),
                behaviors.get(&decision.route.id),
                conditions.get(&decision.route.id)
            ])
            .to_string()
            .as_bytes(),
        ),
        method: parts.method.to_string(),
        path: path.into(),
        query,
        headers,
        request,
        response,
        observed: policy.request.clone(),
        allowed: policy.response.clone(),
        masked_inputs: masked,
        masked_outputs,
        status: decision.status,
        branch: decision
            .action
            .as_ref()
            .map(|a| a.branch.clone())
            .filter(|v| safe(v)),
        codes,
        timing,
        elapsed_us: 0,
        complete: false,
    };
    if json!(row).to_string().len() > 8192 {
        return Err(LIMIT);
    }
    Ok(row)
}
struct PendingRecord {
    history: Arc<Mutex<History>>,
    row: Option<Record>,
    until: Instant,
    epoch: u64,
    start: Instant,
    expected: [u8; 32],
}
impl PendingRecord {
    fn finish(&mut self, complete: bool) {
        let Some(mut row) = self.row.take() else {
            return;
        };
        let mut h = self.history.lock().unwrap();
        if self.epoch != h.epoch {
            return;
        }
        h.active = h.active.saturating_sub(1);
        if Instant::now() >= self.until {
            return;
        }
        row.complete = complete;
        if !complete {
            row.response = Value::Null;
            row.request = None;
            row.query.clear();
            row.headers.clear();
        }
        row.elapsed_us = self.start.elapsed().as_micros() as u64;
        h.next += 1;
        row.id = h.next;
        if h.rows.len() >= MAX {
            h.rows.pop_front();
            h.evicted += 1
        }
        h.rows.push_back(row);
    }
}
impl Drop for PendingRecord {
    fn drop(&mut self) {
        self.finish(false)
    }
}
#[derive(Clone)]
pub(in crate::server) struct Stamp(Arc<Mutex<PendingRecord>>);
impl Desk {
    pub(in crate::server::custom::services) fn begin(
        &mut self,
        input: Incoming,
        d: &Decision,
    ) -> Option<Stamp> {
        let session = self.session.as_mut()?;
        let p = &session.policy;
        if session.remaining == 0
            || session.until <= Instant::now()
            || input.revision != session.revision
            || p.service != input.service
            || !p.routes.contains(&d.route.id)
            || input.grant.id != p.key_id
            || input.grant.hints.run.as_ref() != Some(&p.run)
            || input.grant.hints.actor.as_ref() != Some(&p.actor)
        {
            return None;
        }
        session.remaining -= 1;
        let mut h = self.history.lock().unwrap();
        let Ok(row) = prepare(&input, d, p) else {
            h.rejected += 1;
            return None;
        };
        if h.active >= 8 {
            h.rejected += 1;
            return None;
        }
        h.active += 1;
        Some(Stamp(Arc::new(Mutex::new(PendingRecord {
            history: self.history.clone(),
            epoch: h.epoch,
            start: input.start,
            until: session.until,
            expected: Sha256::digest(&d.payload).into(),
            row: Some(row),
        }))))
    }
}
struct Producing {
    inner: BoxBody<Bytes, io::Error>,
    hash: Sha256,
    stamp: Stamp,
}
impl Producing {
    fn finish(&mut self) {
        let mut pending = self.stamp.0.lock().unwrap();
        let same = pending.expected == <[u8; 32]>::from(self.hash.clone().finalize());
        pending.finish(same)
    }
}
impl Body for Producing {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        ctx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let me = self.get_mut();
        let item = Pin::new(&mut me.inner).poll_frame(ctx);
        match &item {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    me.hash.update(data)
                }
                if me.inner.is_end_stream() {
                    me.finish()
                }
            }
            Poll::Ready(None) => me.finish(),
            _ => (),
        }
        item
    }
    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}
pub(in crate::server) fn observe(mut reply: Reply, stamp: Option<Stamp>) -> Reply {
    let Some(stamp) = stamp else { return reply };
    if stamp
        .0
        .lock()
        .unwrap()
        .row
        .as_ref()
        .is_none_or(|row| row.status != reply.status().as_u16())
    {
        return reply;
    }
    let inner = std::mem::replace(reply.body_mut(), full(Bytes::new()));
    *reply.body_mut() = Producing {
        inner,
        hash: Sha256::new(),
        stamp,
    }
    .boxed();
    reply
}

pub(super) fn validation_codes(decision: &Decision) -> Vec<String> {
    let mut codes = vec![];
    if let Some(validation) = &decision.validation
        && let Some(issues) = validation["error"]["issues"].as_array()
    {
        for v in issues.iter().take(8) {
            if let Some(code) = v["code"].as_str().filter(|s| safe(s)) {
                codes.push(code.to_owned())
            }
        }
    }
    codes
}
