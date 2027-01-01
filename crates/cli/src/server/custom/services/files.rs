//! Portable project definitions. The host chooses a trusted parent directory.
//! A client supplies identifiers, never filenames or executable content.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const IO: Diagnostic = Diagnostic("project_io");
const BAD_FILE: Diagnostic = Diagnostic("invalid_project_file");
const REF: Diagnostic = Diagnostic("project_reference");
const DIRTY: Diagnostic = Diagnostic("project_source_changed");
const EXISTS: Diagnostic = Diagnostic("project_conflict");
const RECOVER: Diagnostic = Diagnostic("project_recovery_required");
const DENIED: Diagnostic = Diagnostic("project_path_denied");
const MAX_FILES: usize = 96;
const LIMIT_BYTES: usize = 512 * 1024;
const FOLDERS: [&str; 3] = ["services", "collections", "tests"];
const SCHEMA: &str = "antigem.project/v1";
type Items = BTreeMap<String, Value>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    id: String,
    revision: u64,
    digest: String,
    receipt: String,
    migrations: Vec<String>,
    files: BTreeMap<String, Vec<String>>,
}

struct Tree {
    manifest: Manifest,
    objects: BTreeMap<String, Items>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    id: String,
    service: String,
    method: String,
    path: String,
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    request: String,
    status: u16,
    json: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Patch {
    Put {
        kind: String,
        value: Value,
    },
    Remove {
        kind: String,
        id: String,
    },
    Rename {
        kind: String,
        id: String,
        to: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    #[serde(rename = "project_capabilities")]
    Capabilities {},
    ProjectCreate {
        slot: String,
        starter: Option<String>,
        project: Option<Value>,
    },
    ProjectOpen {
        slot: String,
    },
    ProjectValidate {
        slot: String,
    },
    ProjectRead {
        slot: String,
        kind: String,
        id: String,
    },
    ProjectClone {
        slot: String,
        to: String,
        expected: u64,
    },
    ProjectDraft {
        slot: String,
        expected: u64,
        changes: Vec<Patch>,
    },
    ProjectSave {
        slot: String,
        expected: u64,
        changes: Vec<Patch>,
        reviewed: String,
    },
    ProjectRecover {
        slot: String,
    },
}

fn identifier(name: &str) -> Result<()> {
    if !safe(name)
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "con" | "prn" | "aux" | "nul"
        )
        || (name.len() == 4
            && matches!(&name[..3].to_ascii_lowercase()[..], "com" | "lpt")
            && name.as_bytes()[3].is_ascii_digit())
    {
        return Err(DENIED);
    }
    Ok(())
}

// Route and client targets have a leading slash by design. Exempt only the
// syntactic prefix in these two positions. Fixture values receive full screening.
fn screen_object(group: &str, value: &Value) -> Result<()> {
    if group == "collections" && value["schema"] == "antigem.collection/v1" {
        return crate::server::client::collection::portable(value);
    }
    let mut row = value.clone();
    fn target(value: &mut Value) -> Result<()> {
        let path = value.get_mut("path").ok_or(BAD_FILE)?;
        let raw = path.as_str().ok_or(BAD_FILE)?;
        if raw.starts_with("//")
            || raw.contains(['\\', '#'])
            || raw.to_ascii_lowercase().starts_with("/home/")
        {
            return Err(BAD_FILE);
        }
        *path = json!(raw.strip_prefix('/').ok_or(BAD_FILE)?);
        Ok(())
    }
    if group == "services" && row["kind"] == "socket" {
        target(row.get_mut("config").ok_or(BAD_FILE)?)?;
    }
    if group == "collections" {
        target(&mut row)?;
    } else if group == "services" && row["kind"] == "http" {
        for route in row
            .pointer_mut("/document/routes")
            .and_then(Value::as_array_mut)
            .ok_or(BAD_FILE)?
        {
            target(route)?;
        }
    }
    // Exempt only validated schema pointers. Check literal operands and
    // defaults as user data even when adjacent to a pointer.
    if group == "services"
        && let Some(defs) = row.get_mut("contracts").and_then(Value::as_object_mut)
    {
        for spec in defs.values_mut() {
            if let Some(table) = spec.get_mut("coerce").and_then(Value::as_object_mut) {
                if !table.keys().all(|k| contracts::pointer(k)) {
                    return Err(BAD_FILE);
                }
                for v in table.values() {
                    screen(v)?
                }
                table.clear();
            }
            if let Some(rules) = spec.get_mut("checks").and_then(Value::as_array_mut) {
                for rule in rules {
                    for field in ["/path", "/right", "/when/path"] {
                        if let Some(p) = rule.pointer_mut(field) {
                            if !p.as_str().is_some_and(contracts::pointer) {
                                return Err(BAD_FILE);
                            }
                            *p = Value::Null;
                        }
                    }
                }
            }
        }
    }
    // This enum spelling overlaps a secret marker. Keep the exception
    // limited to the declared scheme fields. The original value is validated.
    if group == "services"
        && let Some(rules) = row
            .pointer_mut("/identity/routes")
            .and_then(Value::as_object_mut)
    {
        for policy in rules.values_mut() {
            if let Some(items) = policy.get_mut("schemes").and_then(Value::as_array_mut) {
                for scheme in items.iter_mut().filter(|v| **v == "api_key") {
                    *scheme = json!("api");
                }
            }
        }
    }
    if group == "collections"
        && row
            .pointer("/principal/scheme")
            .is_some_and(|x| x == "api_key")
    {
        row["principal"]["scheme"] = json!("api");
    }
    screen(&row)
}
pub(super) fn screen(v: &Value) -> Result<()> {
    match v {
        Value::Object(items) => {
            for (k, v) in items {
                if mock_core::pack::sensitive(k)
                    || matches!(
                        k.to_ascii_lowercase().as_str(),
                        "authorization"
                            | "cookie"
                            | "set-cookie"
                            | "api_key"
                            | "password"
                            | "secret"
                            | "token"
                            | "credentials"
                            | "private_key"
                            | "access_token"
                            | "refresh_token"
                            | "script"
                            | "command"
                            | "executable"
                            | "hooks"
                    )
                {
                    return Err(BAD_FILE);
                }
                screen(v)?;
            }
        }
        Value::Array(items) => {
            for v in items {
                screen(v)?
            }
        }
        Value::String(s) if mock_core::pack::sensitive(s) => return Err(BAD_FILE),
        _ => (),
    }
    Ok(())
}

fn from<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|_| BAD_FILE)
}

