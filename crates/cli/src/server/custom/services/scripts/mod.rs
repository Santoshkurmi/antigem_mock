//! Reviewed, session-local ECMAScript capabilities. Project data carries no
//! approval and no host functions are registered with the JavaScript engine.
use super::super::Framing;
use super::*;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
mod control;
#[cfg(all(feature = "scripting", target_os = "linux", target_arch = "x86_64"))]
mod engine;
pub(in crate::server) use control::{Desk, manage};
pub const AVAILABLE: bool = cfg!(all(
    feature = "scripting",
    target_os = "linux",
    target_arch = "x86_64"
));
const VERSION: &str = "antigem.javascript/v1";
const RUNTIME: &str = "QuickJS-NG 0.18.0 / rquickjs 0.15.0";
const BAD: Diagnostic = Diagnostic("script_invalid");
const STALE: Diagnostic = Diagnostic("script_revision");
const ACCESS: Diagnostic = Diagnostic("script_permission");
const DISABLED: Diagnostic = Diagnostic("script_disabled");
const FAILED: Diagnostic = Diagnostic("script_failed");
const BUDGET: Diagnostic = Diagnostic("script_budget");
const CANCEL: Diagnostic = Diagnostic("script_cancelled");
#[cfg(all(feature = "scripting", target_os = "linux", target_arch = "x86_64"))]
const ISOLATION: Diagnostic = Diagnostic("script_isolation");
pub fn worker() -> Result<()> {
    #[cfg(all(feature = "scripting", target_os = "linux", target_arch = "x86_64"))]
    {
        engine::worker()
    }
    #[cfg(not(all(feature = "scripting", target_os = "linux", target_arch = "x86_64")))]
    {
        Err(DISABLED)
    }
}
fn evaluate(input: &Value, cancel: &AtomicBool) -> Result<Value> {
    #[cfg(all(feature = "scripting", target_os = "linux", target_arch = "x86_64"))]
    {
        engine::run(input, cancel)
    }
    #[cfg(not(all(feature = "scripting", target_os = "linux", target_arch = "x86_64")))]
    {
        let _ = (input, cancel);
        Err(DISABLED)
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Projection {
    pub table: String,
    pub id: String,
    pub fields: BTreeSet<String>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    schema: String,
    id: String,
    service: String,
    target: String,
    hook: String,
    source: String,
    #[serde(default)]
    access: BTreeSet<String>,
    #[serde(default)]
    seed: u32,
    #[serde(default)]
    variables: BTreeSet<String>,
    #[serde(default)]
    events: BTreeSet<String>,
    #[serde(default)]
    pub reads: Vec<Projection>,
}
fn private(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    [
        "authorization",
        "cookie",
        "key_id",
        "api_key",
        "api-key",
        "token",
        "password",
        "secret",
        "credential",
        "signature",
        "private_key",
    ]
    .iter()
    .any(|k| s.contains(k))
}
pub(super) fn permitted(s: &str) -> bool {
    safe(s) && !private(s) && !matches!(s, "__proto__" | "prototype" | "constructor")
}
pub(super) fn screen(v: &Value) -> Result<()> {
    match v {
        Value::String(s) if mock_core::pack::sensitive(s) || s.len() > 8192 => Err(ACCESS),
        Value::Object(map) => {
            for (k, v) in map {
                if !permitted(k) {
                    return Err(ACCESS);
                }
                screen(v)?
            }
            Ok(())
        }
        Value::Array(items) => {
            for v in items {
                screen(v)?
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
fn masked(v: &Value, depth: u8) -> Value {
    if depth > 8 {
        return json!("[nested]");
    }
    match v {
        Value::String(s) if mock_core::pack::sensitive(s) || s.len() > 8192 => json!("[masked]"),
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(k, _)| permitted(k))
                .map(|(k, v)| (k.clone(), masked(v, depth + 1)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .take(128)
                .map(|x| masked(x, depth + 1))
                .collect(),
        ),
        _ => v.clone(),
    }
}
impl Spec {
    fn check(&self, plan: &Plan) -> Result<()> {
        if self.schema != VERSION
            || !permitted(&self.id)
            || !safe(&self.service)
            || self.target.len() > 129
            || self.source.trim().is_empty()
            || self.source.len() > 8192
            || self.source.lines().count() > 200
            || self.source.contains('\0')
            || self.events.len() > 8
            || self.variables.len() > 16
            || self.reads.len() > 8
            || self
                .events
                .iter()
                .chain(&self.variables)
                .any(|v| !permitted(v))
        {
            return Err(BAD);
        }
        if self.access.iter().any(|s| {
            !matches!(
                s.as_str(),
                "value"
                    | "request"
                    | "response"
                    | "event"
                    | "clock"
                    | "random"
                    | "debug"
                    | "assert"
            )
        }) || !self.events.is_empty() && self.hook != "workflow"
            || !self.reads.is_empty() && self.hook != "workflow"
            || !self.variables.is_empty()
                && !matches!(self.hook.as_str(), "pre_request" | "post_response")
        {
            return Err(ACCESS);
        }
        // Lint common unsupported APIs for a clear diagnostic. The worker's
        // capabilities and operating-system limits enforce the actual boundary.
        if self
            .source
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
            .any(|w| {
                matches!(
                    w,
                    "import"
                        | "require"
                        | "process"
                        | "globalThis"
                        | "WebAssembly"
                        | "Deno"
                        | "fetch"
                        | "eval"
                        | "Function"
                        | "AsyncFunction"
                        | "constructor"
                        | "__proto__"
                        | "Promise"
                        | "Date"
                        | "setTimeout"
                        | "setInterval"
                        | "async"
                        | "await"
                        | "WebSocket"
                        | "Worker"
                        | "XMLHttpRequest"
                        | "Bun"
                        | "performance"
                        | "pm"
                )
            })
        {
            return Err(ACCESS);
        }
        if self.source.lines().any(|line| {
            mock_core::pack::sensitive(line.trim_start_matches('/'))
                || crate::server::client::credentials_in(line)
        }) {
            return Err(ACCESS);
        }
        let service = plan.lookup(&self.service).ok_or(BAD)?;
        let valid = match self.hook.as_str() {
            "mapping" | "validation" | "response" => {
                matches!(service,Service::Http{document,uploads,behaviors,..}
                if document.routes.iter().any(|r|r.id==self.target&&r.response.framing==Framing::Json&&r.extension.is_none())&&
                    !uploads.contains_key(&self.target)&&!behaviors.contains_key(&self.target))
            }
            "workflow" => {
                let model = plan.models.get(&self.service).ok_or(BAD)?;
                for projection in &self.reads {
                    if !safe(&projection.table)
                        || !safe(&projection.id)
                        || projection.fields.is_empty()
                        || projection.fields.len() > 16
                        || projection.fields.iter().any(|k| !permitted(k))
                    {
                        return Err(ACCESS);
                    }
                    model.check_projection(projection)?
                }
                model
                    .program
                    .as_ref()
                    .is_some_and(|p| p.hookable(&self.target, &self.reads, !self.events.is_empty()))
            }
            "pre_request" | "post_response" => {
                matches!(service, Service::Http { .. })
                    && self
                        .target
                        .split_once('.')
                        .is_some_and(|(c, step)| safe(c) && safe(step))
            }
            #[cfg(feature = "realtime")]
            "socket" => plan
                .socket_profiles
                .get(&self.service)
                .is_some_and(|profile| profile.has_event(&self.target)),
            _ => false,
        };
        if !valid {
            return Err(BAD);
        }
        Ok(())
    }
    fn key(&self) -> String {
        slot(&self.hook, &self.service, &self.target)
    }
}
fn slot(hook: &str, service: &str, target: &str) -> String {
    format!("{service}/{hook}/{target}")
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, default)]
pub(in crate::server) struct Input {
    pub request: Value,
    pub response: Value,
    pub value: Value,
    pub event: Value,
    pub now_ms: u64,
    pub variables: BTreeMap<String, String>,
    pub rows: Vec<Value>,
}
#[derive(Deserialize, Default, Serialize)]
#[serde(deny_unknown_fields, default)]
pub(in crate::server) struct Output {
    pub value: Value,
    pub assertions: Vec<Value>,
    pub events: Vec<Value>,
    pub variables: BTreeMap<String, String>,
    pub checkpoints: Vec<String>,
    pub paused: Option<Value>,
}
impl Output {
    pub fn passed(&self) -> bool {
        self.assertions.iter().all(|v| v["passed"] == true)
    }
}
pub(in crate::server) struct Approved {
    pub(super) spec: Spec,
    digest: String,
    revoked: AtomicBool,
}
impl Approved {
    fn run(
        &self,
        mut input: Input,
        breakpoint: Option<&str>,
        cancel: &AtomicBool,
    ) -> Result<Output> {
        if self.revoked.load(Ordering::Acquire) {
            return Err(STALE);
        }
        let spec = &self.spec;
        input.variables.retain(|k, _| spec.variables.contains(k));
        let mut rows = vec![];
        for rule in &spec.reads {
            let row = input
                .rows
                .iter()
                .find(|v| v["table"] == rule.table && v["id"] == rule.id)
                .ok_or(ACCESS)?;
            let mut data = json!({});
            for field in &rule.fields {
                data[field] = row["data"].get(field).ok_or(ACCESS)?.clone()
            }
            rows.push(json!({"table":rule.table,"id":rule.id,"data":data}))
        }
        input.rows = rows;
        let mut context = json!(input);
        for key in ["value", "request", "response", "event"] {
            if !spec.access.contains(key) {
                context[key] = Value::Null
            }
        }
        if !spec.access.contains("clock") {
            context["now_ms"] = json!(0)
        }
        let packet =
            json!({"spec":spec,"context":masked(&context,0),"breakpoint":breakpoint,"lint":false});
        let wire = evaluate(&packet, cancel)?;
        if self.revoked.load(Ordering::Acquire) {
            return Err(STALE);
        }
        if cancel.load(Ordering::Acquire) {
            return Err(CANCEL);
        }
        let out: Output = serde_json::from_value(wire).map_err(|_| FAILED)?;
        if out.assertions.len() > 16
            || out.events.len() > 8
            || out.checkpoints.len() > 16
            || out.variables.len() > 16
            || !out.assertions.is_empty() && !spec.access.contains("assert")
            || out.checkpoints.iter().any(|name| !permitted(name))
            || out
                .variables
                .iter()
                .any(|(k, v)| !spec.variables.contains(k) || v.len() > 1024 || v.contains("{{"))
            || out
                .assertions
                .iter()
                .any(|v| !v["name"].as_str().is_some_and(permitted) || !v["passed"].is_boolean())
            || out.events.iter().any(|v| {
                !v["name"].as_str().is_some_and(|n| spec.events.contains(n))
                    || !v["data"].is_object()
            })
        {
            return Err(ACCESS);
        }
        if out.paused.is_some() && breakpoint.is_none() {
            return Err(FAILED);
        }
        screen(&json!(out))?;
        Ok(out)
    }
    pub(in crate::server) fn observe(&self, input: Input) -> Result<Output> {
        self.run(input, None, &self.revoked)
    }
    pub(in crate::server) fn live(&self, input: Input) -> Result<Output> {
        let out = self.observe(input)?;
        if !out.passed() {
            return Err(Diagnostic("script_assertion"));
        }
        Ok(out)
    }
}
#[derive(Default)]
struct Installed {
    generation: u64,
    items: BTreeMap<String, Arc<Approved>>,
}
#[derive(Default, Clone)]
pub(in crate::server) struct Hooks(Arc<Mutex<Installed>>);
impl Hooks {
    pub fn get(&self, hook: &str, service: &str, target: &str) -> Option<Arc<Approved>> {
        self.0
            .lock()
            .unwrap()
            .items
            .get(&slot(hook, service, target))
            .cloned()
    }
    pub fn generation(&self) -> u64 {
        self.0.lock().unwrap().generation
    }
    pub(super) fn revoke(&self, id: Option<&str>) -> bool {
        let mut active = self.0.lock().unwrap();
        let n = active.items.len();
        active.items.retain(|_, v| {
            let remove = id.is_none_or(|id| id == v.spec.id);
            if remove {
                v.revoked.store(true, Ordering::Release)
            }
            !remove
        });
        if active.items.len() != n {
            active.generation += 1;
            true
        } else {
            false
        }
    }
    pub(super) fn http(
        &self,
        service: &str,
        decision: &mut Decision,
        head: &Parts,
        raw: &[u8],
    ) -> Result<bool> {
        let mut changed = false;
        for phase in ["validation", "mapping", "response"] {
            let Some(rule) = self.get(phase, service, &decision.route.id) else {
                continue;
            };
            let fields = decision
                .fields
                .iter()
                .filter(|(k, _)| {
                    decision.origins.get(*k).is_some_and(|origin| {
                        matches!(
                            origin["origin"].as_str(),
                            Some("body" | "path" | "query" | "filter" | "form" | "text")
                        )
                    })
                })
                .collect::<BTreeMap<_, _>>();
            let input = if !raw.is_empty()
                && head
                    .headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| {
                        v.split(';')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .eq_ignore_ascii_case("application/json")
                    }) {
                decode(raw, Format::Json).map_err(|_| BAD)?
            } else {
                Value::Null
            };
            let v = decode(&decision.payload, Format::Json).map_err(|_| BAD)?;
            let out = rule.live(Input {
                request: json!({"method":head.method.as_str(),"fields":fields,"body":input}),
                response: json!({"status":decision.status,"body":v}),
                value: v,
                ..Default::default()
            })?;
            if phase == "validation" {
                if out.value != true {
                    return Err(Diagnostic("script_validation"));
                }
            } else {
                decision.payload = out.value.to_string().into_bytes();
                changed = true
            }
        }
        Ok(changed)
    }
}
