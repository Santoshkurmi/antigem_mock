//! A saved collection remains an inert, reviewable project object. Local grants,
//! credentials, iteration inputs and observed responses are never serialized here.
use super::*;
use request::{Auth, Body};
use serde_json::Map;
pub(super) const BAD: Diagnostic = Diagnostic("collection_invalid");
pub(super) const CYCLE: Diagnostic = Diagnostic("collection_cycle");
pub(super) const SHADOW: Diagnostic = Diagnostic("collection_shadowed");
pub(super) const MISSING_VALUE: Diagnostic = Diagnostic("collection_value_missing");
pub(super) const VERSION: &str = "antigem.collection/v1";

#[derive(Deserialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Scheme {
    #[default]
    None,
    Basic,
    Key,
    Bearer,
    Refresh,
    Cookie,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Folder {
    id: String,
    title: String,
    parent: Option<String>,
    auth: Option<Scheme>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    description: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selector {
    pub source: String,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub index: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    pub select: Selector,
    pub equals: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Branch {
    pub when: Check,
    pub next: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub id: String,
    pub folder: Option<String>,
    pub auth: Option<Scheme>,
    pub request: Spec,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub wait_ms: u64,
    #[serde(default)]
    pub capture: BTreeMap<String, Selector>,
    #[serde(default)]
    pub checks: Vec<Check>,
    pub status: u16,
    pub next: Option<String>,
    pub branch: Option<Branch>,
    pub max_visits: Option<u8>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    examples: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Collection {
    schema: String,
    pub id: String,
    pub service: String,
    pub binding: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    auth: Scheme,
    #[serde(default)]
    pub variables: Variables,
    pub environments: BTreeMap<String, Variables>,
    #[serde(default)]
    folders: Vec<Folder>,
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub teardown: Vec<String>,
    pub start: String,
    pub steps: Vec<Step>,
}
pub(super) fn identifier(name: &str) -> bool {
    mock_core::session::name(name) && !mock_core::pack::sensitive(name) && !credentials_in(name)
}
fn tags(items: &[String]) -> bool {
    items.len() <= 16 && items.iter().all(|s| identifier(s))
}
fn safe_name(s: &str) -> bool {
    identifier(s)
        && !request::private_name(s)
        && !matches!(s, "auth" | "session" | "binding" | "run" | "iteration")
}
pub(super) fn variables(values: &Variables, alias: Option<&str>) -> Result<()> {
    if values.len() > 32 {
        return Err(LIMIT);
    }
    for (k, v) in values {
        if !safe_name(k) || Some(k.as_str()) == alias {
            return Err(SHADOW);
        }
        if v.len() > 2048 || v.contains("{{") || mock_core::pack::sensitive(v) || credentials_in(v)
        {
            return Err(BAD);
        }
    }
    Ok(())
}
pub(super) fn check_content(bytes: &[u8]) -> Result<()> {
    if !safe_result(bytes, &[]) {
        return Err(BAD);
    }
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .any(|w| {
            w.len() > 15
                && ["sk-", "ghp_", "akia", "aiza"]
                    .iter()
                    .any(|prefix| w.starts_with(prefix))
        })
    {
        return Err(BAD);
    }
    if [
        "authorization",
        "cookie:",
        "password",
        "api_key",
        "api-key",
        "private_key",
        "secret=",
        "token=",
        "mock-test-",
    ]
    .iter()
    .any(|key| text.contains(key))
    {
        return Err(BAD);
    }
    Ok(())
}
pub(super) fn literal(value: &Value) -> Result<()> {
    match value {
        Value::Object(entries) => {
            for (k, v) in entries {
                if credentials_in(k)
                    || mock_core::pack::sensitive(k)
                    || request::private_name(k)
                    || matches!(
                        k.to_lowercase().as_str(),
                        "script" | "command" | "executable" | "hooks" | "private_key"
                    )
                {
                    return Err(BAD);
                }
                literal(v)?
            }
        }
        Value::Array(rows) => {
            for row in rows {
                literal(row)?
            }
        }
        Value::String(s) if mock_core::pack::sensitive(s) || credentials_in(s) => return Err(BAD),
        _ => (),
    }
    Ok(())
}
fn selector(s: &Selector) -> Result<()> {
    if s.field.len() > 160 || s.index > 63 || s.field.split('.').any(request::private_name) {
        return Err(BAD);
    }
    match s.source.as_str() {
        "json" | "event" if s.field.is_empty() || s.field.split('.').all(identifier) => Ok(()),
        "header" | "variable" if identifier(&s.field) => Ok(()),
        "status" if s.field.is_empty() => Ok(()),
        _ => Err(BAD),
    }
}
fn edges(step: &Step) -> impl Iterator<Item = &str> {
    step.next
        .iter()
        .map(String::as_str)
        .chain(step.branch.iter().map(|b| b.next.as_str()))
}
impl Collection {
    pub fn step(&self, id: &str) -> Result<&Step> {
        self.steps.iter().find(|s| s.id == id).ok_or(BAD)
    }
    pub fn auth(&self, s: &Step) -> Result<Scheme> {
        let mut current = s.folder.as_deref();
        let mut scheme = s.auth;
        let mut seen = BTreeSet::new();
        while let Some(id) = current {
            if !seen.insert(id) {
                return Err(CYCLE);
            }
            let folder = self.folders.iter().find(|f| f.id == id).ok_or(BAD)?;
            scheme = scheme.or(folder.auth);
            current = folder.parent.as_deref();
        }
        Ok(scheme.unwrap_or(self.auth))
    }
    fn walk<'a>(
        &'a self,
        id: &'a str,
        seen: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
    ) -> Result<()> {
        if let Some(pos) = path.iter().position(|p| *p == id) {
            if path[pos..]
                .iter()
                .any(|p| self.step(p).is_ok_and(|s| s.max_visits.is_none()))
            {
                return Err(CYCLE);
            }
            return Ok(());
        }
        if !seen.insert(id) {
            return Ok(());
        }
        path.push(id);
        for next in edges(self.step(id)?) {
            self.walk(next, seen, path)?
        }
        path.pop();
        Ok(())
    }
    fn validate(&self) -> Result<()> {
        if self.schema != VERSION
            || !identifier(&self.id)
            || !identifier(&self.service)
            || self.binding.as_deref().is_some_and(|s| !safe_name(s))
            || self.steps.is_empty()
            || self.steps.len() > 48
            || self.folders.len() > 16
            || self.environments.is_empty()
            || self.environments.len() > 16
            || self.description.len() > 2048
            || !tags(&self.tags)
        {
            return Err(BAD);
        }
        let alias = self.binding.as_deref();
        variables(&self.variables, alias)?;
        let mut folder_ids = BTreeSet::new();
        for f in &self.folders {
            if !identifier(&f.id)
                || f.title.is_empty()
                || f.title.len() > 128
                || f.description.len() > 2048
                || !tags(&f.tags)
                || !folder_ids.insert(&f.id)
            {
                return Err(BAD);
            }
            let mut current = Some(f);
            for _ in 0..=self.folders.len() {
                let Some(name) = current.and_then(|v| v.parent.as_deref()) else {
                    current = None;
                    break;
                };
                current = Some(self.folders.iter().find(|x| x.id == name).ok_or(BAD)?);
            }
            if current.is_some() {
                return Err(CYCLE);
            }
        }
        for (k, v) in &self.environments {
            if !identifier(k) {
                return Err(BAD);
            }
            variables(v, alias)?
        }
        let mut ids = BTreeSet::new();
        let mut captures = BTreeSet::new();
        for s in &self.steps {
            if !identifier(&s.id)
                || !ids.insert(&s.id)
                || s.description.len() > 2048
                || !tags(&s.tags)
                || s.examples.len() > 4
                || s.max_visits.is_some_and(|n| !(1..=12).contains(&n))
                || s.wait_ms > 30000
                || s.capture.len() > 12
                || s.checks.len() > 20
                || s.depends.len() > 16
                || !(100..=599).contains(&s.status)
            {
                return Err(BAD);
            }
            if self.auth(s)? != Scheme::None && alias.is_none() {
                return Err(BAD);
            }
            let req = &s.request;
            if !req.url.starts_with('/')
                || req.url.starts_with("//")
                || req.url.contains(['#', '\\'])
                || req.url.len() > 4096
                || req.url.split('/').any(|t| matches!(t, "." | ".."))
                || !matches!(
                    req.method.as_str(),
                    "GET" | "HEAD" | "OPTIONS" | "POST" | "PUT" | "PATCH" | "DELETE"
                )
                || matches!(req.method.as_str(), "GET" | "HEAD" | "OPTIONS")
                    && !matches!(req.body, Body::Empty)
                || !matches!(req.auth, Auth::None)
                || req.keep
                || req.key_id.is_some()
                || !req.cookies.is_empty()
                || !(20..=30000).contains(&req.timeout_ms)
            {
                return Err(BAD);
            }
            if let Some((_, q)) = req.url.split_once('?')
                && form_urlencoded::parse(q.as_bytes())
                    .any(|(name, v)| request::private_name(&name) || mock_core::pack::sensitive(&v))
            {
                return Err(BAD);
            }
            for (name, value) in &req.headers {
                request::ordinary_header(name).map_err(|_| BAD)?;
                if value.contains(['\r', '\n']) {
                    return Err(BAD);
                }
            }
            if let Body::Raw { media, .. } | Body::Binary { media, .. } = &req.body {
                request::mime(media).map_err(|_| BAD)?;
            }
            for (k, _) in req.headers.iter().chain(&req.query) {
                if request::private_name(k)
                    || matches!(
                        k.to_ascii_lowercase().as_str(),
                        "x-mock-run"
                            | "x-mock-actor"
                            | "x-mock-version"
                            | "idempotency-key"
                            | "host"
                            | "connection"
                            | "upgrade"
                            | "origin"
                            | "content-length"
                            | "transfer-encoding"
                            | "content-type"
                    )
                {
                    return Err(BAD);
                }
            }
            if let Body::Form { fields } = &req.body
                && fields.iter().any(|(k, _)| request::private_name(k))
            {
                return Err(BAD);
            }
            match &req.body {
                Body::Binary { base64, .. } => {
                    check_content(&STANDARD.decode(base64).map_err(|_| BAD)?)?
                }
                Body::Raw { value, .. } | Body::Text { value } => check_content(value.as_bytes())?,
                Body::Multipart { parts } => {
                    for part in parts {
                        if request::private_name(&part.name) {
                            return Err(BAD);
                        }
                        match (&part.base64, &part.value) {
                            (Some(b), None) => {
                                check_content(&STANDARD.decode(b).map_err(|_| BAD)?)?
                            }
                            (None, Some(t)) => check_content(t.as_bytes())?,
                            _ => return Err(BAD),
                        }
                    }
                }
                _ => (),
            }
            variables(&req.variables, alias)?;
            for (k, v) in &s.capture {
                if !safe_name(k) || Some(k.as_str()) == alias || !captures.insert(k) {
                    return Err(SHADOW);
                }
                selector(v)?
            }
            for check in s.checks.iter().chain(s.branch.iter().map(|b| &b.when)) {
                selector(&check.select)?
            }
            for dep in &s.depends {
                if *dep == s.id || self.step(dep).is_err() {
                    return Err(BAD);
                }
            }
        }
        if captures.len() > 48 {
            return Err(LIMIT);
        }
        for vars in std::iter::once(&self.variables)
            .chain(self.environments.values())
            .chain(self.steps.iter().map(|s| &s.request.variables))
        {
            if vars.keys().any(|k| captures.contains(k)) {
                return Err(SHADOW);
            }
        }
        // A second path into a previously visited loop must not hide an
        // unbudgeted member. Check reachability from every such member.
        for node in self.steps.iter().filter(|n| n.max_visits.is_none()) {
            let mut search: Vec<_> = edges(node).collect();
            let mut visited = BTreeSet::new();
            while let Some(id) = search.pop() {
                if id == node.id {
                    return Err(CYCLE);
                }
                if visited.insert(id) {
                    search.extend(edges(self.step(id)?))
                }
            }
        }
        let mut seen = BTreeSet::new();
        self.walk(&self.start, &mut seen, &mut vec![])?;
        for phase in self.setup.iter().chain(&self.teardown) {
            if !seen.insert(phase.as_str()) || edges(self.step(phase)?).next().is_some() {
                return Err(BAD);
            }
        }
        if seen.len() != ids.len() {
            return Err(BAD);
        }
        // Dependencies are completion prerequisites, separate from bounded routing loops.
        let mut done = BTreeSet::new();
        for _ in 0..ids.len() {
            for s in &self.steps {
                if s.depends.iter().all(|k| done.contains(k)) {
                    done.insert(&s.id);
                }
            }
        }
        if done.len() != ids.len() {
            return Err(CYCLE);
        }
        Ok(())
    }
    pub fn resolved(&self, environment: &str, iteration: &Variables) -> Result<(Variables, Value)> {
        let env = self.environments.get(environment).ok_or(BAD)?;
        variables(iteration, self.binding.as_deref())?;
        let mut out = Variables::new();
        let mut sources = Map::new();
        for (name, vars) in [
            ("collection", &self.variables),
            ("environment", env),
            ("iteration", iteration),
        ] {
            for (k, v) in vars {
                out.insert(k.clone(), v.clone());
                sources.insert(k.clone(), json!(name));
            }
        }
        for s in &self.steps {
            if s.capture.keys().any(|k| out.contains_key(k)) {
                return Err(SHADOW);
            }
            let raw = json!(s.request).to_string();
            let mut rest = raw.as_str();
            while let Some((_, tail)) = rest.split_once("{{") {
                let (name, next) = tail.split_once("}}").ok_or(BAD)?;
                if !s.request.variables.contains_key(name)
                    && !out.contains_key(name)
                    && !self
                        .steps
                        .iter()
                        .any(|step| step.capture.contains_key(name))
                {
                    return Err(MISSING_VALUE);
                }
                rest = next;
            }
        }
        Ok((out, Value::Object(sources)))
    }
}

pub(super) fn compile(raw: &Value) -> Result<Collection> {
    if raw.to_string().len() > 131072 {
        return Err(LIMIT);
    }
    let c: Collection = serde_json::from_value(raw.clone()).map_err(|_| BAD)?;
    c.validate()?;
    let mut public = raw.clone();
    for row in public["steps"].as_array_mut().ok_or(BAD)? {
        let r = &mut row["request"];
        r["url"] = json!(r["url"].as_str().ok_or(BAD)?.strip_prefix('/').ok_or(BAD)?);
        // Binary content was decoded and screened above. A long base64 word
        // is not by itself evidence of a credential.
        if let Some(value) = r.pointer_mut("/body/base64") {
            *value = Value::Null;
        }
        if let Some(parts) = r.pointer_mut("/body/parts").and_then(Value::as_array_mut) {
            for part in parts {
                if let Some(v) = part.get_mut("base64") {
                    *v = Value::Null;
                }
            }
        }
        // Empty auth and cookie fields are optional syntax, never portable proofs.
        if r["cookies"].as_array().is_some_and(Vec::is_empty) {
            r.as_object_mut().unwrap().remove("cookies");
        }
    }
    literal(&public)?;
    Ok(c)
}
