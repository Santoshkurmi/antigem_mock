//! Generated local REST resources. The portable document declares tables and
//! synthetic seeds. Only the launcher chooses the storage identity and mode.
use super::*;
use mock_core::validation::Schema;
use serde_json::Map;
use std::collections::VecDeque;

mod columns;
pub(super) mod flow;
mod query;
pub(in crate::server) mod scheduler;
mod storage;
mod write;
pub(super) use storage::{Manage, Store};
const INVALID_DATA: Diagnostic = Diagnostic("invalid_collection");
const QUOTA: Diagnostic = Diagnostic("data_quota");
const CONFLICT: Diagnostic = Diagnostic("write_conflict");
const CURSOR: Diagnostic = Diagnostic("stale_cursor");
const PRECONDITION: Diagnostic = Diagnostic("precondition_failed");
const REQUIRED: Diagnostic = Diagnostic("precondition_required");
const EMPTY: Diagnostic = Diagnostic("no_such_record");
const DENIED: Diagnostic = Diagnostic("collection_denied");
const METHOD: Diagnostic = Diagnostic("collection_method");
const CONSTRAINT: Diagnostic = Diagnostic("constraint_failed");
const STORE: Diagnostic = Diagnostic("private_data_store");
const RECEIPTS: usize = 256;
const EVENTS: usize = 256;
const RECEIPT_TTL: u64 = 86_400_000;
const MAX_BYTES: usize = 2 * 1024 * 1024;

fn first_version() -> u32 {
    1
}
fn retained() -> usize {
    EVENTS
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Model {
    #[serde(default = "first_version")]
    pub version: u32,
    #[serde(default = "retained")]
    retention: usize,
    pub mount: String,
    pub collections: BTreeMap<String, Collection>,
    #[serde(default)]
    pub seeds: BTreeMap<String, BTreeMap<String, Vec<Value>>>,
    #[serde(skip)]
    pub digest: String,
    #[serde(skip)]
    pub program: Option<Arc<flow::Program>>,
    #[serde(skip)]
    pub scheduler: Option<Arc<scheduler::Rules>>,
}
#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Visibility {
    #[default]
    Tenant,
    Subject,
    Actor,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Collection {
    schema: Value,
    #[serde(default)]
    computed: BTreeMap<String, columns::Formula>,
    #[serde(default)]
    indexes: BTreeSet<String>,
    #[serde(default)]
    cascade: BTreeSet<String>,
    path: Option<String>,
    prefix: Option<String>,
    #[serde(default)]
    visibility: Visibility,
    #[serde(default)]
    unique: Vec<String>,
    #[serde(default)]
    foreign: BTreeMap<String, String>,
    #[serde(default)]
    hidden: BTreeSet<String>,
    #[serde(default)]
    conditional: bool,
    #[serde(default)]
    disabled: BTreeSet<String>,
    #[serde(default)]
    read_scopes: BTreeSet<String>,
    #[serde(default)]
    write_scopes: BTreeSet<String>,
    ttl_ms: Option<u64>,
    max_rows: Option<usize>,
    checkout: Option<Checkout>,
    #[serde(skip)]
    compiled: Option<Schema>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkout {
    products: String,
    stock: String,
    price: String,
    #[serde(default)]
    coupons: BTreeMap<String, u32>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    data: Value,
    owner: String,
    version: u64,
    expires: Option<u64>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    digest: String,
    expires: u64,
    result: Answer,
}
#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Records {
    generation: u64,
    revision: u64,
    counter: u64,
    clock: u64,
    rows: BTreeMap<String, BTreeMap<String, Row>>,
    receipts: BTreeMap<String, Receipt>,
    #[serde(default)]
    receipt_run: Option<String>,
    events: VecDeque<Value>,
    #[serde(default)]
    indexes: columns::Index,
    #[serde(default)]
    assets: BTreeMap<String, columns::Asset>,
    #[serde(default)]
    jobs: BTreeMap<String, columns::Job>,
    #[serde(default, skip_serializing_if = "scheduler::Queue::empty")]
    scheduler: scheduler::Queue,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    status: u16,
    body: Value,
    etag: Option<String>,
}
impl Answer {
    fn new(status: u16, body: Value) -> Self {
        Self {
            status,
            body,
            etag: None,
        }
    }
    pub fn reply(&self) -> Result<Reply> {
        let mut reply = json_reply(self.status, self.body.clone());
        if let Some(tag) = &self.etag {
            reply
                .headers_mut()
                .insert("etag", tag.parse().map_err(|_| STORE)?);
        }
        Ok(reply)
    }
}

pub(super) struct Actor {
    preview: bool,
    service: String,
    tenant: String,
    run: String,
    name: String,
    subject: Option<String>,
    scopes: BTreeSet<String>,
}

impl Actor {
    pub fn new(
        service: &str,
        g: &Grant,
        policy: Option<&identity::Policy>,
        p: Option<&identity::Principal>,
    ) -> Result<Self> {
        let (tenant, subject, scopes) = if let Some(policy) = policy {
            let user = p.ok_or(identity::UNAUTH)?;
            let (tenant, scopes) = policy.data_identity(&user.subject)?;
            (tenant, Some(user.subject.clone()), scopes)
        } else {
            (g.hints.account.clone().ok_or(SCOPE)?, None, BTreeSet::new())
        };
        let run = g.hints.run.clone().unwrap_or_else(|| "main".into());
        let name = g.hints.actor.clone().unwrap_or_else(|| "default".into());
        if !safe(&tenant) || !safe(&run) || !safe(&name) {
            return Err(SCOPE);
        }
        Ok(Self {
            preview: false,
            service: service.to_owned(),
            tenant,
            run,
            name,
            subject,
            scopes,
        })
    }
    fn context(&self) -> String {
        self.context_at(&self.run)
    }
    fn context_at(&self, run: &str) -> String {
        hash(
            json!([self.service, self.tenant, run, self.subject, self.name])
                .to_string()
                .as_bytes(),
        )
    }
}
fn column(name: &str) -> bool {
    safe(name)
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "id" | "_version"
                | "authorization"
                | "password"
                | "token"
                | "secret"
                | "cookie"
                | "credentials"
        )
}