fn value_id(v: &Value) -> Result<&str> {
    let id = v["id"].as_str().ok_or(BAD_FILE)?;
    identifier(id)?;
    Ok(id)
}

impl Tree {
    fn new(input: Option<Value>) -> Result<Self> {
        let starter = input.is_none();
        let source = match input {
            Some(v) => v,
            None => decode(
                include_bytes!("../../../../../../examples/services.json"),
                Format::Json,
            )?,
        };
        let plan = Plan::compile(from(&source)?)?;
        let mut objects = BTreeMap::from(FOLDERS.map(|k| (k.to_owned(), Items::new())));
        let services = objects.get_mut("services").unwrap();
        for s in source["services"].as_array().ok_or(BAD_FILE)? {
            services.insert(value_id(s)?.to_owned(), s.clone());
        }
        if starter {
            objects.get_mut("collections").unwrap().insert("stock".into(),json!({
                "id":"stock","service":"inventory","method":"GET","path":"/items/p2?region=north","account":"default"
            }));
            objects.get_mut("tests").unwrap().insert("available".into(),json!({
                "id":"available","request":"stock","status":200,"json":{"item":"p2","available":true}
            }));
        }
        let manifest = Manifest {
            schema: SCHEMA.into(),
            id: plan.source.id,
            revision: 1,
            digest: String::new(),
            receipt: String::new(),
            migrations: vec![],
            files: BTreeMap::new(),
        };
        let mut tree = Tree { manifest, objects };
        tree.refresh()?;
        Ok(tree)
    }

