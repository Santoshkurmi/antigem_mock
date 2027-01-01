use super::*;

fn defaults(s: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
    if let Some(v) = s.get("default") {
        out.insert(path.to_owned(), v.clone());
    }
    if let Some(fields) = s["properties"].as_object() {
        for (k, f) in fields {
            defaults(f, &format!("{path}.{k}"), out);
        }
    }
    if let Some(item) = s.get("items") {
        defaults(item, &format!("{path}[]"), out)
    }
}
fn identifiers(v: &Value) -> impl Iterator<Item = &str> {
    v.as_object().into_iter().flatten().map(|(k, _)| k.as_str())
}
fn object(v: &Value, keys: &[&str]) -> Value {
    Value::Object(
        keys.iter()
            .filter_map(|k| v.get(*k).map(|x| (k.to_string(), x.clone())))
            .collect(),
    )
}
fn dependencies(v: &Value) -> BTreeSet<String> {
    let service = v["service"].as_str().unwrap();
    let mut links = BTreeSet::new();
    if let Some(name) = v["collection"].as_str() {
        links.insert(format!("{service}.data.{name}"));
    }
    for field in identifiers(&v["rules"]["foreign"]) {
        if let Some(name) = v["rules"]["foreign"][field].as_str() {
            links.insert(format!("{service}.data.{name}"));
        }
    }
    if let Some(name) = v["rules"]["checkout"]["products"].as_str() {
        links.insert(format!("{service}.data.{name}"));
    }
    if let Some(flow) = v["workflow"]["flow"].as_str() {
        links.insert(format!("{service}.flow.{flow}"));
    }
    links
}
fn failure(v: &Value) -> (u16, &'static str) {
    match v["operation"].as_str() {
        Some("get" | "delete" | "replace" | "patch") if v["collection"].is_string() => {
            (404, "Request a missing record using a valid path.")
        }
        Some("list") if v["collection"].is_string() => (400, "Supply a zero page limit."),
        Some("create") if v["rules"]["checkout"].is_object() => {
            (422, "Submit an empty list of items.")
        }
        _ => (
            401,
            "Omit admission credentials. Replace this probe with a reviewed application-level denial in production.",
        ),
    }
}
fn changes(prior: Option<&Package>, public: &Value) -> Value {
    let before = prior
        .map(|p| &p.public["operations"])
        .unwrap_or(&Value::Null);
    let after = &public["operations"];
    let ids = identifiers(before)
        .chain(identifiers(after))
        .collect::<BTreeSet<_>>();
    let mut changed = vec![];
    let mut retest = BTreeSet::new();
    let mut touched = BTreeSet::new();
    for id in ids {
        let (a, b) = (&before[id], &after[id]);
        if a == b {
            continue;
        }
        let keys = identifiers(a)
            .chain(identifiers(b))
            .filter(|k| a[*k] != b[*k])
            .collect::<BTreeSet<_>>();
        let kind = if a.is_null() {
            "added"
        } else if b.is_null() {
            "removed"
        } else if a["defaults"] != b["defaults"] {
            "default_changed"
        } else {
            "review"
        };
        changed.push(
            json!({"operation":id,"kind":kind,"fields":keys,"potentially_breaking":!a.is_null()}),
        );
        for op in [a, b] {
            if let Some(deps) = op["dependencies"].as_array() {
                touched.extend(deps.iter().filter_map(Value::as_str));
            }
        }
        if !b.is_null() {
            retest.insert(id);
        }
    }
    for id in identifiers(after) {
        if after[id]["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| touched.contains(k.as_str().unwrap()))
        {
            retest.insert(id);
        }
    }
    let protocols_changed = prior.is_some_and(|p| {
        p.public["events"] != public["events"] || p.public["timing"] != public["timing"]
    });
    if protocols_changed {
        retest.extend(identifiers(after))
    }
    json!({"base":prior.map(|p|p.id.as_str()),"source":public["source"],"changes":changed,"retest":retest,
        "event_or_timing_change":protocols_changed,"compatibility":"Review removed fields, changed defaults, validation, response status and all linked data operations before adopting."})
}

pub(super) fn package(
    plan: &Plan,
    book: &reference::Book,
    notes: Notes,
    prior: Option<&Package>,
    rev: u64,
) -> Result<Package> {
    let index = &book.index;
    let mut public = json!({"generator":EDITION,"source":index["source"],"operations":{},"events":index["events"],
        "timing":{},"omissions":index["losses"],"test_policy":"One success, one declared failure and any applicable defaults per operation. Confirm additional cross-field, identity, streaming and workflow constraints separately."});
    let mut requests = vec![];
    let mut mounts = BTreeMap::new();
    let mut flows = BTreeMap::new();
    for item in index["services"].as_array().unwrap() {
        let service = item["id"].as_str().unwrap();
        mounts.insert(service, format!("{PREFIX}{service}"));
        public["timing"][service] = item["limits"].clone();
        if let Some(f) = item.get("workflow") {
            flows.insert(service, f);
        }
    }
    for v in index["operations"].as_array().unwrap() {
        let id = v["id"].as_str().unwrap();
        let service = v["service"].as_str().unwrap();
        let mut op = object(
            v,
            &[
                "service",
                "method",
                "input",
                "output",
                "status",
                "errors",
                "retry",
                "effect",
                "rules",
                "media",
                "response_media",
                "parameters",
                "operation",
                "collection",
                "workflow",
            ],
        );
        op["path"] = json!(
            v["path"]
                .as_str()
                .and_then(|p| p.strip_prefix(&mounts[service]))
                .ok_or(BAD_HANDOFF)?
        );
        op["auth"] = if v["identity"].is_object() {
            v["identity"].clone()
        } else {
            json!("Define application authentication and tenant policy before implementation.")
        };
        op["dependencies"] = json!(dependencies(v));
        if v["workflow"].is_object() {
            op["workflow_revision"] = flows[service]["digest"].clone();
            op["timing"] = json!({"max_steps":512,"max_virtual_ms":30000});
        }
        let (code, reason) = failure(v);
        op["probe"] = json!(code);
        op["failure_case"] = json!(reason);
        op["tests"] = json!([format!("{id}.success"), format!("{id}.failure")]);
        let mut values = BTreeMap::new();
        defaults(&v["input"], "body", &mut values);
        for p in v["parameters"].as_array().unwrap() {
            defaults(
                &p["schema"],
                &format!(
                    "{}.{}",
                    p["in"].as_str().unwrap(),
                    p["name"].as_str().unwrap()
                ),
                &mut values,
            );
        }
        op["defaults"] = json!(values);
        requests.push(json!({"operation":id,"service":service,"method":v["method"],"path":op["path"],"media":v["media"],
            "parameters":v["parameters"],"example":v["example"],"expected":v["status"],"tests":op["tests"]}));
        public["operations"][id] = op;
    }
    let impact = changes(prior, &public);
    let guide = diagrams::guide(plan, &public, &notes)?;
    let mapping = json!({"reference":book.id,"revision":rev,"project":plan.source.id,"mounts":mounts,
        "instructions":"Supply fresh fixture credentials through the test host. Never use those credentials in an application."});
    let portable =
        json!({"schema":"antigem.requests/v1","source":public["source"],"requests":requests});
    let mut files = BTreeMap::from([
        ("guide".to_owned(), guide),
        ("collection".into(), portable.to_string()),
        ("types".into(), types::emit(&public)),
        ("client".into(), include_str!("client.mjs").to_owned()),
        ("tests".into(), include_str!("contract.mjs").to_owned()),
        ("mapping".into(), mapping.to_string()),
        ("notes".into(), json!(notes).to_string()),
        ("impact".into(), impact.to_string()),
        ("bundle".into(), public.to_string()),
    ]);
    if files.values().any(|v| v.len() > 524288)
        || files.values().map(String::len).sum::<usize>() > 2_097_152
    {
        return Err(LIMIT);
    }
    let hashes = files
        .iter()
        .map(|(k, v)| (k, hash(v.as_bytes())))
        .collect::<BTreeMap<_, _>>();
    let manifest =
        json!({"generator":EDITION,"reference":book.id,"source":public["source"],"files":hashes});
    let id = hash(manifest.to_string().as_bytes());
    files.insert("manifest".into(), manifest.to_string());
    Ok(Package {
        project: plan.source.id.clone(),
        revision: rev,
        reference: book.id.clone(),
        base: prior.map(|p| p.id.clone()),
        id,
        notes,
        public,
        files,
    })
}
