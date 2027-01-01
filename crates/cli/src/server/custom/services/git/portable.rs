use super::*;
pub(super) const MANIFEST: &str = "antigem-export.json";
const REFERENCE: [(&str, &str); 7] = [
    ("index", "reference.json"),
    ("markdown", "reference.md"),
    ("html", "reference.html"),
    ("pdf", "reference.pdf"),
    ("schema", "schema.json"),
    ("openapi", "openapi.json"),
    ("asyncapi", "asyncapi.json"),
];
const HANDOFF: [(&str, &str); 10] = [
    ("guide", "implementation.md"),
    ("bundle", "contract.json"),
    ("types", "operations.ts.txt"),
    ("tests", "contract.mjs.txt"),
    ("client", "client.mjs.txt"),
    ("collection", "requests.json"),
    ("notes", "notes.json"),
    ("impact", "impact.json"),
    ("mapping", "simulator.json"),
    ("manifest", "manifest.json"),
];
pub(super) fn filename(s: &str) -> bool {
    if matches!(
        s,
        MANIFEST | "design/project.json" | "environments/local.json"
    ) {
        return true;
    }
    for (prefix, files) in [("docs/", &REFERENCE[..]), ("handoff/", &HANDOFF[..])] {
        if let Some(file) = s.strip_prefix(prefix) {
            return files.iter().any(|(_, name)| file == *name);
        }
    }
    [
        "design/services/",
        "design/collections/",
        "design/tests/",
        "scripts/",
    ]
    .iter()
    .any(|p| {
        s.strip_prefix(p)
            .and_then(|x| x.strip_suffix(".json"))
            .is_some_and(safe)
    })
}

pub(super) fn scan(path: &str, content: &str) -> Result<()> {
    if !filename(path) || content.len() > 524288 || content.contains('\0') {
        return Err(UNSAFE);
    }
    let normalized = content.to_ascii_lowercase();
    if [
        "mock-owner-",
        "mock-test-",
        "mock-mcp-",
        "mock-viewer-",
        "mock-decision-",
        "bw9jay10zxn0lwfw",
        "secret_sentinel",
        "private_marker",
        "-----begin ",
        "ghp_",
        "github_pat_",
        "access_token",
        "refresh_token",
        "authorization:",
        "bearer ",
        "file://",
        "/home/",
        "/users/",
        "../",
        "..\\",
        "sqlite format 3",
        "password=",
    ]
    .iter()
    .any(|k| normalized.contains(k))
    {
        return Err(UNSAFE);
    }
    if normalized
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .any(|s| s.len() > 12 && ["sk-", "akia", "aiza"].iter().any(|v| s.starts_with(v)))
    {
        return Err(UNSAFE);
    }
    Ok(())
}