    fn starter(id: &str) -> Result<Self> {
        let mut source = starters::get(id)?;
        let mut tree = Self::new(Some(source["project"].take()))?;
        for (group, field) in [
            ("collections", "request"),
            ("collections", "collection"),
            ("tests", "test"),
        ] {
            let row = source[field].take();
            let id = value_id(&row)?.to_owned();
            if tree
                .objects
                .get_mut(group)
                .ok_or(REF)?
                .insert(id, row)
                .is_some()
            {
                return Err(COLLISION);
            }
        }
        tree.refresh()?;
        if tree.test()?["passed"] != true {
            return Err(BAD_FILE);
        }
        Ok(tree)
    }
    fn project(&self) -> Value {
        json!({"schema":"antigem.services/v1","id":self.manifest.id,
            "services":self.objects["services"].values().collect::<Vec<_>>()})
    }
    fn digest(&self) -> String {
        hash(
            json!([SCHEMA, self.manifest.id, self.objects])
                .to_string()
                .as_bytes(),
        )
    }
    fn inventory(&self) -> BTreeMap<String, Vec<String>> {
        self.objects
            .iter()
            .map(|(k, items)| (k.clone(), items.keys().cloned().collect()))
            .collect()
    }
    fn refresh(&mut self) -> Result<()> {
        self.validate()?;
        self.manifest.files = self.inventory();
        self.manifest.digest = self.digest();
        self.manifest.receipt = hash(
            json!([SCHEMA, self.manifest.revision, self.manifest.digest])
                .to_string()
                .as_bytes(),
        );
        Ok(())
    }
    fn summary(&self) -> Value {
        json!({"id":self.manifest.id,"revision":self.manifest.revision,"digest":self.manifest.digest,
        "receipt":self.manifest.receipt,"files":self.manifest.files})
    }
    fn validate(&self) -> Result<Plan> {
        let manifest = &self.manifest;
        if manifest.schema != SCHEMA || !manifest.migrations.is_empty() || manifest.revision == 0 {
            return Err(BAD_FILE);
        }
        identifier(&manifest.id)?;
        let mut count = 0;
        for (group, entries) in &self.objects {
            let mut names = BTreeSet::new();
            for (id, v) in entries {
                count += 1;
                if id != value_id(v)? || !names.insert(id.to_ascii_lowercase()) {
                    return Err(COLLISION);
                }
                screen_object(group, v)?;
            }
        }
        if count > MAX_FILES {
            return Err(LIMIT);
        }
        let bytes = json!(self.objects).to_string();
        if bytes.len() > LIMIT_BYTES {
            return Err(LIMIT);
        }
        decode(bytes.as_bytes(), Format::Json)?;
        let plan = Plan::compile(from(&self.project())?)?;
        for row in self.objects["collections"].values() {
            if row["schema"] == "antigem.collection/v1" {
                if !matches!(
                    plan.lookup(row["service"].as_str().ok_or(REF)?),
                    Some(Service::Http { .. })
                ) {
                    return Err(REF);
                }
                continue;
            }
            let req: Request = from(row)?;
            if !matches!(plan.lookup(&req.service), Some(Service::Http { .. }))
                || !req.path.starts_with('/')
                || req.path.starts_with("//")
                || req.path.contains(['#', '\\'])
                || req.path.len() > 8192
                || !safe(&req.account)
                || !http::known(&req.method)
                || (req.body.is_some()
                    && !matches!(req.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE"))
            {
                return Err(REF);
            }
            req.target()?;
            if let Some(f) = &req.fixture {
                f.data()?;
                if req.body.is_some()
                    || req.raw.is_some()
                    || req.base64.is_some()
                    || req.content_type.is_some()
                {
                    return Err(BAD_FILE);
                }
            }
            http::sample_headers(&req.headers, req.content_type.as_deref())?;
            if [&req.raw, &req.base64]
                .iter()
                .filter(|v| v.is_some())
                .count()
                + usize::from(req.body.is_some())
                > 1
            {
                return Err(BAD_FILE);
            }
        }
        for row in self.objects["tests"].values() {
            let case: Case = from(row)?;
            if self.objects["collections"]
                .get(&case.request)
                .is_none_or(|v| v["schema"] == "antigem.collection/v1")
                || !(100..=599).contains(&case.status)
            {
                return Err(REF);
            }
        }
        Ok(plan)
    }
    fn test(&self) -> Result<Value> {
        let plan = self.validate()?;
        let mut cases = vec![];
        for row in self.objects["tests"].values() {
            let case: Case = from(row)?;
            let req: Request = from(&self.objects["collections"][&case.request])?;
            let target = req.target()?.to_string();
            let sample = Sample {
                target,
                method: req.method,
                account: req.account,
                body: req.body,
                raw: req.raw,
                base64: req.base64,
                fixture: req.fixture,
                principal: req.principal,
                timeline: req.timeline,
                headers: req.headers,
                content_type: req.content_type,
            };
            let passed = sample.evaluate(&plan).is_ok_and(|result| {
                result.status == case.status
                    && if result.mime == "text/plain" {
                        case.json
                            .as_str()
                            .is_some_and(|v| v.as_bytes() == result.payload)
                    } else {
                        result.mime == "application/json"
                            && serde_json::from_slice::<Value>(&result.payload)
                                .is_ok_and(|v| v == case.json)
                    }
            });
            cases.push(json!({"id":case.id,"request":req.id,"passed":passed}));
        }
        Ok(
            json!({"summary":self.summary(),"passed":cases.iter().all(|c|c["passed"]==true),"cases":cases}),
        )
    }

    fn patch(&mut self, changes: Vec<Patch>) -> Result<Vec<String>> {
        if changes.is_empty() || changes.len() > 64 {
            return Err(LIMIT);
        }
        let mut changed = BTreeSet::new();
        for patch in changes {
            match patch {
                Patch::Put { kind, value } => {
                    let id = value_id(&value)?.to_owned();
                    changed.insert(format!("{kind}/{id}"));
                    self.objects
                        .get_mut(&kind)
                        .ok_or(BAD_FILE)?
                        .insert(id, value);
                }
                Patch::Remove { kind, id } => {
                    self.objects
                        .get_mut(&kind)
                        .ok_or(BAD_FILE)?
                        .remove(&id)
                        .ok_or(REF)?;
                    changed.insert(format!("{kind}/{id}"));
                }
                Patch::Rename { kind, id, to } => {
                    identifier(&to)?;
                    let items = self.objects.get_mut(&kind).ok_or(BAD_FILE)?;
                    let mut source = items.remove(&id).ok_or(REF)?;
                    if items.contains_key(&to) {
                        return Err(COLLISION);
                    }
                    source["id"] = json!(to);
                    items.insert(to.clone(), source);
                    changed.insert(format!("{kind}/{id}"));
                    changed.insert(format!("{kind}/{to}"));
                    let dependency = match kind.as_str() {
                        "services" => Some(("collections", "service")),
                        "collections" => Some(("tests", "request")),
                        _ => None,
                    };
                    if let Some((group, field)) = dependency {
                        for (key, item) in self.objects.get_mut(group).unwrap() {
                            if item[field] == id {
                                item[field] = json!(to);
                                changed.insert(format!("{group}/{key}"));
                            }
                        }
                    }
                }
            }
        }
        self.manifest.revision = self.manifest.revision.checked_add(1).ok_or(LIMIT)?;
        self.refresh()?;
        for (objects, field, dependency) in [
            ("collections", "service", "services"),
            ("tests", "request", "collections"),
        ] {
            for (id, row) in &self.objects[objects] {
                let parent = row[field].as_str().ok_or(REF)?;
                if changed.contains(&format!("{dependency}/{parent}")) {
                    changed.insert(format!("{objects}/{id}"));
                }
            }
        }
        Ok(changed.into_iter().collect())
    }
}
impl Request {
    fn target(&self) -> Result<Uri> {
        format!("{PREFIX}{}{}", self.service, self.path)
            .parse()
            .map_err(|_| REF)
    }
}

fn check_dir(p: &Path) -> Result<()> {
    if fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
        Ok(())
    } else {
        Err(DENIED)
    }
}
fn present(p: &Path) -> Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(_) => Err(DENIED),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(IO),
    }
}
fn check_entries(p: &Path, names: BTreeSet<String>) -> Result<()> {
    check_dir(p)?;
    let mut missing = names;
    for entry in fs::read_dir(p).map_err(|_| IO)? {
        let entry = entry.map_err(|_| IO)?;
        if !missing.remove(entry.file_name().to_str().ok_or(DENIED)?) {
            return Err(DENIED);
        }
    }
    if missing.is_empty() { Ok(()) } else { Err(REF) }
}
fn read(p: &Path, budget: &mut usize) -> Result<Value> {
    let m = fs::symlink_metadata(p).map_err(|_| IO)?;
    if !m.is_file() {
        return Err(DENIED);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if m.nlink() != 1 || m.permissions().mode() & 0o111 != 0 {
            return Err(DENIED);
        }
    }
    let mut bytes = Vec::new();
    File::open(p)
        .map_err(|_| IO)?
        .take(*budget as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| IO)?;
    *budget = budget.checked_sub(bytes.len()).ok_or(LIMIT)?;
    decode(&bytes, Format::Json)
}
fn write_new(path: &Path, value: Value) -> Result<()> {
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path).map_err(|_| IO)?;
    let bytes = serde_json::to_vec_pretty(&value).map_err(|_| BAD_FILE)?;
    f.write_all(&bytes)
        .and_then(|_| f.write_all(b"\n"))
        .and_then(|_| f.sync_all())
        .map_err(|_| IO)
}
fn sync_dir(path: &Path) -> Result<()> {
    File::open(path).and_then(|f| f.sync_all()).map_err(|_| IO)
}