impl Model {
    pub(super) fn check_projection(&self, p: &scripts::Projection) -> Result<()> {
        let c = self.collections.get(&p.table).ok_or(DENIED)?;
        if c.disabled.contains("get")
            || p.fields.iter().any(|k| {
                c.hidden.contains(k)
                    || (k != "id"
                        && c.schema["properties"].get(k).is_none()
                        && !c.computed.contains_key(k))
            })
        {
            return Err(DENIED);
        }
        Ok(())
    }
    pub fn compile(v: &Value, document: &Document) -> Result<Self> {
        let mut model: Model = serde_json::from_value(v.clone()).map_err(|_| INVALID_DATA)?;
        if model.version == 0
            || model.retention > EVENTS
            || !safe(&model.mount)
            || model.mount.starts_with('_')
            || matches!(
                model.mount.as_str(),
                "control" | "health" | "services" | "custom"
            )
            || model.collections.is_empty()
            || model.collections.len() > 32
            || model.seeds.len() > 16
            || document.schema != "antigem.routes/v2"
        {
            return Err(INVALID_DATA);
        }
        for route in &document.routes {
            let first = parts(&route.path)?[0];
            if first == model.mount || param(first).is_some() || first.contains('%') {
                return Err(COLLISION);
            }
        }
        let names = model.collections.keys().cloned().collect::<BTreeSet<_>>();
        let mut paths = BTreeSet::new();
        for (name, c) in &mut model.collections {
            let path = c.path.as_deref().unwrap_or(name);
            let fields = c.schema["properties"].as_object().ok_or(INVALID_DATA)?;
            if !safe(name)
                || !safe(path)
                || path.starts_with('_')
                || !paths.insert(path.to_owned())
                || c.prefix
                    .as_deref()
                    .is_some_and(|s| !safe(s) || s.len() > 32)
                || c.schema["type"] != "object"
                || c.schema["additionalProperties"] != false
                || fields.len() > 64
                || fields.keys().any(|k| !column(k))
                || c.unique.len() > 8
                || c.foreign.len() > 8
                || c.unique
                    .iter()
                    .chain(&c.hidden)
                    .chain(c.foreign.keys())
                    .any(|k| !fields.contains_key(k))
                || c.foreign.values().any(|v| !names.contains(v))
                || c.max_rows.is_some_and(|n| !(1..=1024).contains(&n))
                || c.ttl_ms
                    .is_some_and(|ms| !(1..=2_592_000_000).contains(&ms))
                || c.disabled.iter().any(|method| {
                    !matches!(
                        method.as_str(),
                        "list" | "get" | "create" | "replace" | "patch" | "delete"
                    )
                })
                || c.read_scopes
                    .iter()
                    .chain(&c.write_scopes)
                    .any(|s| !safe(s))
            {
                return Err(INVALID_DATA);
            }
            c.check_extras()?;
            c.compiled = Some(Schema::compile(&c.schema)?);
        }
        for (name, c) in &model.collections {
            if c.foreign.values().any(|target| {
                model
                    .collections
                    .get(target)
                    .is_some_and(|table| table.ttl_ms.is_some())
            }) {
                return Err(INVALID_DATA);
            }
            if let Some(check) = &c.checkout {
                let inventory = model.collections.get(&check.products).ok_or(INVALID_DATA)?;
                if name == &check.products
                    || inventory.checkout.is_some()
                    || inventory.visibility != Visibility::Tenant
                    || !inventory.has(&check.stock)
                    || !inventory.has(&check.price)
                    || !c.has("total_cents")
                    || !c.has("items")
                    || check.coupons.iter().any(|(id, n)| !safe(id) || *n > 100)
                {
                    return Err(INVALID_DATA);
                }
            }
        }
        model.digest = hash(v.to_string().as_bytes());
        for tenant in model.seeds.keys() {
            if !safe(tenant) {
                return Err(INVALID_DATA);
            }
            model.seed(tenant, 0)?;
        }
        Ok(model)
    }