fn seeds(project: &mut Value, allow: bool) -> Result<()> {
    for s in project["services"].as_array_mut().ok_or(UNSAFE)? {
        if let Some(db) = s.get_mut("database").and_then(Value::as_object_mut) {
            if !allow {
                db.remove("seeds");
                continue;
            }
            let auth = db.get("collections").cloned().unwrap_or_default();
            for data in db
                .get_mut("seeds")
                .and_then(Value::as_object_mut)
                .into_iter()
                .flatten()
            {
                for (name, rows) in data.1.as_object_mut().ok_or(UNSAFE)? {
                    for row in rows.as_array_mut().ok_or(UNSAFE)? {
                        for hidden in auth[name]["hidden"].as_array().into_iter().flatten() {
                            row.as_object_mut()
                                .ok_or(UNSAFE)?
                                .remove(hidden.as_str().ok_or(UNSAFE)?);
                        }
                        files::screen(row).map_err(|_| UNSAFE)?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) struct Export {
    pub files: Files,
    pub operations: Vec<String>,
    pub digest: String,
}

pub(super) fn build(s: &State, opts: &Options) -> Result<Export> {
    let (mut project, script) = {
        let registry = s.services.as_ref().ok_or(UNSAFE)?.lock().unwrap();
        if registry.revision != opts.expected {
            return Err(CONFLICT);
        }
        let active = registry.active.as_ref().ok_or(CONFLICT)?;
        let script = opts
            .script
            .as_deref()
            .map(|id| registry.scripts.portable(id))
            .transpose()?;
        (json!(active.source), script)
    };
    seeds(&mut project, opts.seeds)?;
    let (export, plan) = files::portable(project, opts.slot.as_deref(), s.service_root.as_deref())?;
    assemble(export, plan, opts.seeds, opts.script.clone().zip(script))
}

// A transfer must reproduce the declared files from the screened source,
// including the documented examples and application contract.
pub(super) fn verify(items: &Files) -> Result<Value> {
    let raw = items.get(MANIFEST).ok_or(UNSAFE)?;
    let manifest: Value = serde_json::from_str(raw).map_err(|_| UNSAFE)?;
    let include = manifest["seeds"].as_bool().ok_or(UNSAFE)?;
    let design = items
        .iter()
        .filter(|(k, _)| k.starts_with("design/"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let (plan, tests) = files::test_export(&design)?;
    let mut checked = json!(plan.source);
    seeds(&mut checked, include)?;
    if checked != json!(plan.source) || tests["passed"] != true {
        return Err(UNSAFE);
    }
    let mut script = None;
    for (path, text) in items.iter().filter(|(k, _)| k.starts_with("scripts/")) {
        let id = path
            .strip_prefix("scripts/")
            .and_then(|k| k.strip_suffix(".json"))
            .ok_or(UNSAFE)?;
        let data: Value = serde_json::from_str(text).map_err(|_| UNSAFE)?;
        if data["source"]["id"] != id
            || data["source"]["schema"] != "antigem.javascript/v1"
            || data["approval_required"] != true
            || data["enabled"] != false
            || script.is_some()
            || data.as_object().is_none_or(|m| m.len() != 4)
            || data["sha256"]
                .as_str()
                .is_none_or(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(UNSAFE);
        }
        script = Some((id.to_owned(), data));
    }
    if assemble(design, plan, include, script)?.files != *items {
        return Err(UNSAFE);
    }
    Ok(tests)
}

fn assemble(
    mut export: Files,
    plan: Plan,
    include: bool,
    script: Option<(String, Value)>,
) -> Result<Export> {
    // Regenerate from precisely the screened portable tree, including the
    // canonical revision a clean clone will use on its first activation.
    let book = reference::Book::generate(&plan, 1)?;
    let handoff = handoff::portable(&plan, &book)?;
    for (key, name) in REFERENCE {
        export.insert(format!("docs/{name}"), book.files[key].clone());
    }
    for (key, name) in HANDOFF {
        export.insert(format!("handoff/{name}"), handoff[key].clone());
    }
    export.insert(
        "environments/local.json".into(),
        json!({"schema":"antigem.environment/v1","origin":null,"authority":"supply at launch"})
            .to_string(),
    );
    if let Some((id, spec)) = script {
        if !safe(&id) {
            return Err(UNSAFE);
        }
        files::screen(&spec).map_err(|_| UNSAFE)?;
        export.insert(format!("scripts/{id}.json"), spec.to_string());
    }
    let operations = book.index["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|op| op["id"].as_str().map(String::from))
        .collect::<Vec<_>>();
    let hashes = export
        .iter()
        .map(|(k, v)| (k, hash(v.as_bytes())))
        .collect::<BTreeMap<_, _>>();
    let manifest = json!({"schema":"antigem.export/v1","project":plan.source.id,"source":book.index["source"],"seeds":include,"files":hashes});
    let content = manifest.to_string();
    let digest = hash(content.as_bytes());
    export.insert(MANIFEST.into(), content);
    if export.len() > 128 || export.values().map(String::len).sum::<usize>() > 6_291_456 {
        return Err(LIMIT);
    }
    for (k, v) in &export {
        scan(k, v)?;
    }
    Ok(Export {
        files: export,
        operations,
        digest,
    })
}

impl Host {
    pub(super) fn tracked(&self, base: &str, file: &str) -> Result<Option<String>> {
        if !filename(file) || !host::oid_ok(base) {
            return Err(UNSAFE);
        }
        let path = self.prefix.clone() + file;
        let entry = self.git(&["ls-tree", base, "--", &path])?;
        if entry.is_empty() {
            return Ok(None);
        }
        if !entry.starts_with("100644 blob ") {
            return Err(UNSAFE);
        }
        let name = format!("{base}:{path}");
        let size = self
            .git(&["cat-file", "-s", &name])?
            .parse::<usize>()
            .map_err(|_| UNSAFE)?;
        if size > 524288 {
            return Err(LIMIT);
        }
        let value = self.cmd(&["cat-file", "blob", &name], None, "")?;
        scan(file, &value)?;
        Ok(Some(value))
    }
    pub(super) fn tree_files(&self, base: &str) -> Result<Files> {
        if base.is_empty() {
            return Ok(Files::new());
        }
        let Some(raw) = self.tracked(base, MANIFEST)? else {
            return Ok(Files::new());
        };
        let data: Value = serde_json::from_str(&raw).map_err(|_| UNSAFE)?;
        if data["schema"] != "antigem.export/v1" {
            return Err(UNSAFE);
        }
        let hashes = data["files"].as_object().ok_or(UNSAFE)?;
        let mut bytes = 0;
        let mut map = Files::new();
        if hashes.len() > 127 || hashes.contains_key(MANIFEST) {
            return Err(UNSAFE);
        }
        for (k, digest) in hashes {
            let value = self.tracked(base, k)?.ok_or(CONFLICT)?;
            if *digest != hash(value.as_bytes()) {
                return Err(CONFLICT);
            }
            bytes += value.len();
            if bytes > 6_291_456 {
                return Err(LIMIT);
            }
            map.insert(k.clone(), value);
        }
        map.insert(MANIFEST.into(), raw);
        Ok(map)
    }
}