impl Tree {
    fn read(root: &Path) -> Result<Self> {
        // Git omits empty directories. Only allow absent optional groups if
        // the validated manifest also declares no entries in those groups.
        let mut allowed = BTreeSet::from(["project.json".to_owned(), "services".to_owned()]);
        for group in ["collections", "tests"] {
            if present(&root.join(group))? {
                allowed.insert(group.into());
            }
        }
        check_entries(root, allowed)?;
        let mut budget = 2 * LIMIT_BYTES;
        let manifest: Manifest = from(&read(&root.join("project.json"), &mut budget)?)?;
        if manifest.schema != SCHEMA
            || manifest.files.len() != 3
            || manifest.files.values().map(Vec::len).sum::<usize>() > MAX_FILES
        {
            return Err(BAD_FILE);
        }
        let mut objects = BTreeMap::new();
        for kind in FOLDERS {
            let names = manifest.files.get(kind).ok_or(BAD_FILE)?;
            let dir = root.join(kind);
            for name in names {
                identifier(name)?
            }
            if names.is_empty() && !present(&dir)? {
                objects.insert(kind.into(), Items::new());
                continue;
            }
            check_entries(&dir, names.iter().map(|n| format!("{n}.json")).collect())?;
            let mut values = Items::new();
            for name in names {
                let data = read(&dir.join(format!("{name}.json")), &mut budget)?;
                if values.insert(name.clone(), data).is_some() {
                    return Err(COLLISION);
                }
            }
            objects.insert(kind.into(), values);
        }
        let mut tree = Self { manifest, objects };
        let original = json!(tree.manifest);
        tree.refresh()?;
        if original != json!(tree.manifest) {
            return Err(DIRTY);
        }
        Ok(tree)
    }
    fn stage(&self, root: &Path) -> Result<()> {
        let mut dir = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dir.mode(0o700);
        }
        dir.create(root).map_err(|_| IO)?;
        for (kind, objects) in &self.objects {
            let dir = root.join(kind);
            fs::create_dir(&dir).map_err(|_| IO)?;
            for (id, value) in objects {
                write_new(&dir.join(format!("{id}.json")), value.clone())?
            }
            sync_dir(&dir)?;
        }
        write_new(&root.join("project.json"), json!(self.manifest))?;
        sync_dir(root)?;
        if Self::read(root)?.summary() != self.summary() {
            return Err(DIRTY);
        }
        Ok(())
    }
    fn delete_checked(root: &Path, receipt: &str) -> Result<()> {
        let saved = Self::read(root)?;
        if saved.manifest.receipt != receipt {
            return Err(DIRTY);
        }
        for (kind, names) in &saved.manifest.files {
            let dir = root.join(kind);
            for name in names {
                fs::remove_file(dir.join(format!("{name}.json"))).map_err(|_| IO)?
            }
            if present(&dir)? {
                fs::remove_dir(dir).map_err(|_| IO)?
            };
        }
        fs::remove_file(root.join("project.json"))
            .and_then(|_| fs::remove_dir(root))
            .map_err(|_| IO)
    }
}

