//! Opt-in service projects. The fixture MCP peer never receives this authority.
pub(in crate::server) mod behavior;
pub(in crate::server) mod client_runs;
mod contracts;
mod data;
pub(in crate::server) use data::scheduler;
pub mod actions;
#[cfg(feature = "realtime")]
pub(in crate::server) mod compat;
#[cfg(feature = "realtime")]
pub(in crate::server) mod documents;
pub mod files;
pub(in crate::server) mod git;
#[cfg(feature = "realtime")]
pub(in crate::server) mod graphql;
#[cfg(feature = "realtime")]
pub(in crate::server) mod grpc;
mod handoff;
mod http;
pub(in crate::server) mod identity;
#[cfg(feature = "realtime")]
pub(in crate::server) mod journey;
#[cfg(feature = "realtime")]
pub(in crate::server) mod mqtt;
pub mod operators;
#[cfg(feature = "realtime")]
pub(in crate::server) mod peers;
mod reference;
pub mod scripts;
#[cfg(feature = "realtime")]
pub(in crate::server) mod socket;
#[cfg(feature = "realtime")]
pub(in crate::server) mod socketio;
mod starters;
pub(in crate::server) mod traces;
pub(in crate::server) mod uploads;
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
    Journey {
        id: String,
        config: Value,
    },
    Http {
        id: String,
        document: Document,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity: Option<Box<identity::Policy>>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        uploads: BTreeMap<String, uploads::Policy>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        contracts: BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        behaviors: BTreeMap<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        database: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workflows: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scheduler: Option<Box<Value>>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        conditions: BTreeMap<String, Condition>,
    },
    Mqtt {
        id: String,
        config: Value,
    },
    Graphql {
        id: String,
        config: Value,
    },
    Grpc {
        id: String,
        config: Value,
    },
    Documents {
        id: String,
        config: Value,
    },
    Compat {
        id: String,
        config: Value,
    },
    Peer {
        id: String,
        config: Value,
    },
    SocketIo {
        id: String,
        config: Value,
    },
    Socket {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        config: Option<Value>,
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
            Self::Ai { id }
            | Self::Journey { id, .. }
            | Self::Http { id, .. }
            | Self::Mqtt { id, .. }
            | Self::Graphql { id, .. }
            | Self::Grpc { id, .. }
            | Self::Documents { id, .. }
            | Self::Compat { id, .. }
            | Self::Peer { id, .. }
            | Self::SocketIo { id, .. }
            | Self::Socket { id, .. } => id,
        }
    }
}

struct Execution<'a> {
    session: behavior::Session<'a>,
    principal: Option<&'a identity::Principal>,
    store: Option<(&'a uploads::Store, &'a uploads::Owner)>,
}
struct Plan {
    source: Project,
    hooks: scripts::Hooks,
    ai: bool,
    by_id: BTreeMap<String, usize>,
    routers: BTreeMap<String, http::Router>,
    models: BTreeMap<String, data::Model>,
    #[cfg(feature = "realtime")]
    socket_profiles: BTreeMap<String, Arc<socket::Profile>>,
    #[cfg(feature = "realtime")]
    mqtt_profiles: BTreeMap<String, Arc<mqtt::Profile>>,
    #[cfg(feature = "realtime")]
    graphql_profiles: BTreeMap<String, Arc<graphql::Profile>>,
    #[cfg(feature = "realtime")]
    grpc_profiles: BTreeMap<String, Arc<grpc::Profile>>,
    #[cfg(feature = "realtime")]
    documents_profiles: BTreeMap<String, Arc<documents::Profile>>,
    #[cfg(feature = "realtime")]
    compat_profiles: BTreeMap<String, Arc<compat::Profile>>,
    #[cfg(feature = "realtime")]
    peer_profiles: BTreeMap<String, Arc<peers::Profile>>,
    #[cfg(feature = "realtime")]
    io_profiles: BTreeMap<String, Arc<socketio::Profile>>,
    #[cfg(feature = "realtime")]
    link: Option<Arc<journey::Link>>,
}