    fn seed(&self, tenant: &str, now: u64) -> Result<Records> {
        let mut state = Records {
            generation: 1,
            clock: now,
            ..Default::default()
        };
        if let Some(seed) = self.seeds.get(tenant) {
            for (name, entries) in seed {
                let table = self.collections.get(name).ok_or(INVALID_DATA)?;
                for entry in entries {
                    let mut value = entry.clone();
                    let row = value.as_object_mut().ok_or(INVALID_DATA)?;
                    let id = take_id(row)?.ok_or(INVALID_DATA)?;
                    let owner = match table.visibility {
                        Visibility::Tenant => String::new(),
                        _ => row
                            .remove("_owner")
                            .and_then(|v| v.as_str().filter(|s| safe(s)).map(str::to_owned))
                            .ok_or(INVALID_DATA)?,
                    };
                    let owner = if table.visibility == Visibility::Actor {
                        hash(json!([null, owner]).to_string().as_bytes())
                    } else {
                        owner
                    };
                    validate_value(&value)?;
                    let record = Row {
                        data: value,
                        owner,
                        version: 0,
                        expires: table.ttl_ms.map(|ttl| now + ttl),
                    };
                    if state
                        .rows
                        .entry(name.clone())
                        .or_default()
                        .insert(id, record)
                        .is_some()
                    {
                        return Err(CONFLICT);
                    }
                }
            }
        }
        self.refresh(&mut state)?;
        self.check(&state)?;
        Ok(state)
    }
    fn check(&self, state: &Records) -> Result<()> {
        state.verify_links(false)?;
        if state.rows.values().map(BTreeMap::len).sum::<usize>() > 2048 {
            return Err(QUOTA);
        }
        for (name, rows) in &state.rows {
            let c = self.collections.get(name).ok_or(INVALID_DATA)?;
            if rows.len() > c.max_rows.unwrap_or(256) {
                return Err(QUOTA);
            }
            let mut unique = BTreeSet::new();
            for row in rows.values() {
                if !c.valid(&row.data)? {
                    return Err(CONSTRAINT);
                }
                for field in &c.unique {
                    if let Some(v) = row.data.get(field).filter(|v| !v.is_null())
                        && !unique.insert((&row.owner, field, v.to_string()))
                    {
                        return Err(CONFLICT);
                    }
                }
                for (field, relation) in &c.foreign {
                    if let Some(v) = row.data.get(field).filter(|v| !v.is_null()) {
                        let target = state
                            .rows
                            .get(relation)
                            .and_then(|table| table.get(v.as_str()?))
                            .ok_or(CONSTRAINT)?;
                        if !target.owner.is_empty() && target.owner != row.owner {
                            return Err(CONSTRAINT);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn routes(&self) -> Value {
        let mut result = vec![];
        for (name, table) in &self.collections {
            let prefix = format!("/{}/{}", self.mount, table.path.as_ref().unwrap_or(name));
            for (verb, op, single) in [
                ("GET", "list", false),
                ("GET", "get", true),
                ("POST", "create", false),
                ("PUT", "replace", true),
                ("PATCH", "patch", true),
                ("DELETE", "delete", true),
            ] {
                if !table.disabled.contains(op)
                    && !(table.checkout.is_some() && matches!(op, "replace" | "patch" | "delete"))
                {
                    result.push(json!({"collection":name,"method":verb,"operation":op,"path":if single{format!("{prefix}/{{id}}")}else{prefix.clone()}}));
                }
            }
        }
        json!(result)
    }
}
impl Collection {
    fn has(&self, field: &str) -> bool {
        self.schema["properties"].get(field).is_some()
    }
    fn valid(&self, v: &Value) -> Result<bool> {
        Ok(self
            .compiled
            .as_ref()
            .ok_or(INVALID_DATA)?
            .validate(v, "", 1)?
            .is_empty())
    }
    fn owner(&self, who: &Actor) -> Result<String> {
        match self.visibility {
            Visibility::Tenant => Ok(String::new()),
            Visibility::Subject => who.subject.clone().ok_or(DENIED),
            Visibility::Actor => Ok(hash(json!([who.subject, who.name]).to_string().as_bytes())),
        }
    }
    fn permission(&self, who: &Actor, op: &str) -> Result<String> {
        if self.disabled.contains(op) {
            return Err(METHOD);
        }
        let required = if matches!(op, "list" | "get") {
            &self.read_scopes
        } else {
            &self.write_scopes
        };
        if !required.is_subset(&who.scopes) {
            return Err(DENIED);
        }
        self.owner(who)
    }
    fn display(&self, id: &str, row: &Row) -> Value {
        let mut obj = row.data.as_object().cloned().unwrap_or_default();
        obj.retain(|k, _| !self.hidden.contains(k));
        obj.insert("id".into(), json!(id));
        Value::Object(obj)
    }
}
fn take_id(row: &mut Map<String, Value>) -> Result<Option<String>> {
    row.remove("id")
        .map(|v| {
            v.as_str()
                .filter(|s| safe(s))
                .map(String::from)
                .ok_or(INVALID_DATA)
        })
        .transpose()
}
fn validate_value(v: &Value) -> Result<()> {
    if v.to_string().len() > 16384 {
        return Err(QUOTA);
    }
    fn check(v: &Value) -> Result<()> {
        match v {
            Value::String(s) if mock_core::pack::sensitive(s) => return Err(INVALID_DATA),
            Value::Object(m) => {
                for (k, v) in m {
                    if !column(k) && k != "id" {
                        return Err(INVALID_DATA);
                    }
                    check(v)?;
                }
            }
            Value::Array(a) => {
                for v in a {
                    check(v)?
                }
            }
            _ => (),
        }
        Ok(())
    }
    check(v)
}

pub(super) fn failure(d: Diagnostic) -> Reply {
    match d {
        INVALID_DATA => error(400, d.0),
        EMPTY => error(404, d.0),
        DENIED => error(403, d.0),
        REQUIRED => error(428, d.0),
        PRECONDITION => error(412, d.0),
        METHOD => error(405, d.0),
        CONFLICT | CURSOR => error(409, d.0),
        CONSTRAINT => error(422, d.0),
        QUOTA => error(413, d.0),
        STORE => error(503, d.0),
        _ => super::failure(d),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Call {
    #[serde(default)]
    preview: bool,
    service: String,
    tenant: String,
    run: String,
    actor: String,
    subject: Option<String>,
    method: String,
    path: String,
    body: Option<Value>,
    if_match: Option<String>,
    idempotency_key: Option<String>,
}

impl Store {
    pub fn call(&mut self, plan: &Plan, input: Call, now: u64) -> Result<Value> {
        let Call {
            preview,
            service,
            tenant,
            run,
            actor,
            subject,
            method,
            path,
            body,
            if_match,
            idempotency_key,
        } = input;
        if !safe(&service)
            || !safe(&tenant)
            || !safe(&run)
            || !safe(&actor)
            || !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE")
            || !path.starts_with('/')
            || path.starts_with("//")
            || path.len() > 4096
            || path.contains(['#', '\\'])
            || matches!(method.as_str(), "GET" | "DELETE") && body.is_some()
        {
            return Err(BAD);
        }
        let model = plan.models.get(&service).ok_or(EMPTY)?;
        let scopes = match plan.lookup(&service) {
            Some(Service::Http {
                identity: Some(policy),
                ..
            }) => {
                let (actual, scopes) = policy.data_identity(subject.as_deref().ok_or(DENIED)?)?;
                if actual != tenant {
                    return Err(DENIED);
                }
                scopes
            }
            _ if subject.is_none() => BTreeSet::new(),
            _ => return Err(DENIED),
        };
        let mut request = hyper::Request::builder()
            .uri(path)
            .method(method.as_str())
            .header("content-type", "application/json");
        if let Some(key) = idempotency_key {
            request = request.header("idempotency-key", key)
        }
        if let Some(tag) = if_match {
            request = request.header("if-match", tag)
        }
        let (parts, ()) = request.body(()).map_err(|_| BAD)?.into_parts();
        let path = parts
            .uri
            .path()
            .strip_prefix('/')
            .and_then(|s| s.strip_prefix(&model.mount))
            .and_then(|s| s.strip_prefix('/'))
            .ok_or(EMPTY)?;
        let bytes = body.map(|v| v.to_string().into_bytes()).unwrap_or_default();
        let who = Actor {
            preview,
            service,
            tenant,
            run,
            name: actor,
            subject,
            scopes,
        };
        Ok(json!(self.request(model, &who, path, &parts, &bytes, now)?))
    }
}

impl Actor {
    pub(super) fn inspect(&self) -> Manage {
        Manage {
            service: self.service.clone(),
            tenant: self.tenant.clone(),
            run: self.run.clone(),
            command: "status".into(),
            expected: None,
            snapshot: None,
            target: None,
        }
    }
    pub(super) fn fork(&self, source: &str, expected: &str, snapshot: Option<String>) -> Manage {
        Manage {
            service: self.service.clone(),
            tenant: self.tenant.clone(),
            run: source.into(),
            command: "fork".into(),
            expected: Some(expected.into()),
            snapshot,
            target: Some(self.run.clone()),
        }
    }
    fn receipt_key(&self, state: &Records, key: &str) -> String {
        hash(
            json!([
                self.context_at(state.receipt_run.as_deref().unwrap_or(&self.run)),
                key
            ])
            .to_string()
            .as_bytes(),
        )
    }
}

#[cfg(feature = "realtime")]
impl Collection {
    pub(super) fn journey_path(&self, name: &str, fields: &BTreeSet<String>) -> Result<String> {
        if self.visibility != Visibility::Tenant
            || fields != &BTreeSet::from(["id".into(), "total_cents".into()])
            || !self.has("total_cents")
            || !self.hidden.is_disjoint(fields)
            || self.disabled.contains("get")
            || !self.read_scopes.is_empty()
        {
            return Err(DENIED);
        }
        Ok(self.path.as_deref().unwrap_or(name).into())
    }
}

#[cfg(feature = "realtime")]
impl Actor {
    pub(super) fn journey(service: &str, tenant: &str, run: &str, actor: &str) -> Self {
        Self {
            service: service.into(),
            tenant: tenant.into(),
            run: run.into(),
            name: actor.into(),
            subject: None,
            scopes: BTreeSet::new(),
            preview: true,
        }
    }
}

#[cfg(feature = "realtime")]
impl Model {
    pub(super) fn graphql_shop(&self) -> bool {
        let (Some(products), Some(orders)) = (
            self.collections.get("products"),
            self.collections.get("orders"),
        ) else {
            return false;
        };
        products.path.as_deref().is_none_or(|p| p == "products")
            && orders.path.as_deref().is_none_or(|p| p == "orders")
            && ["name", "price", "stock"]
                .iter()
                .all(|name| products.visible(name))
            && ["items", "total_cents"]
                .iter()
                .all(|name| orders.visible(name))
            && orders.checkout.as_ref().is_some_and(|c| {
                c.products == "products" && c.price == "price" && c.stock == "stock"
            })
    }
}
