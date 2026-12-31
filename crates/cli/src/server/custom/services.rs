//! Opt-in service projects. The fixture MCP peer never receives this authority.
pub mod files;
use super::*;
use hyper::Uri;
use std::collections::VecDeque;

const UNSUPPORTED: Diagnostic = Diagnostic("service_unavailable");
const STALE_PROJECT: Diagnostic = Diagnostic("service_revision");
const INVALID: Diagnostic = Diagnostic("invalid_service");
const MISS: Diagnostic = Diagnostic("unknown_route");
const PREFIX: &str = "/services/v1/";
const PROJECT_BYTES: usize = 262_144;
const MAX_RUNS: usize = 256;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    schema: String,
    id: String,
    services: Vec<Service>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Service {
    Ai {
        id: String,
    },
    Http {
        id: String,
        document: Document,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        conditions: BTreeMap<String, Condition>,
    },
    Socket {
        id: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    field: String,
    equals: Value,
}

impl Service {
    fn id(&self) -> &str {
        match self {
            Self::Ai { id } | Self::Http { id, .. } | Self::Socket { id } => id,
        }
    }
}

struct Plan {
    source: Project,
    ai: bool,
    by_id: BTreeMap<String, usize>,
}

impl Plan {
    fn compile(source: Project) -> Result<Self> {
        if source.schema != "antigem.services/v1" || !safe(&source.id) || source.services.is_empty()
        {
            return Err(INVALID);
        }
        if source.services.len() > 16 || json!(source).to_string().len() > PROJECT_BYTES {
            return Err(LIMIT);
        }
        let mut by_id = BTreeMap::new();
        let mut ai = false;
        for (index, service) in source.services.iter().enumerate() {
            let id = service.id();
            if !safe(id) || by_id.insert(id.to_owned(), index).is_some() {
                return Err(COLLISION);
            }
            match service {
                Service::Ai { .. } if ai => return Err(COLLISION),
                Service::Ai { .. } => ai = true,
                Service::Socket { .. } => return Err(UNSUPPORTED),
                Service::Http {
                    document,
                    conditions,
                    ..
                } => {
                    document.validate()?;
                    if document
                        .routes
                        .iter()
                        .any(|r| r.rule.is_some() || r.extension.is_some())
                    {
                        return Err(UNSUPPORTED);
                    }
                    for (route, condition) in conditions {
                        let record = document
                            .routes
                            .iter()
                            .find(|r| &r.id == route)
                            .ok_or(INVALID)?;
                        let value = &condition.equals;
                        if !record.extract.contains_key(&condition.field)
                            || !(value.is_number() || value.is_boolean() || value.is_string())
                            || value.to_string().len() > 4096
                            || mock_core::pack::sensitive(&value.to_string())
                        {
                            return Err(INVALID);
                        }
                    }
                }
            }
        }
        Ok(Self { source, ai, by_id })
    }

    fn diff(&self, prior: Option<&Self>) -> Value {
        let mut added = vec![];
        let mut changed = vec![];
        let mut removed = vec![];
        for item in &self.source.services {
            let id = item.id();
            match prior.and_then(|old| old.lookup(id)) {
                None => added.push(id),
                Some(other) if json!(item) != json!(other) => changed.push(id),
                _ => (),
            }
        }
        if let Some(old) = prior {
            for key in old.by_id.keys() {
                if !self.by_id.contains_key(key) {
                    removed.push(key)
                }
            }
        }
        json!({"added":added,"changed":changed,"removed":removed})
    }

    fn lint(&self) -> Vec<Value> {
        let mut notices = vec![];
        for service in &self.source.services {
            if let Service::Http { id, document, .. } = service
                && document.routes.is_empty()
            {
                notices.push(json!({"service":id,"code":"empty_routes"}));
            }
        }
        notices
    }

    fn lookup(&self, id: &str) -> Option<&Service> {
        self.by_id
            .get(id)
            .map(|&index| &self.source.services[index])
    }

    fn evaluate(
        &self,
        method: &str,
        uri: &Uri,
        account: &str,
        body: &[u8],
    ) -> Result<Decision<'_>> {
        let (id, tail) = uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|v| v.split_once('/'))
            .ok_or(MISS)?;
        let Some(Service::Http {
            document,
            conditions,
            ..
        }) = self.lookup(id)
        else {
            return Err(MISS);
        };
        let path = format!("/{tail}");
        let segments = parts(&path)?;
        if !segments.iter().all(|s| safe(s)) {
            return Err(BAD);
        }
        for route in &document.routes {
            if method != route.method {
                continue;
            }
            let pattern = parts(&route.path)?;
            if pattern.len() != segments.len() {
                continue;
            }
            let mut params = BTreeMap::new();
            if !pattern.iter().zip(&segments).all(|(a, b)| match param(a) {
                Some(key) => {
                    params.insert(key, *b);
                    true
                }
                None => a == b,
            }) {
                continue;
            }
            if account != route.auth {
                return Err(SCOPE);
            }
            let mut vars = route.bindings(uri.query(), body, &params)?;
            let condition = conditions.get(&route.id);
            if condition.is_some_and(|c| vars.get(&c.field) != Some(&c.equals)) {
                return Err(MISS);
            }
            let (mime, payload) = route.response.encode(&mut vars)?;
            return Ok(Decision {
                route,
                mime,
                payload,
                conditional: condition.is_some(),
            });
        }
        Err(MISS)
    }
}

