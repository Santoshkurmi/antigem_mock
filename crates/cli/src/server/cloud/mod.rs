//! Key-bound local service profiles. No network client, credential discovery
//! or access to provider resources is needed by these fixtures.
pub(super) mod bedrock;
mod specialized;
use super::{
    State,
    auth::{Grant, Scope},
    routes::{Reply, error, full, json_reply},
};
use hyper::{Response, body::Bytes, http::request::Parts};
use mock_core::{Diagnostic, Format, Result, decode, parse, session::name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_cloud_request");
const DENIED: Diagnostic = Diagnostic("cloud_scope");
const HIDDEN: Diagnostic = Diagnostic("cloud_not_found");
const STALE: Diagnostic = Diagnostic("cloud_conflict");
const LIMIT: Diagnostic = Diagnostic("cloud_limit");
const UNAVAILABLE: Diagnostic = Diagnostic("unsupported_cloud_feature");
const TEXT: &str = "Local fixture";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Service {
    Bedrock,
    Azure,
    Vertex,
    Workers,
    Cohere,
    Mistral,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    key_id: u64,
    tenant: String,
    region: String,
    deployment: String,
    location: String,
    gateway: String,
    tier: String,
    ttl_ms: u64,
    services: BTreeSet<Service>,
}
struct Tenant {
    profile: Profile,
    until: u64,
    calls: BTreeMap<String, String>,
    jobs: BTreeMap<String, bedrock::Job>,
    cache: BTreeSet<[u8; 32]>,
}
#[derive(Default)]
pub(super) struct Hub {
    revision: u64,
    next: u64,
    tenants: BTreeMap<u64, Tenant>,
    disabled: BTreeSet<Service>,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Bind {
        expected: u64,
        profile: Profile,
    },
    Drop {
        expected: u64,
        key_id: u64,
    },
    Switch {
        expected: u64,
        service: Service,
        disabled: bool,
    },
}
fn safe(s: &str) -> bool {
    name(s) && !mock_core::pack::sensitive(s)
}
fn problem(e: Diagnostic) -> Reply {
    error(
        match e {
            STALE => 409,
            DENIED => 403,
            HIDDEN => 404,
            LIMIT => 429,
            UNAVAILABLE => 501,
            _ => 400,
        },
        e.0,
    )
}
impl Hub {
    fn view(&self) -> Value {
        let scopes=self.tenants.values().map(|t|json!({"profile":t.profile,"expires_ms":t.until,"pending_tools":t.calls.len(),"jobs":t.jobs.len(),"cached":t.cache.len()})).collect::<Vec<_>>();
        json!({"revision":self.revision,"scopes":scopes,"disabled":self.disabled})
    }
    fn change(&mut self, s: &State, c: Change) -> Result<Value> {
        match c {
            Change::Bind {
                expected,
                profile: p,
            } if expected == self.revision => {
                if !["us-east-1", "eu-west-1", "ap-south-1"].contains(&p.region.as_str())
                    || !["default", "priority", "flex"].contains(&p.tier.as_str())
                    || ![&p.tenant, &p.deployment, &p.location, &p.gateway]
                        .into_iter()
                        .all(|x| safe(x))
                    || !(1..=86400000).contains(&p.ttl_ms)
                    || p.services.is_empty()
                {
                    return Err(BAD);
                }
                let key = s.keys.lock().unwrap().by_id(p.key_id).ok_or(DENIED)?;
                if key.provider.is_some()
                    || key.scopes != Some([Scope::Cloud].into())
                    || key.models.is_some()
                    || key.hints.account.as_deref() != Some(&p.tenant)
                {
                    return Err(DENIED);
                }
                if self.tenants.len() >= 32 && !self.tenants.contains_key(&p.key_id) {
                    return Err(LIMIT);
                }
                self.tenants.insert(
                    p.key_id,
                    Tenant {
                        until: s.clock.now() + p.ttl_ms,
                        profile: p,
                        calls: BTreeMap::new(),
                        jobs: BTreeMap::new(),
                        cache: BTreeSet::new(),
                    },
                );
            }
            Change::Drop { expected, key_id } if expected == self.revision => {
                self.tenants.remove(&key_id).ok_or(HIDDEN)?;
            }
            Change::Switch {
                expected,
                service,
                disabled,
            } if expected == self.revision => {
                if disabled {
                    self.disabled.insert(service);
                } else {
                    self.disabled.remove(&service);
                }
            }
            _ => return Err(STALE),
        }
        self.revision += 1;
        Ok(self.view())
    }
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    let mut hub = s.cloud.lock().unwrap();
    if method == "GET" {
        return json_reply(200, hub.view());
    }
    parse(body, Format::Json)
        .and_then(|c| hub.change(s, c))
        .map_or_else(problem, |v| json_reply(200, v))
}
fn bytes(mime: &'static str, data: Vec<u8>) -> Reply {
    Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(full(Bytes::from(data)))
        .expect("static headers")
}
fn sse(rows: Vec<Value>, named: bool, done: bool) -> Reply {
    use std::fmt::Write;
    let mut output = String::new();
    for row in rows {
        if named {
            writeln!(
                output,
                "event: {}",
                row["type"].as_str().unwrap_or("message")
            )
            .unwrap()
        }
        writeln!(output, "data: {row}\n").unwrap()
    }
    if done {
        output.push_str("data: [DONE]\n\n")
    }
    bytes("text/event-stream", output.into_bytes())
}
fn fields(v: &Value, names: &[&str]) -> Result<()> {
    if !v
        .as_object()
        .is_some_and(|m| m.keys().all(|k| names.contains(&k.as_str())))
    {
        return Err(BAD);
    }
    Ok(())
}
fn string(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096)
        .ok_or(BAD)
}
fn one<'a>(p: &'a Parts, k: &str) -> Result<Option<&'a str>> {
    if p.headers.get_all(k).iter().count() > 1 {
        return Err(BAD);
    }
    p.headers
        .get(k)
        .map(|v| v.to_str().map_err(|_| BAD))
        .transpose()
}
fn streaming(v: &Value) -> Result<bool> {
    v.get("stream")
        .map(|b| b.as_bool().ok_or(BAD))
        .unwrap_or(Ok(false))
}
struct Request<'a> {
    head: &'a Parts,
    path: &'a str,
    body: Value,
    now: u64,
    seq: u64,
}
pub(super) fn dispatch(s: &State, g: &Grant, head: &Parts, data: &[u8]) -> Reply {
    let path = head.uri.path().strip_prefix("/cloud/").unwrap_or("");
    let Some((family, path)) = path.split_once('/') else {
        return problem(HIDDEN);
    };
    let service = match family {
        "bedrock" => Service::Bedrock,
        "azure" => Service::Azure,
        "vertex" => Service::Vertex,
        "workers" => Service::Workers,
        "cohere" => Service::Cohere,
        "mistral" => Service::Mistral,
        _ => return problem(HIDDEN),
    };
    let mut hub = s.cloud.lock().unwrap();
    if hub.disabled.contains(&service) {
        return problem(HIDDEN);
    }
    hub.next += 1;
    let seq = hub.next;
    let Some(tenant) = hub.tenants.get_mut(&g.id) else {
        return problem(DENIED);
    };
    let now = s.clock.now();
    if tenant.until <= now || !tenant.profile.services.contains(&service) {
        return problem(DENIED);
    }
    if (!matches!(service, Service::Azure | Service::Vertex) && head.uri.query().is_some())
        || data.len() > 65536
    {
        return problem(BAD);
    }
    if head.method != "POST" && !(service == Service::Bedrock && head.method == "GET") {
        return problem(HIDDEN);
    }
    let body = if data.is_empty() {
        Value::Null
    } else {
        match decode(data, Format::Json) {
            Ok(v) => v,
            Err(_) => return problem(BAD),
        }
    };
    let req = Request {
        head,
        path,
        body,
        now,
        seq,
    };
    match service {
        Service::Bedrock => bedrock::serve(tenant, req),
        _ => specialized::serve(tenant, service, req),
    }
    .unwrap_or_else(problem)
}