/// Only a trusted launcher may bind a local parent. The contents of a project
/// never name a host path. Serialize cooperating writers using a directory lock.
pub struct Folder {
    path: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
}

struct Slot<'a> {
    parent: &'a Path,
    live: PathBuf,
    pending: PathBuf,
    prior: PathBuf,
}

impl Slot<'_> {
    fn clean(&self) -> Result<()> {
        if present(&self.prior)? || present(&self.pending)? {
            return Err(RECOVER);
        }
        Ok(())
    }
    fn load(&self) -> Result<Tree> {
        self.clean()?;
        Tree::read(&self.live)
    }
    fn save(&self, tree: &Tree, prior: Option<&str>) -> Result<Value> {
        self.clean()?;
        if present(&self.live)? != prior.is_some() {
            return Err(EXISTS);
        }
        tree.stage(&self.pending)?;
        sync_dir(self.parent)?;
        if let Some(receipt) = prior {
            if Tree::read(&self.live)?.manifest.receipt != receipt {
                return Err(DIRTY);
            }
            fs::rename(&self.live, &self.prior).map_err(|_| RECOVER)?;
            sync_dir(self.parent)?;
        }
        if present(&self.live)? {
            return Err(EXISTS);
        }
        fs::rename(&self.pending, &self.live).map_err(|_| RECOVER)?;
        sync_dir(self.parent)?;
        if let Some(receipt) = prior {
            Tree::delete_checked(&self.prior, receipt)?;
            sync_dir(self.parent)?;
        }
        Ok(tree.summary())
    }
    fn recover(&self) -> Result<Value> {
        let mut retained = Vec::new();
        if !present(&self.live)? && present(&self.prior)? {
            Tree::read(&self.prior)?;
            fs::rename(&self.prior, &self.live).map_err(|_| RECOVER)?;
            sync_dir(self.parent)?;
        }
        for path in [&self.pending, &self.prior] {
            if present(path)? {
                let name = crate::server::auth::random_id("recovered-")?;
                let target = self.parent.join(&name);
                if present(&target)? {
                    return Err(EXISTS);
                }
                let complete = Tree::read(path).is_ok();
                fs::rename(path, target).map_err(|_| RECOVER)?;
                sync_dir(self.parent)?;
                retained.push(json!({"slot":name,"complete":complete}));
            }
        }
        let active = if present(&self.live)? {
            Tree::read(&self.live)?.summary()
        } else {
            Value::Null
        };
        Ok(json!({"live":active,"retained":retained}))
    }
}

