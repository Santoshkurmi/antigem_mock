use super::*;
use serde_json::Map;

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn props(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flatten()
}
fn selected(v: &Value, keys: &[&str]) -> Value {
    Value::Object(
        props(v)
            .filter(|(k, _)| keys.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

// Keep publicly declared type and validation information. Never infer a
// schema by sampling the contents of a database or a recorded response.
fn clean(s: &Value, hidden: &Value) -> Result<Value> {
    if !s.is_object() {
        return Ok(json!({}));
    }
    let mut out = selected(
        s,
        &[
            "type",
            "minimum",
            "maximum",
            "minLength",
            "maxLength",
            "pattern",
            "enum",
            "default",
            "minItems",
            "maxItems",
            "uniqueItems",
            "additionalProperties",
            "format",
            "const",
        ],
    );
    if s.get("items").is_some() {
        out["items"] = clean(&s["items"], &Value::Null)?;
    }
    let visible = |name: &str| !rows(hidden).any(|x| x == name);
    if let Some(p) = s["properties"].as_object() {
        let mut fields = Map::new();
        for (k, v) in p {
            if visible(k) {
                fields.insert(k.to_owned(), clean(v, &Value::Null)?);
            }
        }
        out["properties"] = Value::Object(fields)
    }
    if s["required"].is_array() {
        out["required"] = json!(
            rows(&s["required"])
                .filter(|name| visible(name.as_str().unwrap_or("")))
                .collect::<Vec<_>>()
        )
    }
    files::screen(&out).map_err(|_| DENY_DOC)?;
    Ok(out)
}

fn sample(s: &Value) -> Value {
    if let Some(v) = s.get("default").or_else(|| s["enum"].get(0)) {
        return v.clone();
    }
    match s["type"].as_str() {
        Some("array") => json!([sample(&s["items"])]),
        Some("object") => Value::Object(
            props(&s["properties"])
                .filter(|(k, _)| rows(&s["required"]).any(|n| n == *k))
                .map(|(k, v)| (k.clone(), sample(v)))
                .collect(),
        ),
        Some("integer" | "number") => s.get("minimum").cloned().unwrap_or(json!(1)),
        Some("boolean") => json!(true),
        _ => json!("sample"),
    }
}

fn param(name: &str, location: &str, required: bool, schema: Value) -> Value {
    json!({"in":location,"name":name,"required":required,"schema":schema})
}
fn parameters(path: &str, inputs: &Value) -> (String, Vec<Value>) {
    let mut params = Vec::new();
    let mut path = path.to_owned();
    for seg in path.clone().split('/') {
        if let Some(raw) = seg.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
            let (key, kind) = raw.split_once(':').unwrap_or((raw, "string"));
            let schema = inputs["path"]["properties"]
                .get(key)
                .cloned()
                .unwrap_or_else(|| json!({"type":if kind=="int"{"integer"}else{"string"}}));
            params.push(param(key, "path", true, schema));
            path = path.replace(seg, &format!("{{{key}}}"));
        }
    }
    for scope in ["query", "header", "cookie"] {
        for (key, schema) in props(&inputs[scope]["properties"]) {
            params.push(param(
                key,
                scope,
                rows(&inputs[scope]["required"]).any(|x| x == key),
                schema.clone(),
            ));
        }
    }
    (path, params)
}
fn operation_id(service: &str, group: &str, role: &str) -> String {
    format!("{service}.{group}.{role}")
}

fn generated(s: &Value, model: &data::Model, route: &Value) -> Result<Value> {
    let service = s["id"].as_str().ok_or(BAD_DOC)?;
    let name = route["collection"].as_str().ok_or(BAD_DOC)?;
    let action = route["operation"].as_str().ok_or(BAD_DOC)?;
    let table = &s["database"]["collections"][name];
    let flow = rows(&s["workflows"]["routes"])
        .find(|r| r["collection"] == name && r["operation"] == action)
        .unwrap_or(&Value::Null);
    let (local, mut params) = parameters(route["path"].as_str().ok_or(BAD_DOC)?, &Value::Null);
    let read = route["method"] == "GET";
    let mut shape = clean(&table["schema"], &table["hidden"])?;
    let mut input = Value::Null;
    if action == "list" {
        for key in ["sort", "cursor", "offset", "limit", "fields"] {
            let shape = match key {
                "limit" => json!({"type":"integer","minimum":1,"maximum":100,"default":25}),
                "offset" => json!({"type":"integer","minimum":0}),
                _ => json!({"type":"string"}),
            };
            params.push(param(key, "query", false, shape));
        }
    }
    if !read {
        params.push(param(
            "Idempotency-Key",
            "header",
            false,
            json!({"type":"string"}),
        ));
        if action != "create" {
            params.push(param(
                "If-Match",
                "header",
                table["conditional"] == true,
                json!({"type":"string"}),
            ))
        }
        if action != "delete" {
            input = shape.clone();
            if let Some(map) = input.as_object_mut() {
                if action == "patch" {
                    map.remove("required");
                }
                if let Some(fields) = map.get_mut("properties").and_then(Value::as_object_mut) {
                    for (k, _) in props(&table["computed"]) {
                        fields.remove(k);
                    }
                }
                if let Some(fields) = map.get_mut("required").and_then(Value::as_array_mut) {
                    fields.retain(|k| table["computed"].get(k.as_str().unwrap_or("")).is_none())
                }
            }
            if table["checkout"].is_object() {
                input = json!({"type":"object","additionalProperties":false,"required":["items"],"properties":{
                    "coupon":{"type":"string"},"items":{"type":"array","minItems":1,"maxItems":32,
                    "items":{"type":"object","required":["id","quantity"],"additionalProperties":false,
                    "properties":{"id":{"type":"string"},"quantity":{"type":"integer","minimum":1,"maximum":1000000}}}}}});
            }
        }
    }
    shape["properties"]["id"] = json!({"type":"string"});
    let output = match action {
        "list" => {
            json!({"type":"object","properties":{"data":{"type":"array","items":shape},"next":{"type":["null","string"]},"total":{"type":"integer"}}})
        }
        "delete" => json!({"type":"object","properties":{"deleted":{"type":"string"}}}),
        _ => shape,
    };
    let mut rules = selected(
        table,
        &[
            "unique",
            "foreign",
            "conditional",
            "visibility",
            "ttl_ms",
            "max_rows",
            "read_scopes",
            "write_scopes",
            "cascade",
        ],
    );
    if rules["max_rows"].is_null() {
        rules["max_rows"] = json!(256)
    }
    if rules["visibility"].is_null() {
        rules["visibility"] = json!("tenant")
    }
    if let Some(hidden) = table["hidden"].as_array() {
        for key in ["unique", "cascade"] {
            if let Some(list) = rules.get_mut(key).and_then(Value::as_array_mut) {
                list.retain(|v| !hidden.contains(v))
            }
        }
        if let Some(foreign) = rules.get_mut("foreign").and_then(Value::as_object_mut) {
            foreign.retain(|key, _| !hidden.iter().any(|v| v == key));
        }
    }
    if let Some(c) = table.get("checkout") {
        rules["checkout"] = selected(c, &["products", "price", "stock"]);
        rules["checkout"]["item_rule"] = json!(
            "One line per product. Check stock before committing the order and inventory changes."
        );
    }
    let usable = s.get("identity").is_none()
        && flow.is_null()
        && s.get("scheduler").is_none()
        && table["visibility"] != "subject"
        && rows(if read {
            &table["read_scopes"]
        } else {
            &table["write_scopes"]
        })
        .next()
        .is_none();
    let mut example = if input.is_null() {
        Value::Null
    } else {
        sample(&input)
    };
    if input.is_object() && table["checkout"].is_object() {
        example = json!({"items":[{"id":"p1","quantity":1}]});
    }
    Ok(
        json!({"id":operation_id(service,&format!("data.{name}"),action),"service":service,"collection":name,"operation":action,
        "path":format!("{PREFIX}{service}{local}"),"route":local,"method":route["method"],"parameters":params,
        "input":input,"output":output,"example":example,"media":"application/json","response_media":"application/json",
        "status":flow.get("status").cloned().unwrap_or(json!(if action=="create"{201}else{200})),
        "identity":if s.get("identity").is_some(){"application identity and service key"}else{"service key and scoped tenant"},
        "try":usable,"version":model.version,"rules":rules,"workflow":flow,
        "effect":if !flow.is_null(){"Workflow controls the transaction and result. Inspect its linked steps."}else if read{"Read visible rows"}else{"Atomic local write and change event"},
        "retry":if read{"Restart a stale page at the first cursor."}else{"Reuse the same Idempotency-Key and input for a lost response. Changed input conflicts."},
        "errors":[400,401,403,404,409,412,413,422,428,503]}),
    )
}

fn custom(s: &Value, r: &Value) -> Result<Value> {
    let service = s["id"].as_str().ok_or(BAD_DOC)?;
    let name = r["id"].as_str().ok_or(BAD_DOC)?;
    let contract = &s["contracts"][name];
    let inputs = &contract["inputs"];
    let (path, mut params) = parameters(r["path"].as_str().ok_or(BAD_DOC)?, inputs);
    for key in rows(&r["query"]).filter_map(Value::as_str) {
        if !params
            .iter()
            .any(|x| x["in"] == "query" && x["name"] == key)
        {
            params.push(param(key, "query", true, json!({"type":"string"})))
        }
    }
    for src in props(&r["extract"]).filter_map(|(_, v)| v.as_str()) {
        if let Some((kind, field)) = src.split_once('.')
            && matches!(kind, "query" | "header" | "cookie")
        {
            let key = field.split(['?', '[', '|', '.']).next().unwrap_or("");
            if !key.is_empty() && !params.iter().any(|p| p["in"] == kind && p["name"] == key) {
                params.push(param(
                    key,
                    kind,
                    !src.contains('?'),
                    json!({"type":"string"}),
                ));
            }
        }
    }
    for p in &mut params {
        p["schema"] = clean(&p["schema"], &Value::Null)?;
    }
    let upload = &s["uploads"][name];
    let media = match upload["mode"].as_str() {
        Some("multipart") => "multipart/form-data",
        Some("raw") => "application/octet-stream",
        _ if props(&r["extract"])
            .any(|(_, v)| v.as_str().is_some_and(|x| x.starts_with("form."))) =>
        {
            "application/x-www-form-urlencoded"
        }
        _ => "application/json",
    };
    let input = if !inputs["body"].is_null() {
        clean(&inputs["body"], &Value::Null)?
    } else if matches!(r["method"].as_str(), Some("POST" | "PUT" | "PATCH")) {
        json!({})
    } else {
        Value::Null
    };
    let reply = match r["response"]["framing"].as_str() {
        Some("sse") => "text/event-stream",
        Some("ndjson") => "application/x-ndjson",
        Some("length" | "binary") => "application/octet-stream",
        _ => "application/json",
    };
    let checks = rows(&contract["checks"])
        .map(|v| selected(v, &["op", "path", "right"]))
        .collect::<Vec<_>>();
    let branches = rows(&s["behaviors"][name]["branches"])
        .map(|v| {
            json!({"id":v["id"],"priority":v["priority"],
        "statuses":rows(&v["choices"]).filter_map(|c|c.get("status")).collect::<Vec<_>>()})
        })
        .collect::<Vec<_>>();
    let mut rules = selected(contract, &["coerce", "defaults"]);
    rules["checks"] = json!(checks);
    rules["branches"] = json!(branches);
    rules["bindings"] = r["extract"].clone();
    if !upload.is_null() {
        rules["upload"] = selected(upload, &["mode", "ttl_ms", "field"]);
    }
    let identity = selected(
        &s["identity"]["routes"][name],
        &[
            "schemes",
            "any_role",
            "scopes",
            "deny_roles",
            "owner_path",
            "tenant_path",
        ],
    );
    Ok(
        json!({"id":operation_id(service,"route",name),"service":service,"operation":name,
        "method":r["method"],"path":format!("{PREFIX}{service}{path}"),"route":r["path"],"parameters":params,
        "media":media,"response_media":reply,"status":r["response"]["status"],"input":input,
        "output":clean(&contract["output"],&Value::Null)?,"rules":rules,"identity":identity,
        "example":if input.is_null(){Value::Null}else{sample(&input)},"try":false,"errors":[400,401,403,404,406,413,415,422,429],
        "effect":"Fixture response. Selection may advance state, hold a reply or stage an upload.",
        "retry":"Inspect the selected branch and any Retry-After header before repeating."}),
    )
}

fn events(s: &Value, out: &mut Vec<Value>) -> Result<()> {
    let id = s["id"].as_str().ok_or(BAD_DOC)?;
    let c = &s["config"];
    let mut add = |group: &str,
                   name: &Value,
                   direction: &str,
                   spec: &Value,
                   details: &Value|
     -> Result<()> {
        let Some(event) = name.as_str() else {
            return Ok(());
        };
        if !safe(event) || !safe(group) {
            return Err(BAD_DOC);
        }
        out.push(json!({"id":format!("{id}.{group}.{direction}.{event}"),"service":id,"namespace":group,
            "direction":direction,"name":event,"payload":clean(spec,&Value::Null)?,"delivery":details}));
        Ok(())
    };
    for r in rows(&c["rules"]) {
        let meta = selected(r, &["target", "output"]);
        add("rooms", &r["event"], "receive", &r["schema"], &meta)?;
        add("rooms", &r["output"], "send", &Value::Null, &meta)?;
    }
    for n in rows(&c["namespaces"]) {
        let group = n["id"].as_str().ok_or(BAD_DOC)?;
        for r in rows(&n["events"]) {
            let meta = selected(
                r,
                &[
                    "action",
                    "binary",
                    "deduplicate",
                    "hold_ack",
                    "exclude_sender",
                ],
            );
            add(group, &r["name"], "receive", &r["schema"], &meta)?;
            add(group, &r["output"], "send", &Value::Null, &meta)?;
        }
    }
    if s["kind"] == "journey" {
        add(
            "journey",
            &c["event"],
            "send",
            &Value::Null,
            &selected(c, &["room", "socket", "fanout", "fields"]),
        )?;
    }
    Ok(())
}

pub(super) fn build(plan: &Plan, revision: u64) -> Result<Value> {
    let original = json!(&plan.source);
    let mut services = Vec::new();
    let mut ops = Vec::new();
    let mut channels = Vec::new();
    let mut losses=vec!["Examples illustrate public types. Check constraints before use. No observed traffic, authentication material, private data, fixture outputs or executable code.".to_owned()];
    for s in rows(&original["services"]) {
        let id = s["id"].as_str().ok_or(BAD_DOC)?;
        let kind = s["kind"].as_str().ok_or(BAD_DOC)?;
        let c = &s["config"];
        let mut item = json!({"id":id,"kind":kind,"profile":s["document"].get("schema").unwrap_or(&c["schema"]),
            "limits":selected(c,&["heartbeat_ms","replay","window","capacity","fanout","ttl_ms","session_seconds","interval_ms","timeout_ms","recovery_ms"]),
            "identity":if s.get("identity").is_some(){"Service and application identity"}else{"Service-scoped authority"},
            "events":selected(c,&["rooms","path","protocol","binary","room","event"])});
        if let Some(model) = plan.models.get(id) {
            for route in rows(&model.routes()) {
                ops.push(generated(s, model, route)?)
            }
            if let Some(flow) = &model.program {
                item["workflow"] = flow.summary();
                for (name, fun) in props(&s["workflows"]["functions"]) {
                    for (step, node) in props(&fun["nodes"]) {
                        let selected = selected(
                            node,
                            &[
                                "kind",
                                "next",
                                "then",
                                "otherwise",
                                "else",
                                "yes",
                                "no",
                                "operation",
                                "collection",
                                "op",
                                "event",
                                "function",
                                "status",
                                "source",
                                "field",
                                "delay_ms",
                            ],
                        );
                        item["workflow"]["functions"][name]["steps"][step] = selected;
                    }
                }
                losses.push(format!("{id} has workflow-controlled behavior. Follow the workflow section for function order and effects. Generated shapes describe the collection baseline."));
            }
            losses.push(format!("{id} has local visibility, validation, cursor, batch, timing and transactional rules outside the REST schema."));
        }
        for r in rows(&s["document"]["routes"]) {
            ops.push(custom(s, r)?);
            losses.push(format!("{id} fixture {} has a selected status, extraction or runtime validation outside the portable shape.",r["id"]));
        }
        if kind != "http" {
            losses.push(format!("{id} uses the {kind} profile. Protocol negotiation and delivery rules stay in the simulator."));
        }
        if matches!(kind, "socket" | "socket_io" | "journey") {
            events(s, &mut channels)?
        }
        services.push(item);
    }
    for group in [&mut ops, &mut services, &mut channels] {
        group.sort_by_key(|v| v["id"].as_str().unwrap_or("").to_owned());
    }
    if ops.windows(2).any(|p| p[0]["id"] == p[1]["id"]) || ops.len() > 256 || channels.len() > 256 {
        return Err(LIMIT);
    }
    channels.dedup();
    if channels.windows(2).any(|p| p[0]["id"] == p[1]["id"]) {
        return Err(BAD_DOC);
    }
    losses.sort();
    losses.dedup();
    let index = json!({"generator":GENERATOR,"source":source(plan),"revision":revision,"project":plan.source.id,
        "schema":plan.source.schema,"services":services,"operations":ops,"events":channels,"losses":losses});
    // Check final selected values as well as schema inputs. Paths are generated
    // local routes, never addresses for an outbound client.
    let serialized = index.to_string().to_ascii_lowercase();
    for v in [
        "secret_sentinel",
        "private_marker",
        "mock-owner-",
        "mock-test-",
        "mock-viewer-",
        "ghp_",
        "-----begin",
        "file://",
        "/home/",
        "/users/",
        "https://",
        "http://",
        "<script",
    ] {
        if serialized.contains(v) {
            return Err(DENY_DOC);
        }
    }
    Ok(index)
}