#[cfg(feature = "realtime")]
fn authorize_service(g: &Grant, b: &Registry, denied: Diagnostic) -> Result<()> {
    if g.scopes != Some([Scope::Service].into())
        || g.provider.is_some()
        || g.models.is_some()
        || g.team_only.load(std::sync::atomic::Ordering::Acquire)
        || g.hints.account.is_none()
        || !b.journeys.can_read(g)
    {
        return Err(denied);
    }
    if g.expected.is_some_and(|n| n != b.revision)
        || g.hints
            .run
            .as_ref()
            .and_then(|r| b.runs.get(&(g.id, r.clone())))
            .is_some_and(|v| *v != b.revision)
    {
        return Err(STALE_PROJECT);
    }
    Ok(())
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
        let hooks = scripts::Hooks::default();
        let mut by_id = BTreeMap::new();
        let mut ai = false;
        #[cfg(feature = "realtime")]
        let mut link_spec = None;
        let mut routers = BTreeMap::new();
        let mut models = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut socket_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut mqtt_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut graphql_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut grpc_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut documents_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut compat_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut peer_profiles = BTreeMap::new();
        #[cfg(feature = "realtime")]
        let mut io_profiles = BTreeMap::new();
        for (index, service) in source.services.iter().enumerate() {
            let id = service.id();
            if !safe(id) || by_id.insert(id.to_owned(), index).is_some() {
                return Err(COLLISION);
            }
            match service {
                #[cfg(feature = "realtime")]
                Service::Journey { config, .. } => {
                    files::screen(config)?;
                    if link_spec.replace(config.clone()).is_some() {
                        return Err(COLLISION);
                    }
                }
                #[cfg(not(feature = "realtime"))]
                Service::Journey { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Mqtt { config, .. } => {
                    mqtt_profiles.insert(id.to_owned(), Arc::new(mqtt::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::Mqtt { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Graphql { config, .. } => {
                    graphql_profiles
                        .insert(id.to_owned(), Arc::new(graphql::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::Graphql { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Grpc { config, .. } => {
                    grpc_profiles.insert(id.to_owned(), Arc::new(grpc::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::Grpc { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Documents { config, .. } => {
                    documents_profiles.insert(
                        id.to_owned(),
                        Arc::new(documents::Profile::compile(config)?),
                    );
                }
                #[cfg(not(feature = "realtime"))]
                Service::Documents { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Compat { config, .. } => {
                    compat_profiles
                        .insert(id.to_owned(), Arc::new(compat::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::Compat { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::Peer { config, .. } => {
                    peer_profiles.insert(id.to_owned(), Arc::new(peers::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::Peer { .. } => return Err(UNSUPPORTED),
                #[cfg(feature = "realtime")]
                Service::SocketIo { config, .. } => {
                    io_profiles
                        .insert(id.to_owned(), Arc::new(socketio::Profile::compile(config)?));
                }
                #[cfg(not(feature = "realtime"))]
                Service::SocketIo { .. } => return Err(UNSUPPORTED),
                Service::Ai { .. } if ai => return Err(COLLISION),
                Service::Ai { .. } => ai = true,
                #[cfg(feature = "realtime")]
                Service::Socket {
                    config: Some(config),
                    ..
                } => {
                    socket_profiles.insert(
                        id.to_owned(),
                        Arc::new(socket::Profile::compile(config, hooks.clone())?),
                    );
                }
                Service::Socket { .. } => return Err(UNSUPPORTED),
                Service::Http {
                    document,
                    conditions,
                    identity,
                    uploads,
                    contracts,
                    behaviors,
                    database,
                    workflows,
                    scheduler,
                    ..
                } => {
                    if let Some(model) = database {
                        let mut model = data::Model::compile(model, document)?;
                        if let Some(graph) = workflows {
                            files::screen(graph)?;
                            let mut program = data::flow::Program::compile(graph, &model)?;
                            program.hooks = hooks.clone();
                            model.program = Some(Arc::new(program));
                        }
                        if let Some(profile) = scheduler {
                            if identity.is_some()
                                || document.routes.iter().any(|route| {
                                    route.path.starts_with("/_jobs/")
                                        || route.path.starts_with("/_callbacks/")
                                })
                            {
                                return Err(INVALID);
                            }
                            files::screen(profile)?;
                            model.scheduler = Some(Arc::new(scheduler::Rules::compile(
                                profile, &source.id, id,
                            )?))
                        }
                        models.insert(id.to_owned(), model);
                    } else if workflows.is_some() || scheduler.is_some() {
                        return Err(INVALID);
                    }
                    for (key, settings) in uploads {
                        if document.schema != "antigem.routes/v2"
                            || !document.routes.iter().any(|r| {
                                r.id == *key
                                    && matches!(r.method.as_str(), "POST" | "PUT" | "PATCH")
                            })
                        {
                            return Err(INVALID);
                        }
                        settings.validate()?;
                    }
                    if let Some(policy) = identity {
                        policy.validate(document)?;
                    }
                    if document.schema == "antigem.routes/v2" {
                        routers.insert(
                            id.to_owned(),
                            http::Router::compile(document, contracts, behaviors)?,
                        );
                    } else {
                        if !contracts.is_empty() || !behaviors.is_empty() {
                            return Err(INVALID);
                        }
                        document.validate()?;
                    }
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
        let plan = Self {
            source,
            hooks,
            ai,
            by_id,
            routers,
            models,
            #[cfg(feature = "realtime")]
            socket_profiles,
            #[cfg(feature = "realtime")]
            mqtt_profiles,
            #[cfg(feature = "realtime")]
            graphql_profiles,
            #[cfg(feature = "realtime")]
            grpc_profiles,
            #[cfg(feature = "realtime")]
            documents_profiles,
            #[cfg(feature = "realtime")]
            compat_profiles,
            #[cfg(feature = "realtime")]
            peer_profiles,
            #[cfg(feature = "realtime")]
            io_profiles,
            #[cfg(feature = "realtime")]
            link: None,
        };
        #[cfg(feature = "realtime")]
        let plan = {
            let mut plan = plan;
            for profile in plan.io_profiles.values() {
                profile.validate_links(&plan)?;
            }
            if let Some(spec) = link_spec {
                plan.link = Some(Arc::new(journey::Link::compile(&spec, &plan)?))
            }
            for profile in plan.graphql_profiles.values() {
                profile.validate_links(&plan)?;
            }
            plan
        };
        Ok(plan)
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
                && !self.models.contains_key(id)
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
        headers: &hyper::HeaderMap,
        body: &[u8],
        context: Execution<'_>,
    ) -> Result<Decision<'_>> {
        let (id, tail) = uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|v| v.split_once('/'))
            .ok_or(MISS)?;
        let Some(Service::Http {
            document,
            conditions,
            identity,
            uploads,
            ..
        }) = self.lookup(id)
        else {
            return Err(MISS);
        };
        if let Some(router) = self.routers.get(id) {
            return router.evaluate(
                document,
                conditions,
                http::Incoming {
                    method,
                    uri,
                    tail,
                    account,
                    policy: identity.as_deref(),
                    uploads,
                    context,
                    headers,
                    body,
                },
            );
        }
        if method == "DELETE" && !body.is_empty() {
            return Err(BAD);
        }
        if matches!(method, "POST" | "PUT" | "PATCH")
            && (headers.contains_key("content-encoding")
                || headers.get_all("content-type").iter().count() != 1
                || !headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.split(';').next())
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json")))
        {
            return Err(http::MEDIA);
        }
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
            let fields = vars.clone();
            let (mime, payload) = route.response.encode(&mut vars)?;
            return Ok(Decision {
                route,
                mime,
                payload,
                conditional: condition.is_some(),
                head_length: None,
                action: None,
                status: route.response.status,
                invalid: false,
                negative: false,
                validation: None,
                batch: None,
                fields,
                origins: BTreeMap::new(),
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
    head_length: Option<usize>,
    status: u16,
    negative: bool,
    invalid: bool,
    validation: Option<Value>,
    batch: Option<uploads::Batch>,
    action: Option<behavior::Action>,
    fields: BTreeMap<String, Value>,
    origins: BTreeMap<String, Value>,
}
impl Decision<'_> {
    fn record(&self) -> Value {
        let mut result = json!({"route":self.route.id,"status":self.status,"media":self.mime,
            "bytes":self.payload.len(),"conditional":self.conditional});
        if let Some(action) = &self.action {
            result["selection"] = action.details.clone()
        }
        if self.negative {
            result["negative_fixture"] = json!(true)
        }
        if self.invalid {
            result["rejected"] = json!(true)
        }
        if !self.origins.is_empty() {
            result["fields"] = json!(self.origins)
        }
        result
    }
}

// Option<Value> normally collapses an explicit JSON null into absence.
// Presence matters for both a wire body and a requested output check.
fn present_json<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    method: String,
    target: String,
    account: String,
    #[serde(default, deserialize_with = "present_json")]
    body: Option<Value>,
    #[serde(default)]
    headers: Vec<(String, String)>,
    content_type: Option<String>,
    raw: Option<String>,
    base64: Option<String>,
    fixture: Option<uploads::Fixture>,
    principal: Option<identity::Principal>,
    #[serde(default)]
    timeline: behavior::SampleHints,
}

impl Sample {
    fn evaluate<'a>(&self, plan: &'a Plan) -> Result<Decision<'a>> {
        if self.target.len() > 8192
            || !self.target.starts_with('/')
            || self.target.contains('#')
            || !safe(&self.account)
            || !http::known(&self.method)
        {
            return Err(INVALID);
        }
        let uri = self.target.parse::<Uri>().map_err(|_| INVALID)?;
        let (bytes, mime) = if let Some(f) = &self.fixture {
            if self.body.is_some()
                || self.raw.is_some()
                || self.base64.is_some()
                || self.content_type.is_some()
            {
                return Err(BAD);
            }
            (f.data()?.to_vec(), Some("image/png"))
        } else {
            match (&self.body, &self.raw, &self.base64) {
                (Some(v), None, None) => (v.to_string().into_bytes(), Some("application/json")),
                (None, Some(v), None) => (v.as_bytes().to_vec(), Some("text/plain")),
                (None, None, Some(v)) => (
                    STANDARD.decode(v).map_err(|_| BAD)?,
                    Some("application/octet-stream"),
                ),
                (None, None, None) => (vec![], None),
                _ => return Err(BAD),
            }
        };
        if !matches!(self.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE") && !bytes.is_empty()
        {
            return Err(BAD);
        }
        let headers = http::sample_headers(&self.headers, self.content_type.as_deref().or(mime))?;
        plan.evaluate(
            &self.method,
            &uri,
            &self.account,
            &headers,
            &bytes,
            Execution {
                principal: self.principal.as_ref(),
                session: behavior::Session::Preview(&self.timeline),
                store: None,
            },
        )
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Status {},
    HandoffStatus {},
    HandoffPrepare {
        expected: u64,
        reference: String,
        base: Option<String>,
        #[serde(default)]
        notes: BTreeMap<String, String>,
    },
    HandoffCommit {
        expected: u64,
        id: String,
    },
    HandoffCancel {
        expected: u64,
        id: String,
    },
    HandoffRestore {
        expected: u64,
        id: String,
    },
    HandoffRead {
        id: String,
        format: String,
        offset: Option<usize>,
    },
    ReferenceStatus {},
    ReferencePrepare {
        expected: u64,
    },
    ReferenceCommit {
        expected: u64,
        id: String,
    },
    ReferenceCancel {
        expected: u64,
        id: String,
    },
    ReferenceRestore {
        expected: u64,
        id: String,
    },
    ReferenceRead {
        id: String,
        format: String,
        offset: Option<usize>,
    },
    ReferenceTry {
        expected: u64,
        id: String,
        request: reference::Try,
    },
    FlowScaffold {
        route: Option<Value>,
        expected: u64,
        project: Project,
        service: String,
    },
    FlowEdit {
        expected: u64,
        project: Project,
        service: String,
        #[serde(default)]
        edits: Vec<Value>,
        baseline: Option<Value>,
    },
    FlowDebug {
        expected: u64,
        project: Project,
        service: String,
        sample: Value,
        #[serde(default)]
        controls: data::flow::Controls,
    },
    FlowStatus {},
    FlowCancel {
        expected: u64,
        id: u64,
    },
    #[cfg(feature = "realtime")]
    SocketStatus {},
    #[cfg(feature = "realtime")]
    SocketControl {
        expected: u64,
        request: Value,
    },
    DataMaintain {
        expected: u64,
        request: Value,
        reviewed: Option<String>,
    },
    DataExport {
        expected: u64,
        request: Value,
        reviewed: Option<String>,
    },
    DataMigrate {
        expected: u64,
        request: Value,
        reviewed: Option<String>,
    },
    DataCall {
        expected: u64,
        request: data::Call,
    },
    DataStatus {
        service: String,
        tenant: String,
        run: String,
    },
    DataManage {
        expected: u64,
        request: data::Manage,
    },
    Validate {
        contract: Value,
        context: Value,
        #[serde(default, deserialize_with = "present_json")]
        output: Option<Value>,
        language: Option<String>,
    },
    Cases {
        schema: Value,
        sample: Value,
    },
    OpenapiImport {
        id: String,
        service: String,
        auth: String,
        document: Value,
    },
    OpenapiExport {
        project: Project,
        service: String,
        #[serde(default)]
        samples: Value,
    },
    Attachments {},
    PurgeUploads {
        expected: u64,
        key_id: u64,
        service: String,
        run: String,
    },
    Import {
        id: String,
        service: String,
        document: Document,
    },
    Preview {
        expected: u64,
        project: Project,
        sample: Option<Box<Sample>>,
        versus: Option<Box<Sample>>,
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
    references: reference::Desk,
    handoffs: handoff::Desk,
    revision: u64,
    active: Option<Plan>,
    previous: Option<Option<Plan>>,
    runs: BTreeMap<(u64, String), u64>,
    decisions: VecDeque<(Value, Option<behavior::Monitor>)>,
    histories: behavior::Histories,
    database: data::Store,
    flows: data::flow::Desk,
    active_jobs: scheduler::Active,
    traces: traces::Desk,
    pub(in crate::server) scripts: scripts::Desk,
    pub(in crate::server) actions: actions::Desk,
    #[cfg(feature = "realtime")]
    sockets: socket::Hub,
    #[cfg(feature = "realtime")]
    mqtt: mqtt::Hub,
    #[cfg(feature = "realtime")]
    grpc: grpc::Hub,
    #[cfg(feature = "realtime")]
    compat: compat::Hub,
    #[cfg(feature = "realtime")]
    peers: peers::Hub,
    #[cfg(feature = "realtime")]
    io: socketio::Hub,
    #[cfg(feature = "realtime")]
    journeys: journey::Desk,
    identities: identity::Directory,
    storage: uploads::Store,
}

impl Registry {
    pub(in crate::server) fn load_actions(&mut self, path: &std::path::Path) -> Result<()> {
        self.actions.load(path, &self.database)
    }
    pub(in crate::server) fn start(
        &mut self,
        root: Option<&std::path::Path>,
        folder: Option<&files::Folder>,
        slot: Option<&str>,
        mode: &str,
    ) -> Result<()> {
        self.database.configure(root, slot, mode)?;
        if let Some(name) = slot {
            let draft = folder.ok_or(INVALID)?.execute(
                json!({"action":"project_open","slot":name})
                    .to_string()
                    .as_bytes(),
            )?;
            let source = serde_json::from_value(draft["project"].clone()).map_err(|_| INVALID)?;
            let plan = Plan::compile(source)?;
            let plan = match self.database.bind(&plan) {
                Err(Diagnostic("service_migration_required")) => {
                    let recovered = self.database.recover_plan(&plan)?;
                    self.database.bind(&recovered)?;
                    recovered
                }
                Ok(()) => plan,
                Err(e) => return Err(e),
            };
            self.database.reconcile(&plan)?;
            self.active = Some(plan);
            self.revision = 1;
        }
        Ok(())
    }

    /// Execute a single strict JSON management request without opening a socket.
    pub fn execute(&mut self, bytes: &[u8]) -> Result<Value> {
        self.execute_at(bytes, 0)
    }
    fn execute_at(&mut self, bytes: &[u8], now: u64) -> Result<Value> {
        let operation: Operation = parse(bytes, Format::Json)?;
        match operation {
            Operation::Status {} => (),
            Operation::HandoffStatus {}
            | Operation::HandoffPrepare { .. }
            | Operation::HandoffCommit { .. }
            | Operation::HandoffCancel { .. }
            | Operation::HandoffRestore { .. }
            | Operation::HandoffRead { .. } => {
                return self.handoffs.act(
                    self.active.as_ref().ok_or(MISS)?,
                    self.revision,
                    &self.references,
                    operation,
                );
            }
            Operation::ReferenceStatus {}
            | Operation::ReferencePrepare { .. }
            | Operation::ReferenceCommit { .. }
            | Operation::ReferenceCancel { .. }
            | Operation::ReferenceRestore { .. }
            | Operation::ReferenceRead { .. }
            | Operation::ReferenceTry { .. } => {
                return self.references.act(
                    self.active.as_ref().ok_or(MISS)?,
                    self.revision,
                    operation,
                );
            }
            Operation::FlowScaffold {
                route,
                expected,
                project,
                service,
            } if expected == self.revision => return data::flow::scaffold(project, route, service),
            Operation::FlowEdit {
                expected,
                project,
                service,
                edits,
                baseline,
            } if expected == self.revision => {
                return data::flow::edit(project, service, edits, baseline);
            }
            Operation::FlowDebug {
                expected,
                project,
                service,
                sample,
                controls,
            } if expected == self.revision => {
                return data::flow::debug(project, service, sample, controls);
            }
            Operation::FlowStatus {} => return Ok(self.flows.status()),
            Operation::FlowCancel { expected, id } if expected == self.revision => {
                return self.flows.cancel(id);
            }
            #[cfg(feature = "realtime")]
            Operation::SocketStatus {} => return Ok(self.sockets.status()),
            #[cfg(feature = "realtime")]
            Operation::SocketControl { expected, request } if expected == self.revision => {
                return self.sockets.control(request, now);
            }
            Operation::DataMaintain {
                expected,
                request,
                reviewed,
            } if expected == self.revision => {
                return self.database.maintain(
                    self.active.as_ref().ok_or(MISS)?,
                    request,
                    reviewed,
                    false,
                    now,
                );
            }
            Operation::DataExport {
                expected,
                request,
                reviewed,
            } if expected == self.revision => {
                return self.database.maintain(
                    self.active.as_ref().ok_or(MISS)?,
                    request,
                    reviewed,
                    true,
                    now,
                );
            }
            Operation::DataMigrate {
                expected,
                request,
                reviewed,
            } if expected == self.revision => {
                let (mut result, next) =
                    self.database
                        .migrate(self.active.as_ref().ok_or(MISS)?, request, reviewed)?;
                if let Some(next) = next {
                    if let Some(p) = &self.active {
                        p.hooks.revoke(None);
                    }
                    self.active = Some(next);
                    self.previous = None;
                    self.histories.clear();
                    #[cfg(feature = "realtime")]
                    self.sockets.reset();
                    #[cfg(feature = "realtime")]
                    {
                        self.io.reset();
                        self.mqtt.reset();

                        self.grpc.reset();
                        self.compat.reset();
                        self.peers.reset();
                    }
                    #[cfg(feature = "realtime")]
                    self.journeys.reset();
                    self.flows.drain();
                    self.active_jobs.clear();
                    self.scripts.clear();
                    self.actions.clear();
                    self.traces.stop();
                    self.runs.clear();
                    self.storage = Default::default();
                    self.identities = Default::default();
                    self.revision += 1;
                    result["revision"] = json!(self.revision);
                }
                return Ok(result);
            }
            Operation::DataCall { expected, request } if expected == self.revision => {
                return self
                    .database
                    .call(self.active.as_ref().ok_or(MISS)?, request, now);
            }
            Operation::DataStatus {
                service,
                tenant,
                run,
            } => {
                let request = data::Manage {
                    service,
                    tenant,
                    run,
                    command: "status".into(),
                    expected: None,
                    snapshot: None,
                    target: None,
                };
                return self.database.admin(
                    &self.active.as_ref().ok_or(MISS)?.models,
                    request,
                    now,
                );
            }
            Operation::DataManage { expected, request } if expected == self.revision => {
                #[cfg(feature = "realtime")]
                if self
                    .active
                    .as_ref()
                    .and_then(|p| p.link.as_ref())
                    .is_some_and(|l| l.receipt_source(&request.service))
                {
                    let target = match request.command.as_str() {
                        "reset" => Some(request.run.as_str()),
                        "fork" => request.target.as_deref(),
                        _ => None,
                    };
                    if target.is_some_and(|run| self.journeys.holds(&request.tenant, run)) {
                        return Err(Diagnostic("write_conflict"));
                    }
                }
                return self.database.admin(
                    &self.active.as_ref().ok_or(MISS)?.models,
                    request,
                    now,
                );
            }
            Operation::Validate {
                contract,
                context,
                output,
                language,
            } => return contracts::validate(&contract, context, output, language),
            Operation::Cases { schema, sample } => return contracts::cases(&schema, sample),
            Operation::OpenapiImport {
                id,
                service,
                auth,
                document,
            } => return contracts::import(id, service, auth, document),
            Operation::OpenapiExport {
                project,
                service,
                samples,
            } => return contracts::export(project, service, samples),
            Operation::Attachments {} => return Ok(self.storage.summary()),
            Operation::PurgeUploads {
                expected,
                key_id,
                service,
                run,
            } if expected == self.revision => {
                return Ok(self.storage.purge(key_id, &service, &run));
            }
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
                        identity: None,
                        uploads: BTreeMap::new(),
                        contracts: BTreeMap::new(),
                        behaviors: BTreeMap::new(),
                        database: None,
                        workflows: None,
                        scheduler: None,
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
                versus,
            } if expected == self.revision => {
                let plan = Plan::compile(project)?;
                let mut result = json!({"review":review(expected,&plan),"revision":expected,
                    "project":plan.source,"diff":plan.diff(self.active.as_ref()),"lint":plan.lint()});
                let workflows = plan
                    .models
                    .iter()
                    .filter_map(|(k, v)| v.program.as_ref().map(|p| (k, p.summary())))
                    .collect::<BTreeMap<_, _>>();
                if !workflows.is_empty() {
                    result["workflows"] = json!(workflows)
                }
                if !plan.models.is_empty() {
                    result["generated_routes"] = json!(
                        plan.models
                            .iter()
                            .map(|(id, m)| (id, m.routes()))
                            .collect::<BTreeMap<_, _>>()
                    )
                }
                if versus.is_some() && sample.is_none() {
                    return Err(INVALID);
                }
                if let Some(sample) = sample {
                    let decision = sample.evaluate(&plan)?;
                    result["decision"] = decision.record();
                    if let Some(report) = &decision.validation {
                        result["validation"] = report.clone();
                    }
                    if let Some(other) = versus {
                        let second = other.evaluate(&plan)?;
                        let changed: BTreeSet<_> = decision
                            .fields
                            .keys()
                            .chain(second.fields.keys())
                            .filter(|&key| {
                                decision.fields.get(key) != second.fields.get(key)
                                    || decision.origins.get(key) != second.origins.get(key)
                            })
                            .collect();
                        let first = match decision
                            .payload
                            .iter()
                            .zip(&second.payload)
                            .position(|(a, b)| a != b)
                        {
                            Some(n) => Some(n),
                            None if decision.payload.len() != second.payload.len() => {
                                Some(decision.payload.len().min(second.payload.len()))
                            }
                            _ => None,
                        };
                        result["comparison"] = json!({"decision":second.record(),"changed":changed,"first_byte":first,
                            "same_status":decision.status==second.status,
                            "same_body":decision.payload==second.payload});
                    } else {
                        let headers = decision
                            .action
                            .as_ref()
                            .map(|a| &a.headers)
                            .unwrap_or(&decision.route.response.headers);
                        result["response"] = json!({"headers":headers,
                            "base64":STANDARD.encode(&decision.payload)});
                    }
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
                self.database.bind(&plan)?;
                self.database.reconcile(&plan)?;
                self.active_jobs.clear();
                self.scripts.clear();
                self.actions.clear();
                self.traces.stop();
                if let Some(p) = &self.active {
                    p.hooks.revoke(None);
                }
                self.previous = Some(self.active.replace(plan));
                self.histories.clear();
                #[cfg(feature = "realtime")]
                self.sockets.reset();
                #[cfg(feature = "realtime")]
                {
                    self.io.reset();
                    self.mqtt.reset();

                    self.grpc.reset();
                    self.compat.reset();
                    self.peers.reset();
                }
                #[cfg(feature = "realtime")]
                self.journeys.reset();
                self.identities = identity::Directory::default();
                self.storage = uploads::Store::default();
                self.revision += 1;
            }
            Operation::Drain { expected } if expected == self.revision && self.active.is_some() => {
                if let Some(p) = &self.active {
                    p.hooks.revoke(None);
                }
                self.previous = Some(self.active.take());
                self.flows.drain();
                self.active_jobs.clear();
                self.scripts.clear();
                self.actions.clear();
                self.traces.stop();
                self.runs.clear();
                self.histories.clear();
                #[cfg(feature = "realtime")]
                self.sockets.reset();
                #[cfg(feature = "realtime")]
                {
                    self.io.reset();
                    self.mqtt.reset();

                    self.grpc.reset();
                    self.compat.reset();
                    self.peers.reset();
                }
                #[cfg(feature = "realtime")]
                self.journeys.reset();
                self.identities = identity::Directory::default();
                self.storage = uploads::Store::default();
                self.revision += 1;
            }
            Operation::Restore { expected } if expected == self.revision => {
                if let Some(Some(plan)) = &self.previous {
                    self.database.bind(plan)?;
                }
                let restored = self.previous.take().ok_or(STALE_PROJECT)?;
                if let Some(p) = &self.active {
                    p.hooks.revoke(None);
                }
                self.active = restored;
                self.active_jobs.clear();
                self.scripts.clear();
                self.actions.clear();
                self.traces.stop();
                self.histories.clear();
                #[cfg(feature = "realtime")]
                self.sockets.reset();
                #[cfg(feature = "realtime")]
                {
                    self.io.reset();
                    self.mqtt.reset();

                    self.grpc.reset();
                    self.compat.reset();
                    self.peers.reset();
                }
                #[cfg(feature = "realtime")]
                self.journeys.reset();
                self.identities = identity::Directory::default();
                self.storage = uploads::Store::default();
                self.revision += 1;
            }
            _ => return Err(STALE_PROJECT),
        }
        Ok(self.view())
    }

    pub(in crate::server) fn sweep(&mut self, now: u64, live: impl Fn(u64) -> bool) {
        #[cfg(feature = "realtime")]
        self.sockets.sweep(now, &live);
        #[cfg(feature = "realtime")]
        {
            self.io.sweep(&live);
            self.mqtt.sweep(&live);

            self.grpc.sweep(&live);
            self.compat.sweep(&live);
            self.peers.sweep(&live);
        }
        #[cfg(feature = "realtime")]
        self.journeys.sweep(&mut self.sockets, now, &live);
        if let Some(plan) = &self.active {
            self.active_jobs.warning = self.database.tick_schedules(plan, now).err().map(|e| e.0);
            self.active_jobs.reconcile(&mut self.database, plan, now);
        }
        self.actions.sweep(&live);
        self.traces.sweep(&live);
        self.storage.sweep(now, &live);
        self.identities.sweep(now, &live);
        self.runs.retain(|(key, _), _| live(*key));
        self.histories.retain(|owner, _| live(owner.host()));
    }
    fn view(&self) -> Value {
        let records = self
            .decisions
            .iter()
            .map(|(record, monitor)| {
                let mut result = record.clone();
                if let Some(monitor) = monitor {
                    result["delivery"] = monitor.status()
                }
                result
            })
            .collect::<Vec<_>>();
        json!({"revision":self.revision,"active":self.active.as_ref().map(|p|&p.source),
        "restore":self.previous.is_some(),"runs":self.runs.len(),"decisions":records,
        "storage":self.database.mode(),"websocket":cfg!(feature="realtime"),"features":["http","ai","collections"],"limits":{"project_bytes":PROJECT_BYTES,"services":16,"runs":MAX_RUNS,"http_v2":{"selectors":48,"body":65536,"pairs":128,"binding":16384,"paths":24}}})
    }

    fn dispatch(&mut self, g: &Grant, parts: &Parts, bytes: &[u8], now: u64) -> Result<Reply> {
        if g.scopes != Some([Scope::Service].into()) || g.provider.is_some() || g.models.is_some() {
            return Err(SCOPE);
        }
        #[cfg(not(feature = "realtime"))]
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
        let id = parts
            .uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|s| s.split_once('/'))
            .ok_or(MISS)?
            .0;
        #[cfg(feature = "realtime")]
        if !self.journeys.can_read(g) {
            return Ok(error(403, "journey_scope"));
        }
        #[cfg(feature = "realtime")]
        if let Some(chat) = journey::for_service(self, g, parts, bytes, now) {
            return Ok(chat);
        }
        #[cfg(feature = "realtime")]
        let plan = self.active.as_ref().ok_or(MISS)?;
        let principal = if let Some(Service::Http {
            identity: Some(policy),
            ..
        }) = plan.lookup(id)
        {
            match self
                .identities
                .authenticate(policy, id, g, parts, bytes, now)?
            {
                identity::Outcome::Claims(value) => value,
                identity::Outcome::Reply(r) => return Ok(r),
            }
        } else {
            None
        };
        let owner = uploads::Owner::new(id, g, principal.as_ref().map(|p| p.subject.as_str()));
        self.storage.expire(now);
        let tail = parts
            .uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|v| v.split_once('/'))
            .ok_or(MISS)?
            .1;
        if let Some(file_path) = tail.strip_prefix("_files/") {
            return self.storage.request(&owner, file_path, parts, bytes);
        }
        if let Some(model) = plan.models.get(id)
            && let Some(path) = tail
                .strip_prefix(&model.mount)
                .and_then(|s| s.strip_prefix('/'))
        {
            let policy = match plan.lookup(id) {
                Some(Service::Http { identity, .. }) => identity.as_deref(),
                _ => None,
            };
            let actor = data::Actor::new(id, g, policy, principal.as_ref())?;
            if let Some(program) = &model.program {
                match program.request(model, path, parts, bytes) {
                    Ok(Some(request)) => {
                        let witness = principal
                            .as_ref()
                            .map(|p| identity::Directory::witness(g.id, id, p, &parts.headers))
                            .transpose()?;
                        #[cfg(feature = "realtime")]
                        let link = if let Some(link) = plan
                            .link
                            .as_ref()
                            .filter(|link| link.matches(id, tail, parts))
                        {
                            match self.journeys.admit(link, g, parts, bytes, now) {
                                Ok(v) => v,
                                Err(e) => return Ok(journey::failure(e)),
                            }
                        } else {
                            None
                        };
                        let job = data::flow::Job {
                            #[cfg(feature = "realtime")]
                            link,
                            generation: program.hooks.generation(),
                            program: program.clone(),
                            request,
                            actor,
                            project: plan.source.id.clone(),
                            model: model.digest.clone(),
                            key: g.id,
                            witness,
                            revision: self.revision,
                        };
                        return Ok(self
                            .flows
                            .start(&mut self.database, model, job, now)
                            .unwrap_or_else(data::failure));
                    }
                    Err(e) => return Ok(data::failure(e)),
                    Ok(None) => (),
                }
            }
            return Ok(self
                .database
                .request(model, &actor, path, parts, bytes, now)
                .and_then(|answer| answer.reply())
                .unwrap_or_else(data::failure));
        }
        let started = std::time::Instant::now();
        let mut decision = plan.evaluate(
            parts.method.as_str(),
            &parts.uri,
            g.hints.account.as_deref().ok_or(SCOPE)?,
            &parts.headers,
            bytes,
            Execution {
                principal: principal.as_ref(),
                session: behavior::Session::Live(&g.hints, self.histories.get(&owner)),
                store: Some((&self.storage, &owner)),
            },
        )?;
        if !decision.invalid
            && !decision.negative
            && decision.mime == "application/json"
            && decision.action.is_none()
            && decision.batch.is_none()
            && parts.method != "HEAD"
            && plan.hooks.http(id, &mut decision, parts, bytes)?
            && let Some(router) = plan.routers.get(id)
            && let Some(Service::Http { document, .. }) = plan.lookup(id)
        {
            router.recheck(document, &decision)?;
        }
        let trace = self.traces.begin(
            traces::Incoming {
                plan,
                service: id,
                revision: self.revision,
                parts,
                body: bytes,
                grant: g,
                previous: self
                    .histories
                    .get(&owner)
                    .and_then(|h| h.get(&decision.route.id)),
                start: started,
            },
            &decision,
        );
        if decision.invalid {
            if decision.action.is_some() {
                let mut record = decision.record();
                record["revision"] = json!(self.revision);
                if record.to_string().len() > 8192 {
                    record["selection"]["candidates"] = json!([]);
                    record["truncated"] = json!(true);
                }
                if self.decisions.len() >= 32 {
                    self.decisions.pop_front();
                }
                self.decisions.push_back((record, None));
            }
            let mut reply = json_reply(decision.status, decision.validation.unwrap_or(Value::Null));
            if let Some(trace) = trace {
                reply.extensions_mut().insert(trace);
            }
            return Ok(reply);
        }
        if run
            .as_ref()
            .is_some_and(|r| self.runs.len() >= MAX_RUNS && !self.runs.contains_key(r))
        {
            return Err(LIMIT);
        }
        if decision.action.is_some()
            && !self.histories.contains_key(&owner)
            && self.histories.len() >= 256
        {
            return Err(LIMIT);
        }
        let operation = if let Some(batch) = decision.batch.take()
            && !decision.negative
            && decision.status < 300
        {
            Some(self.storage.publish(owner.clone(), parts, batch, now)?)
        } else {
            None
        };
        if let Some(run) = run {
            self.runs.insert(run, self.revision);
        }
        let mut record = decision.record();
        record["revision"] = json!(self.revision);
        if self.decisions.len() >= 32 {
            self.decisions.pop_front();
        }
        let mut reply = if let Some(action) = decision.action {
            let monitor = behavior::Monitor::default();
            let log = self
                .histories
                .entry(owner)
                .or_default()
                .entry(decision.route.id.clone())
                .or_default();
            log.turn = log.turn.saturating_add(1);
            log.last = action.branch.clone();
            if record.to_string().len() > 8192 {
                record["selection"]["candidates"] = json!([]);
                record["truncated"] = json!(true);
            }
            self.decisions.push_back((record, Some(monitor.clone())));
            action.reply(
                decision.status,
                decision.mime,
                decision.payload,
                monitor,
                (id.to_owned(), decision.route.id.clone()),
            )?
        } else {
            self.decisions.push_back((record, None));
            decision
                .route
                .response
                .reply(decision.mime, decision.payload)?
        };
        if let Some(trace) = trace {
            reply.extensions_mut().insert(trace);
        }
        if decision.negative {
            reply
                .headers_mut()
                .insert("x-service-negative", "invalid_output".parse().unwrap());
        }
        if let Some(id) = operation {
            reply
                .headers_mut()
                .insert("x-service-upload", id.parse().map_err(|_| BAD)?);
        }
        if let Some(len) = decision.head_length {
            reply.headers_mut().insert("content-length", len.into());
        }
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
    book.storage.expire(s.clock.now());
    if method == "GET" {
        return json_reply(200, book.view());
    }
    book.execute_at(bytes, s.clock.now())
        .map_or_else(data::failure, |result| json_reply(200, result))
}

fn failure(d: Diagnostic) -> Reply {
    match d {
        #[cfg(feature = "realtime")]
        socket::STALE => error(409, d.0),
        #[cfg(feature = "realtime")]
        socket::FULL => error(429, d.0),
        STALE_PROJECT | uploads::CONFLICT | behavior::TIE | Diagnostic("flow_cancelled") => {
            error(409, d.0)
        }
        Diagnostic("script_validation" | "script_assertion") => error(422, d.0),
        Diagnostic(
            "script_failed" | "script_budget" | "script_isolation" | "script_permission",
        ) => error(400, d.0),
        behavior::EXHAUSTED => error(410, d.0),
        behavior::NO_MATCH => error(404, d.0),
        identity::UNAUTH => error(401, d.0),
        identity::DENY | Diagnostic("reference_denied") => error(403, d.0),
        identity::RATE => error(429, d.0),
        http::METHOD => error(405, d.0),
        http::ACCEPT => error(406, d.0),
        http::MEDIA => error(415, d.0),
        _ => fail(d),
    }
}

pub(in crate::server) async fn deliver(s: &State, g: &Grant, reply: Reply) -> Reply {
    let reply = data::flow::deliver(s, g, reply).await;
    #[cfg(feature = "realtime")]
    let reply = {
        let mut response = reply;
        if let Some(note) = response.extensions_mut().remove::<socketio::Commit>()
            && let Some(b) = &s.services
        {
            socketio::workflow(&mut b.lock().unwrap(), g.id, note)
        }
        if let Some(n) = response.extensions_mut().remove::<journey::Notice>()
            && let Some(run) = g.hints.run.as_deref()
            && let Some(b) = &s.services
        {
            journey::committed(&mut b.lock().unwrap(), run, n, &mut response, s.clock.now());
        }
        response
    };
    reply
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
    let mut book = book.lock().unwrap();
    let mut result = book
        .dispatch(g, head, bytes, s.clock.now())
        .unwrap_or_else(|d| {
            let id = head
                .uri
                .path()
                .strip_prefix(PREFIX)
                .and_then(|s| s.split_once('/'))
                .map(|(id, _)| id);
            if let Some(Service::Http {
                identity: Some(policy),
                ..
            }) = id.and_then(|id| book.active.as_ref()?.lookup(id))
            {
                policy.failure(d)
            } else {
                failure(d)
            }
        });
    if result.status() == 405
        && let Some((id, tail)) = head
            .uri
            .path()
            .strip_prefix(PREFIX)
            .and_then(|v| v.split_once('/'))
        && let Some(allowed) = book
            .active
            .as_ref()
            .and_then(|plan| plan.routers.get(id))
            .and_then(|r| r.allow(tail))
        && let Ok(value) = allowed.parse()
    {
        result.headers_mut().insert("allow", value);
    }
    result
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