struct Decision<'a> {
    route: &'a Route,
    mime: &'static str,
    payload: Vec<u8>,
    conditional: bool,
}
impl Decision<'_> {
    fn record(&self) -> Value {
        json!({"route":self.route.id,"status":self.route.response.status,"media":self.mime,
            "bytes":self.payload.len(),"conditional":self.conditional})
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    method: String,
    target: String,
    account: String,
    body: Option<Value>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Status {},
    Import {
        id: String,
        service: String,
        document: Document,
    },
    Preview {
        expected: u64,
        project: Project,
        sample: Option<Sample>,
    },
    Activate {
        expected: u64,
        project: Project,
        reviewed: String,
    },
    Drain {
        expected: u64,
    },
    Restore {
        expected: u64,
    },
}

/// A bounded host-side registry. Callers must authenticate the operator first.
/// Passing a draft never installs it. Revisions are monotonic within one instance.
#[derive(Default)]
pub struct Registry {
    revision: u64,
    active: Option<Plan>,
    previous: Option<Option<Plan>>,
    runs: BTreeMap<(u64, String), u64>,
    decisions: VecDeque<Value>,
}

impl Registry {
    /// Execute a single strict JSON management request without opening a socket.
    pub fn execute(&mut self, bytes: &[u8]) -> Result<Value> {
        let operation: Operation = parse(bytes, Format::Json)?;
        match operation {
            Operation::Status {} => (),
            Operation::Import {
                id,
                service,
                document,
            } => {
                document.validate()?;
                if !safe(&id) || !safe(&service) {
                    return Err(INVALID);
                }
                let losses=document.routes.iter().filter(|r|r.rule.is_some()||r.extension.is_some())
                    .map(|r|json!({"route":r.id,"rule":r.rule.is_some(),"extension":r.extension.is_some()})).collect::<Vec<_>>();
                let source = Project {
                    schema: "antigem.services/v1".into(),
                    id,
                    services: vec![Service::Http {
                        id: service,
                        document,
                        conditions: BTreeMap::new(),
                    }],
                };
                return Ok(
                    json!({"project":source,"losses":losses,"activatable":losses.is_empty()}),
                );
            }
            Operation::Preview {
                expected,
                project,
                sample,
            } if expected == self.revision => {
                let plan = Plan::compile(project)?;
                let mut result = json!({"review":review(expected,&plan),"revision":expected,
                    "project":plan.source,"diff":plan.diff(self.active.as_ref()),"lint":plan.lint()});
                if let Some(sample) = sample {
                    if sample.target.len() > 8192
                        || !sample.target.starts_with('/')
                        || sample.target.contains('#')
                        || !safe(&sample.account)
                        || !matches!(
                            sample.method.as_str(),
                            "POST" | "GET" | "PATCH" | "PUT" | "DELETE"
                        )
                    {
                        return Err(INVALID);
                    }
                    let uri = sample.target.parse::<Uri>().map_err(|_| INVALID)?;
                    let body = match sample.body {
                        Some(value)
                            if matches!(sample.method.as_str(), "POST" | "PUT" | "PATCH") =>
                        {
                            value.to_string().into_bytes()
                        }
                        Some(_) => return Err(INVALID),
                        None => Vec::new(),
                    };
                    let decision = plan.evaluate(&sample.method, &uri, &sample.account, &body)?;
                    result["decision"] = decision.record();
                    result["response"] = json!({"headers":decision.route.response.headers,
                        "base64":STANDARD.encode(&decision.payload)});
                }
                return Ok(result);
            }
            Operation::Activate {
                expected,
                project,
                reviewed,
            } if expected == self.revision => {
                let plan = Plan::compile(project)?;
                if review(expected, &plan) != reviewed {
                    return Err(REVIEW);
                }
                if self
                    .active
                    .as_ref()
                    .is_some_and(|active| active.source.id != plan.source.id)
                {
                    return Err(STALE_PROJECT);
                }
                self.previous = Some(self.active.replace(plan));
                self.revision += 1;
            }
            Operation::Drain { expected } if expected == self.revision && self.active.is_some() => {
                self.previous = Some(self.active.take());
                self.runs.clear();
                self.revision += 1;
            }
            Operation::Restore { expected } if expected == self.revision => {
                self.active = self.previous.take().ok_or(STALE_PROJECT)?;
                self.revision += 1;
            }
            _ => return Err(STALE_PROJECT),
        }
        Ok(self.view())
    }

