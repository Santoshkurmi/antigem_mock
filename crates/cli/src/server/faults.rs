//! Owner-controlled protocol and stream faults. The raw peer lives behind
//! a separate CLI capability and cannot be invoked by a model client.
use super::{
    State,
    auth::{Grant, Provider},
    clock::Timer,
    routes::{Reply, error, json_reply},
    transport,
};
use http_body_util::{BodyExt, Limited};
use hyper::{
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use mock_core::{
    Diagnostic, Format, Result,
    faults::{Campaign, Fault, Hit, Policy},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    pin::Pin,
    task::{Context, Poll},
};

#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
pub struct Key(u64, String, String, String);
struct Operation {
    fingerprint: String,
    request: String,
    disposition: &'static str,
}
#[derive(Default)]
pub struct Lab {
    revision: u64,
    campaign: Campaign,
    history: VecDeque<Value>,
    operations: BTreeMap<Key, Operation>,
    serial: u64,
}
impl Lab {
    pub fn open(file: Option<&str>) -> Result<Self> {
        let Some(path) = file else {
            return Ok(Self::default());
        };
        let (bytes, fmt) = crate::read_input(path)?;
        let policy: Policy = mock_core::parse(&bytes, fmt)?;
        Ok(Self {
            revision: policy.revision,
            campaign: policy.compile()?,
            ..Default::default()
        })
    }
    pub fn retain(&mut self, live: impl Fn(u64) -> bool) {
        self.operations.retain(|k, _| live(k.0));
        self.campaign.retain(live)
    }
    pub fn revoke(&mut self, key: u64) {
        self.operations.retain(|k, _| k.0 != key);
        self.campaign.retain(|id| id != key)
    }
    pub fn status(&self) -> Value {
        json!({"revision":self.revision,"catalog":mock_core::faults::catalog(),
          "policy":self.campaign.policy(),"history":self.history,
          "operations":self.operations.iter().map(|(k,op)|json!({"key_id":k.0,"request_id":op.request,
                "disposition":op.disposition})).collect::<Vec<_>>()})
    }
    pub fn change(&mut self, body: &[u8]) -> Reply {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Change {
            expected: u64,
            policy: Value,
        }
        let Ok(c) = mock_core::parse::<Change>(body, Format::Json) else {
            return error(400, "invalid_policy");
        };
        let Some(next) = self.revision.checked_add(1) else {
            return error(409, "revision_limit");
        };
        if c.expected != self.revision {
            return error(409, "stale_revision");
        }
        let candidate = if c.policy.is_null() {
            Campaign::default()
        } else {
            let Ok(p) = serde_json::from_value::<Policy>(c.policy) else {
                return error(400, "invalid_policy");
            };
            if p.revision != next {
                return error(409, "stale_revision");
            }
            match p.compile() {
                Ok(inst) => inst,
                Err(e) => return error(400, e.0),
            }
        };
        self.campaign = candidate;
        self.revision = next;
        json_reply(200, self.status())
    }
}

#[derive(Clone)]
pub struct Incident {
    hit: Hit,
    provider: Provider,
    request: String,
    route: Option<String>,
    operation: Option<Key>,
}
fn provider_name(p: Provider) -> &'static str {
    match p {
        Provider::Openai => "openai",
        Provider::Gemini => "gemini",
        Provider::Anthropic => "anthropic",
    }
}
pub(super) fn enabled(parts: &Parts) -> bool {
    let path = parts.uri.path();
    parts.method == "POST"
        && (matches!(
            path,
            "/openai/v1/chat/completions"
                | "/openai/v1/responses"
                | "/openresponses/v1/responses"
                | "/anthropic/v1/messages"
                | "/anthropic-gateway/v1/messages"
                | "/gemini/v1beta/interactions"
        ) || path.starts_with("/gemini/")
            && (path.ends_with(":generateContent") || path.ends_with(":streamGenerateContent")))
}
fn failed(p: Provider, code: &'static str, status: u16) -> Box<Reply> {
    Box::new(json_reply(
        status,
        super::discovery::problem(p, status, code),
    ))
}