impl Folder {
    pub fn open(root: &Path) -> Result<Self> {
        check_dir(root)?;
        let path = root.canonicalize().map_err(|_| DENIED)?;
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            let m = path.metadata().map_err(|_| IO)?;
            (m.dev(), m.ino())
        };
        Ok(Self {
            path,
            #[cfg(unix)]
            identity,
        })
    }
    fn slot(&self, name: &str) -> Result<Slot<'_>> {
        identifier(name)?;
        Ok(Slot {
            parent: &self.path,
            live: self.path.join(name),
            pending: self.path.join(format!(".{name}.pending")),
            prior: self.path.join(format!(".{name}.prior")),
        })
    }
    fn lock(&self) -> Result<File> {
        check_dir(&self.path)?;
        let f = File::open(&self.path).map_err(|_| IO)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = f.metadata().map_err(|_| IO)?;
            if (m.dev(), m.ino()) != self.identity {
                return Err(DENIED);
            }
        }
        f.try_lock().map_err(|_| EXISTS)?;
        Ok(f)
    }
    pub fn execute(&self, input: &[u8]) -> Result<Value> {
        let command: Command = parse(input, Format::Json)?;
        let _guard = self.lock()?;
        match command {
            Command::Capabilities {} => Ok(
                json!({"schema":SCHEMA,"formats":["antigem.services/v1","antigem.routes/v1","antigem.routes/v2","antigem.collection/v1"],"folders":FOLDERS,"starters":starters::list()?,
                "limits":{"objects":MAX_FILES,"bytes":LIMIT_BYTES,"changes":64},"live":false,
                "operations":{"read":["project_open","project_read","project_draft","project_validate","project_capabilities"],
                    "write":["project_create","project_save","project_recover","project_clone"]}}),
            ),
            Command::ProjectCreate {
                slot,
                project,
                starter,
            } => {
                let tree = match (starter.as_deref(), project) {
                    (None, v) => Tree::new(v)?,
                    (Some("store"), None) => Tree::new(Some(decode(
                        include_bytes!("../../../../../../examples/service-data.json"),
                        Format::Json,
                    )?))?,
                    (Some(name), None) => Tree::starter(name)?,
                    _ => return Err(BAD_FILE),
                };
                self.slot(&slot)?.save(&tree, None)
            }
            Command::ProjectOpen { slot } => {
                let tree = self.slot(&slot)?.load()?;
                Ok(json!({"summary":tree.summary(),"project":tree.project()}))
            }
            Command::ProjectValidate { slot } => self.slot(&slot)?.load()?.test(),
            Command::ProjectRead { slot, kind, id } => {
                let tree = self.slot(&slot)?.load()?;
                let data = tree
                    .objects
                    .get(&kind)
                    .and_then(|items| items.get(&id))
                    .ok_or(REF)?;
                Ok(json!({"revision":tree.manifest.revision,"value":data}))
            }
            Command::ProjectClone { slot, to, expected } => {
                let tree = self.slot(&slot)?.load()?;
                if tree.manifest.revision != expected {
                    return Err(EXISTS);
                }
                self.slot(&to)?.save(&tree, None)
            }
            Command::ProjectDraft {
                slot,
                expected,
                changes,
            } => self.edit(&slot, expected, changes, None),
            Command::ProjectSave {
                slot,
                expected,
                changes,
                reviewed,
            } => self.edit(&slot, expected, changes, Some(reviewed)),
            Command::ProjectRecover { slot } => self.slot(&slot)?.recover(),
        }
    }
    fn edit(
        &self,
        name: &str,
        expected: u64,
        changes: Vec<Patch>,
        approval: Option<String>,
    ) -> Result<Value> {
        let slot = self.slot(name)?;
        let mut tree = slot.load()?;
        if tree.manifest.revision != expected {
            return Err(EXISTS);
        }
        let prior = tree.manifest.receipt.clone();
        let impact = tree.patch(changes)?;
        let review = hash(
            json!([name, prior, tree.manifest.receipt, impact])
                .to_string()
                .as_bytes(),
        );
        if let Some(approved) = approval {
            if approved != review {
                return Err(REVIEW);
            }
            slot.save(&tree, Some(&prior))
        } else {
            Ok(
                json!({"impact":impact,"review":review,"summary":tree.summary(),"validation":tree.test()?}),
            )
        }
    }
}