    fn view(&self) -> Value {
        json!({"revision":self.revision,"active":self.active.as_ref().map(|p|&p.source),
        "restore":self.previous.is_some(),"runs":self.runs.len(),"decisions":self.decisions,
        "features":["http","ai"],"limits":{"project_bytes":PROJECT_BYTES,"services":16,"runs":MAX_RUNS}})
    }

    fn dispatch(&mut self, g: &Grant, parts: &Parts, bytes: &[u8]) -> Result<Reply> {
        if g.scopes != Some([Scope::Service].into()) || g.provider.is_some() || g.models.is_some() {
            return Err(SCOPE);
        }
        let plan = self.active.as_ref().ok_or(MISS)?;
        let run = g.hints.run.as_ref().map(|run| (g.id, run.clone()));
        if g.expected.is_some_and(|v| v != self.revision)
            || run
                .as_ref()
                .and_then(|k| self.runs.get(k))
                .is_some_and(|&v| v != self.revision)
        {
            return Err(STALE_PROJECT);
        }
        let decision = plan.evaluate(
            parts.method.as_str(),
            &parts.uri,
            g.hints.account.as_deref().ok_or(SCOPE)?,
            bytes,
        )?;
        if let Some(run) = run {
            if self.runs.len() >= MAX_RUNS && !self.runs.contains_key(&run) {
                return Err(LIMIT);
            }
            self.runs.insert(run, self.revision);
        }
        let mut record = decision.record();
        record["revision"] = json!(self.revision);
        if self.decisions.len() >= 32 {
            self.decisions.pop_front();
        }
        self.decisions.push_back(record);
        let mut reply = decision
            .route
            .response
            .reply(decision.mime, decision.payload)?;
        reply
            .headers_mut()
            .insert("x-service-revision", self.revision.into());
        Ok(reply)
    }
}

fn review(expected: u64, plan: &Plan) -> String {
    hash(
        json!(["antigem.services/v1", expected, plan.source])
            .to_string()
            .as_bytes(),
    )
}

pub(in crate::server) fn control(s: &State, method: &str, bytes: &[u8]) -> Reply {
    let Some(book) = &s.services else {
        return error(404, "unknown_route");
    };
    let mut book = book.lock().unwrap();
    if method == "GET" {
        return json_reply(200, book.view());
    }
    book.execute(bytes)
        .map_or_else(failure, |result| json_reply(200, result))
}

fn failure(d: Diagnostic) -> Reply {
    if d == STALE_PROJECT {
        error(409, d.0)
    } else {
        fail(d)
    }
}

pub(in crate::server) fn allows(s: &State, path: &str) -> bool {
    if let Some(book) = &s.services {
        return path == "/health"
            || path.starts_with(PREFIX)
            || (super::super::auth::Provider::from_path(path).is_some()
                && book.lock().unwrap().active.as_ref().is_some_and(|p| p.ai));
    }
    !path.starts_with(PREFIX)
}

pub(in crate::server) fn dispatch(s: &State, g: &Grant, head: &Parts, bytes: &[u8]) -> Reply {
    let Some(book) = &s.services else {
        return error(404, "unknown_route");
    };
    book.lock()
        .unwrap()
        .dispatch(g, head, bytes)
        .unwrap_or_else(failure)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Value {
        serde_json::from_slice(include_bytes!("../../../../../examples/services.json")).unwrap()
    }
    fn run(book: &mut Registry, command: Value) -> Result<Value> {
        book.execute(command.to_string().as_bytes())
    }

    #[test]
    fn dry_run_has_no_side_effects() {
        let mut book = Registry::default();
        let sample = json!({"method":"GET","target":"/services/v1/inventory/items/7?region=north","account":"default"});
        let mut request =
            json!({"action":"preview","expected":0,"project":project(),"sample":sample});
        let a = run(&mut book, request.clone()).unwrap();
        assert_eq!(a["decision"]["status"], 200);
        assert_eq!(a["decision"]["conditional"], true);
        assert_eq!(a, run(&mut book, request.clone()).unwrap());
        request["sample"]["account"] = json!("other");
        assert_eq!(run(&mut book, request), Err(SCOPE));
        assert!(book.active.is_none() && book.decisions.is_empty() && book.runs.is_empty());
        assert_eq!(book.revision, 0);
    }

    #[test]
    fn limits_and_missing_adapter() {
        let mut book = Registry::default();
        let mut source = project();
        let mut entries = vec![];
        for i in 0..17 {
            let mut entry = project()["services"][0].take();
            entry["id"] = json!(format!("shop{i}"));
            entries.push(entry);
            source["services"] = json!(entries);
            let result = run(
                &mut book,
                json!({"action":"preview","expected":0,"project":source}),
            );
            if i == 16 {
                assert_eq!(result, Err(LIMIT))
            } else {
                assert!(result.is_ok())
            }
        }
        source["services"] = json!([{"id":"future","kind":"socket"}]);
        assert_eq!(
            run(
                &mut book,
                json!({"action":"preview","expected":0,"project":source})
            ),
            Err(UNSUPPORTED)
        );
        assert!(
            book.execute(br#"{"action":"status","action":"drain"}"#)
                .is_err()
        );
    }
}