pub fn select(
    parts: &Parts,
    body: &[u8],
    p: Provider,
    g: &Grant,
    s: &State,
) -> std::result::Result<Option<Incident>, Box<Reply>> {
    use sha2::{Digest, Sha256};
    if !enabled(parts) {
        return Ok(None);
    }
    {
        let lab = s.faults.lock().unwrap();
        if lab.campaign.policy().is_none() && lab.operations.is_empty() {
            return Ok(None);
        }
    }
    let metadata = mock_core::decode(body, Format::Json).ok();
    let flow = s.scenario.lock().unwrap().source();
    let flow = flow.as_ref().and_then(|current| current.session.as_ref());
    let run = g
        .hints
        .run
        .as_deref()
        .or_else(|| {
            let field = flow?.metadata_key.as_deref()?;
            metadata
                .as_ref()?
                .get("metadata")?
                .get(field)?
                .as_str()
                .filter(|name| mock_core::session::name(name))
        })
        .unwrap_or("default");
    let actor = g.hints.actor.as_deref().unwrap_or("main");
    let operation = g
        .operation
        .as_ref()
        .map(|v| Key(g.id, run.into(), actor.into(), v.clone()));
    let input = || {
        format!(
            "{:x}",
            Sha256::new()
                .chain_update(parts.uri.to_string())
                .chain_update([0])
                .chain_update(body)
                .finalize()
        )
    };
    let current = s.sessions.lock().unwrap().state_for(g.id, run, actor);
    let state = current
        .as_deref()
        .or_else(|| flow.map(|f| f.initial.as_str()));
    let mut lab = s.faults.lock().unwrap();
    if let Some(saved) = operation.as_ref().and_then(|k| lab.operations.get(k)) {
        let mut denied = failed(
            p,
            if saved.fingerprint != input() {
                "operation_conflict"
            } else {
                saved.disposition
            },
            409,
        );
        denied
            .headers_mut()
            .insert("x-mock-original-request-id", saved.request.parse().unwrap());
        denied
            .headers_mut()
            .insert("x-should-retry", "false".parse().unwrap());
        return Err(denied);
    }
    let mut hints = g.hints.clone();
    hints.run = Some(run.into());
    let Some(hit) = lab
        .campaign
        .select(
            g.id,
            provider_name(p),
            state,
            g.operation.as_deref(),
            &hints,
        )
        .map_err(|e| failed(p, e.0, 409))?
    else {
        return Ok(None);
    };
    lab.serial += 1;
    let request = format!("req_mock_{}", lab.serial);
    let stream = metadata.as_ref().is_some_and(|v| v["stream"] == true)
        || parts.uri.path().ends_with(":streamGenerateContent");
    if hit.kind.surface() == "stream" && !stream {
        return Err(failed(p, "stream_required", 400));
    }
    let operation = if hit.kind == Fault::PostSuccess {
        let key = operation.ok_or_else(|| failed(p, "operation_required", 400))?;
        if stream || !parts.uri.path().ends_with("/chat/completions") {
            return Err(failed(p, "plain_chat_required", 400));
        }
        if lab.operations.len() >= 512 {
            return Err(failed(p, "operation_limit", 409));
        }
        lab.operations.insert(
            key.clone(),
            Operation {
                fingerprint: input(),
                request: request.clone(),
                disposition: "operation_indeterminate",
            },
        );
        Some(key)
    } else {
        None
    };
    if lab.history.len() >= 128 {
        lab.history.pop_front();
    }
    lab.history.push_back(
        json!({"request_id":request,"key_id":g.id,"time_ms":hints.time_ms,
        "route":hints.route,"state":state,"decision":hit}),
    );
    Ok(Some(Incident {
        hit,
        provider: p,
        request,
        operation,
        route: hints.route,
    }))
}
impl Incident {
    pub fn marker(&self) -> Value {
        json!({"id":self.hit.id,"kind":self.hit.kind,"request_id":self.request})
    }
    fn tag(&self, r: &mut Reply) {
        let name = match self.provider {
            Provider::Anthropic => "request-id",
            Provider::Openai => "x-request-id",
            Provider::Gemini => "x-mock-fault-id",
        };
        r.headers_mut().insert(name, self.request.parse().unwrap());
        r.headers_mut()
            .insert("x-mock-fault-id", self.request.parse().unwrap());
        if let Some(ms) = self.hit.rule.retry_after_ms {
            r.headers_mut()
                .insert("retry-after", ms.div_ceil(1000).into());
            if self.provider == Provider::Openai {
                r.headers_mut().insert("retry-after-ms", ms.into());
            }
        }
        if let Some(b) = self.hit.rule.retryable {
            r.headers_mut()
                .insert("x-should-retry", b.to_string().parse().unwrap());
        }
    }
    fn problem(&self, status: u16, code: &str) -> Value {
        let mut v = super::discovery::problem(self.provider, status, code);
        if self.provider == Provider::Anthropic {
            v["request_id"] = json!(self.request);
        }
        v
    }
    pub fn early(&self) -> Option<Reply> {
        let (status, code) = match self.hit.kind {
            Fault::Auth => (401, "invalid_api_key"),
            Fault::InvalidInput => (400, "invalid_request"),
            Fault::Throttle => (429, "rate_limit_exceeded"),
            Fault::Overload => (
                if self.provider == Provider::Anthropic {
                    529
                } else {
                    503
                },
                "overloaded",
            ),
            Fault::Timeout => (504, "gateway_timeout"),
            Fault::Redirect => (303, "local_redirect"),
            Fault::Loss => (503, "connection_lost"),
            _ => return None,
        };
        let mut r = json_reply(status, self.problem(status, code));
        if status == 303 {
            let location = match self.provider {
                Provider::Openai => "/openai/v1/check",
                Provider::Anthropic => "/anthropic/v1/check",
                Provider::Gemini => "/gemini/v1beta/check",
            };
            r.headers_mut()
                .insert("location", location.parse().unwrap());
        } else if self.hit.kind == Fault::Loss {
            r.extensions_mut()
                .insert(transport::Headers { ms: 0, close: true });
        }
        self.tag(&mut r);
        Some(r)
    }
    pub fn after(&self, s: &State, mut reply: Reply) -> Reply {
        let ms = self.hit.rule.delay_ms.unwrap_or(0);
        self.tag(&mut reply);
        if !reply.status().is_success() {
            if let Some(k) = &self.operation {
                s.faults.lock().unwrap().operations.remove(k);
            }
            return reply;
        }
        match self.hit.kind {
            Fault::DelayHeaders => {
                let hints = reply.extensions_mut();
                if let Some(h) = hints.get_mut::<transport::Headers>() {
                    h.ms += ms
                } else {
                    hints.insert(transport::Headers { ms, close: false });
                }
            }
            Fault::DelayBody => {
                let (parts, body) = reply.into_parts();
                reply = hyper::Response::from_parts(
                    parts,
                    Deferred {
                        body,
                        delay: Some(s.clock.delay(ms.into())),
                    }
                    .boxed(),
                )
            }
            Fault::PostSuccess => {
                if let Some(key) = self.operation.clone() {
                    reply.extensions_mut().insert(key);
                }
            }
            Fault::StreamError | Fault::StallArguments
                if reply.extensions().get::<transport::Headers>().is_none() =>
            {
                return error(400, "unsupported_stream_boundary");
            }
            _ => (),
        }
        reply
    }
    pub fn stream(
        &self,
        records: &mut Vec<(mock_core::schedule::Kind, Bytes)>,
        schedule: &mut mock_core::schedule::Schedule,
        sse: bool,
    ) -> Result<bool> {
        use mock_core::schedule::{Kind, Pause};
        let occurrence = self.hit.rule.occurrence.unwrap_or(1);
        match self.hit.kind {
            Fault::StallArguments => schedule.pauses.push(Pause {
                before: Kind::Arguments,
                occurrence,
                ms: self.hit.rule.delay_ms.unwrap(),
            }),
            Fault::StreamError => {
                if !sse || schedule.fault.is_some() {
                    return Err(Diagnostic("unsupported_stream_boundary"));
                }
                let after = self.hit.rule.after.unwrap_or(Kind::Text);
                let (i, _) = records
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.0 == after)
                    .nth(usize::from(occurrence) - 1)
                    .ok_or(Diagnostic("missing_boundary"))?;
                records.truncate(i + 1);
                let mut envelope = self.problem(
                    if self.provider == Provider::Anthropic {
                        529
                    } else {
                        503
                    },
                    "overloaded",
                );
                let frame = match self.route.as_deref() {
                    Some("responses") => format!(
                        "event: error\ndata: {}\n\n",
                        json!({"type":"error","code":"server_error","message":"overloaded","param":null,"sequence_number":i+1})
                    ),
                    Some("interactions") => {
                        envelope["event_type"] = json!("error");
                        format!("event: error\ndata: {envelope}\n\n")
                    }
                    _ if self.provider == Provider::Anthropic => {
                        format!("event: error\ndata: {envelope}\n\n")
                    }
                    _ => {
                        envelope["request_id"] = json!(self.request);
                        format!("data: {envelope}\n\n")
                    }
                };
                records.push((Kind::Other, Bytes::from(frame)));
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

pub async fn lose_ack(s: &State, key: Key, reply: Reply) -> io::Result<Reply> {
    let success = Limited::new(reply.into_body(), mock_core::MAX_INPUT)
        .collect()
        .await
        .is_ok();
    if success && let Some(op) = s.faults.lock().unwrap().operations.get_mut(&key) {
        op.disposition = "operation_committed"
    }
    Err(io::ErrorKind::ConnectionAborted.into())
}
struct Deferred {
    body: http_body_util::combinators::BoxBody<Bytes, io::Error>,
    delay: Option<Timer>,
}
impl Body for Deferred {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        if let Some(wait) = &mut self.delay {
            std::task::ready!(wait.as_mut().poll(cx));
            self.delay = None;
        }
        Pin::new(&mut self.body).poll_frame(cx)
    }
}
