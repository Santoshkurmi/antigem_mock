use super::*;
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Put {
        function: String,
        node: String,
        value: Value,
    },
    Remove {
        function: String,
        node: String,
    },
    Function {
        function: String,
        value: Value,
    },
    Entry {
        function: String,
        node: String,
    },
    Breakpoints {
        value: BTreeSet<String>,
    },
    Routes {
        value: Value,
    },
}
fn changes(old: &Value, new: &Value) -> Result<Vec<Value>> {
    let mut result = vec![];
    let mut record = |field: String, before: &Value, after: &Value| {
        if before != after {
            result.push(json!({"field":field,"op":if before.is_null(){"add"}else if after.is_null(){"remove"}else{"replace"},
              "before":hash(before.to_string().as_bytes()),"after":hash(after.to_string().as_bytes())}))
        }
    };
    for key in ["revision", "routes", "breakpoints"] {
        record(key.into(), &old[key], &new[key])
    }
    let names = |v: &Value| {
        v.as_object()
            .map(|m| m.keys().cloned().collect::<BTreeSet<_>>())
            .unwrap_or_default()
    };
    for f in names(&old["functions"]).union(&names(&new["functions"])) {
        let (a, b) = (&old["functions"][f], &new["functions"][f]);
        for k in ["revision", "entry", "input", "output"] {
            record(format!("{f}.{k}"), &a[k], &b[k])
        }
        for key in names(&a["nodes"]).union(&names(&b["nodes"])) {
            record(
                format!("{f}.nodes.{key}"),
                &a["nodes"][key],
                &b["nodes"][key],
            )
        }
    }
    if result.len() > 512 {
        return Err(BUDGET);
    }
    Ok(result)
}
pub(in crate::server::custom::services) fn edit(
    mut project: Project,
    service: String,
    edits: Vec<Value>,
    baseline: Option<Value>,
) -> Result<Value> {
    if edits.len() > 64 {
        return Err(BUDGET);
    }
    let Some(Service::Http {
        workflows: Some(graph),
        ..
    }) = project.services.iter_mut().find(|s| s.id() == service)
    else {
        return Err(UNBOUND);
    };
    let before = baseline.unwrap_or_else(|| graph.clone());
    if !before.is_object() || before.to_string().len() > 131072 {
        return Err(INVALID_FLOW);
    }
    let mut touched = BTreeSet::new();
    if !edits.is_empty() {
        let parsed: Graph = serde_json::from_value(graph.clone()).map_err(|_| INVALID_FLOW)?;
        let rev = parsed.revision.checked_add(1).ok_or(BUDGET)?;
        graph["revision"] = json!(rev);
        for change in edits {
            match serde_json::from_value(change).map_err(|_| INVALID_FLOW)? {
                Edit::Put {
                    function,
                    node,
                    value,
                } => {
                    graph["functions"][&function]["nodes"]
                        .as_object_mut()
                        .ok_or(UNBOUND)?
                        .insert(node, value);
                    touched.insert(function);
                }
                Edit::Remove { function, node } => {
                    graph["functions"][&function]["nodes"]
                        .as_object_mut()
                        .ok_or(UNBOUND)?
                        .remove(&node)
                        .ok_or(UNBOUND)?;
                    touched.insert(function);
                }
                Edit::Function { function, value } => {
                    if !value.is_object() {
                        return Err(TYPE);
                    }
                    graph["functions"][&function] = value;
                    touched.insert(function);
                }
                Edit::Entry { function, node } => {
                    graph["functions"]
                        .get_mut(&function)
                        .and_then(Value::as_object_mut)
                        .ok_or(UNBOUND)?
                        .insert("entry".into(), json!(node));
                    touched.insert(function);
                }
                Edit::Breakpoints { value } => graph["breakpoints"] = json!(value),
                Edit::Routes { value } => graph["routes"] = value,
            }
        }
        for f in touched {
            let v = parsed.functions.get(&f).map_or(0, |f| f.revision);
            graph["functions"][&f]["revision"] = json!(v.checked_add(1).ok_or(BUDGET)?)
        }
    }
    let log = changes(&before, graph)?;
    let plan = Plan::compile(project)?;
    let m = plan.models.get(&service).ok_or(UNBOUND)?;
    let p = m.program.as_ref().ok_or(UNBOUND)?;
    Ok(
        json!({"project":plan.source,"plan":p.summary(),"changes":log,"routes":m.routes(),"activated":false}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    tenant: String,
    actor: String,
    method: String,
    path: String,
    body: Option<Value>,
    subject: Option<String>,
    #[serde(default)]
    headers: Vec<(String, String)>,
}
pub(in crate::server::custom::services) fn debug(
    project: Project,
    service: String,
    sample: Value,
    controls: Controls,
) -> Result<Value> {
    let sample: Example = serde_json::from_value(sample).map_err(|_| INVALID_FLOW)?;
    let plan = Plan::compile(project)?;
    let model = plan.models.get(&service).ok_or(UNBOUND)?;
    let program = model.program.as_ref().ok_or(UNBOUND)?;
    if controls.steps.is_some_and(|v| v > STEPS)
        || controls.after > STEPS
        || controls
            .breakpoints
            .iter()
            .chain(controls.cancel_at.iter())
            .any(|v| !program.valid_marker(v))
    {
        return Err(INVALID_FLOW);
    }
    if !safe(&sample.tenant)
        || !safe(&sample.actor)
        || sample.headers.len() > 32
        || sample.path.len() > 4096
        || !sample.path.starts_with('/')
        || sample.path.starts_with("//")
    {
        return Err(INVALID_FLOW);
    }
    let scopes = if let Some(Service::Http {
        identity: Some(policy),
        ..
    }) = plan.lookup(&service)
    {
        let (tenant, scopes) = policy.data_identity(sample.subject.as_deref().ok_or(DENIED)?)?;
        if sample.tenant != tenant {
            return Err(DENIED);
        }
        scopes
    } else {
        if sample.subject.is_some() {
            return Err(DENIED);
        }
        BTreeSet::new()
    };
    let actor = Actor {
        service,
        tenant: sample.tenant,
        subject: sample.subject,
        name: sample.actor,
        run: "debug".into(),
        preview: true,
        scopes,
    };
    let mut request = hyper::Request::builder()
        .method(sample.method.as_str())
        .uri(sample.path)
        .header("content-type", "application/json");
    for (k, v) in sample.headers {
        if protected(&k) && !k.eq_ignore_ascii_case("idempotency-key") {
            return Err(DENIED);
        }
        request = request.header(k, v)
    }
    let (parts, ()) = request.body(()).map_err(|_| INVALID_FLOW)?.into_parts();
    let path = parts
        .uri
        .path()
        .strip_prefix(&format!("/{}/", model.mount))
        .ok_or(UNBOUND)?;
    let data = sample
        .body
        .map(|v| v.to_string().into_bytes())
        .unwrap_or_default();
    let req = program
        .request(model, path, &parts, &data)?
        .ok_or(UNBOUND)?;
    let mut state = model.seed(&actor.tenant, 0)?;
    let out = program.execute(model, &mut state, &actor, &req, Some(&controls))?;
    let mut view = out.view();
    if let Some(body) = view.pointer_mut("/answer/body") {
        *body = mask(body, 0)
    }
    view["digest"] = json!(program.digest);
    view["committed"] = json!(false);
    if view.to_string().len() > 786432 {
        return Err(BUDGET);
    }
    Ok(view)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Generated {
    collection: String,
    operation: String,
    flow: String,
}
fn generated(v: Value, db: &Value, workflows: &mut Option<Value>) -> Result<String> {
    let Generated {
        collection: table,
        operation: op,
        flow,
    } = serde_json::from_value(v).map_err(|_| INVALID_FLOW)?;
    let def = &db["collections"][&table];
    if !safe(&flow)
        || !safe(&table)
        || !def.is_object()
        || op == "create" && def.get("checkout").is_some()
    {
        return Err(INVALID_FLOW);
    }
    let mut nodes = json!({"reply":{"kind":"return","value":{"ref":"record"}}});
    let mut entry = "record";
    let id = json!({"ref":"resource"});
    if matches!(op.as_str(), "get" | "replace" | "patch" | "delete") {
        nodes["resource"] = json!({"kind":"parameter","source":"params","field":"id","value_type":"text","next":"record"});
        entry = "resource"
    }
    nodes["record"] = match op.as_str() {
        "list" => json!({"kind":"list","table":table,"next":"reply"}),
        "get" => json!({"kind":"lookup","table":table,"id":id,"next":"reply"}),
        "create" | "replace" | "patch" | "delete" => {
            let mut write = json!({"kind":"transaction","table":table,"op":op,"next":"reply"});
            if op != "create" {
                write["id"] = id;
                if def["conditional"] == true {
                    nodes["resource"]["next"] = json!("condition");
                    nodes["condition"] = json!({"kind":"parameter","source":"headers","field":"if-match","value_type":"text","next":"record"});
                    write["etag"] = json!({"ref":"condition"})
                }
            }
            if op != "delete" {
                write["value"] = json!({"ref":"input"})
            }
            write
        }
        _ => return Err(INVALID_FLOW),
    };
    let graph = workflows
        .get_or_insert_with(|| json!({"schema":VERSION,"revision":0,"functions":{},"routes":[]}));
    let revision = graph["revision"]
        .as_u64()
        .ok_or(INVALID_FLOW)?
        .checked_add(1)
        .ok_or(BUDGET)?;
    graph["revision"] = json!(revision);
    let functions = graph["functions"].as_object_mut().ok_or(INVALID_FLOW)?;
    if functions.contains_key(&flow) {
        return Err(CONFLICT);
    }
    functions.insert(
        flow.clone(),
        json!({"revision":1,"input":"object","output":"object","entry":entry,"nodes":nodes}),
    );
    graph["routes"]
        .as_array_mut()
        .ok_or(INVALID_FLOW)?
        .push(json!({"collection":table,"operation":op,"flow":flow,
        "status":if op=="create"{201}else{200}}));
    Ok(flow)
}
pub(in crate::server::custom::services) fn scaffold(
    mut project: Project,
    route: Option<Value>,
    service: String,
) -> Result<Value> {
    let template = decode(
        include_bytes!("../../../../../../../../examples/service-flow.json"),
        Format::Json,
    )?;
    let Some(Service::Http {
        workflows,
        database: Some(database),
        ..
    }) = project.services.iter_mut().find(|s| s.id() == service)
    else {
        return Err(UNBOUND);
    };
    if let Some(v) = route {
        let before = workflows.clone().unwrap_or_else(|| json!({}));
        generated(v, database, workflows)?;
        return edit(project, service, vec![], Some(before));
    }
    if workflows.is_some() {
        return Err(CONFLICT);
    }
    for (table, field, ty) in [
        ("products", "stock", "integer"),
        ("products", "price", "integer"),
        ("orders", "items", "array"),
        ("orders", "total_cents", "integer"),
        ("orders", "coupon", "string"),
    ] {
        if database["collections"][table]["schema"]["properties"][field]["type"] != ty {
            return Err(TYPE);
        }
    }
    *workflows = Some(template["services"][0]["workflows"].clone());
    edit(project, service, vec![], Some(json!({})))
}