pub(in crate::server) async fn control(s: &State, bytes: Vec<u8>) -> Reply {
    let Some(root) = s.service_root.clone() else {
        return error(404, "unknown_route");
    };
    match tokio::task::spawn_blocking(move || root.execute(&bytes)).await {
        Ok(Ok(out)) => json_reply(200, out),
        Ok(Err(d)) if matches!(d, EXISTS | DIRTY | RECOVER) => error(409, d.0),
        Ok(Err(d)) => failure(d),
        Err(_) => error(500, "project_worker"),
    }
}

// Reuse the same manifest, validators and object layout as project_open.
// Storage revisions and workspace receipts never move into a new design.
impl Tree {
    fn portable(&self) -> Result<BTreeMap<String, String>> {
        let format = |v: &Value| -> Result<String> {
            Ok(serde_json::to_string_pretty(v).map_err(|_| BAD_FILE)? + "\n")
        };
        let mut files = BTreeMap::from([(
            "design/project.json".to_owned(),
            format(&json!(self.manifest))?,
        )]);
        for (kind, items) in &self.objects {
            for (key, data) in items {
                files.insert(format!("design/{kind}/{key}.json"), format(data)?);
            }
        }
        Ok(files)
    }
}

pub(super) fn portable(
    project: Value,
    slot: Option<&str>,
    folder: Option<&Folder>,
) -> Result<(BTreeMap<String, String>, Plan)> {
    let mut tree = Tree::new(Some(project))?;
    if let Some(name) = slot {
        let parent = folder.ok_or(DENIED)?;
        let _guard = parent.lock()?;
        let prior = parent.slot(name)?.load()?;
        if prior.manifest.id != tree.manifest.id {
            return Err(DIRTY);
        }
        for group in ["collections", "tests"] {
            tree.objects
                .insert(group.into(), prior.objects[group].clone());
        }
        tree.refresh()?;
    }
    let plan = tree.validate()?;
    Ok((tree.portable()?, plan))
}

impl Folder {
    pub(super) fn restore(&self, name: &str, files: &BTreeMap<String, String>) -> Result<Value> {
        let _guard = self.lock()?;
        let slot = self.slot(name)?;
        slot.save(&from_export(files)?, None)
    }
}

fn from_export(files: &BTreeMap<String, String>) -> Result<Tree> {
    let read = |path: &str| decode(files.get(path).ok_or(REF)?.as_bytes(), Format::Json);
    let manifest: Manifest = from(&read("design/project.json")?)?;
    let mut objects = BTreeMap::new();
    for group in FOLDERS {
        let mut entries = BTreeMap::new();
        for k in manifest.files.get(group).ok_or(REF)? {
            identifier(k)?;
            entries.insert(k.clone(), read(&format!("design/{group}/{k}.json"))?);
        }
        objects.insert(group.to_owned(), entries);
    }
    let mut tree = Tree { objects, manifest };
    tree.refresh()?;
    if tree.portable()? != *files {
        return Err(DIRTY);
    }
    Ok(tree)
}

pub(super) fn test_export(files: &BTreeMap<String, String>) -> Result<(Plan, Value)> {
    let tree = from_export(files)?;
    Ok((tree.validate()?, tree.test()?))
}
