//! Inert OpenAPI exchange. Only fully mapped operations are returned as drafts.
use super::*;
const OPEN: Diagnostic = Diagnostic("openapi_unsupported");
const REFERENCE: Diagnostic = Diagnostic("openapi_reference");
const LOSS: Diagnostic = Diagnostic("openapi_loss");
const MIME: &str = "application/json";

fn keys<'a>(v: &'a Value, supported: &[&str]) -> Result<&'a serde_json::Map<String, Value>> {
    v.as_object()
        .filter(|m| m.keys().all(|k| supported.contains(&k.as_str())))
        .ok_or(OPEN)
}
fn rewrite(v: &mut Value) -> Result<()> {
    if let Some(obj) = v.as_object_mut() {
        for (name, child) in obj {
            if name == "$ref" {
                let key = child
                    .as_str()
                    .and_then(|s| s.strip_prefix("#/components/schemas/"))
                    .filter(|s| safe(s))
                    .ok_or(REFERENCE)?;
                *child = json!(format!("#/$defs/{key}"));
            } else if name == "$defs" {
                return Err(REFERENCE);
            } else {
                rewrite(child)?
            }
        }
    } else if let Some(arr) = v.as_array_mut() {
        for child in arr {
            rewrite(child)?
        }
    }
    Ok(())
}

fn resolve(node: &Value, defs: &Value) -> Result<Value> {
    if !node.is_object() {
        return Err(OPEN);
    }
    let mut node = node.clone();
    rewrite(&mut node)?;
    node["$defs"] = defs.clone();
    Ok(Schema::compile(&node)?.expanded().clone())
}

fn payload(value: &Value, defs: &Value) -> Result<(Value, Value)> {
    keys(value, &[MIME])?;
    let media = &value[MIME];
    keys(media, &["schema", "example"])?;
    let schema = resolve(&media["schema"], defs)?;
    let example = media.get("example").ok_or(OPEN)?;
    if example.to_string().contains("\"$get\"")
        || example.to_string().contains("\"$ref\"")
        || !Schema::compile(&schema)?
            .validate(example, "", 1)?
            .is_empty()
    {
        return Err(OPEN);
    }
    Ok((schema, example.clone()))
}

pub(in crate::server::custom::services) fn import(
    id: String,
    service: String,
    auth: String,
    document: Value,
) -> Result<Value> {
    if document.to_string().len() > 131072 {
        return Err(LIMIT);
    }
    keys(&document, &["openapi", "info", "paths", "components"])?;
    if !matches!(document["openapi"].as_str(), Some("3.1.0" | "3.1.1")) || !safe(&auth) {
        return Err(OPEN);
    }
    let info = &document["info"];
    keys(info, &["title", "version"])?;
    if !info["title"].is_string() || !info["version"].is_string() {
        return Err(OPEN);
    }
    let mut defs = json!({});
    if let Some(components) = document.get("components") {
        keys(components, &["schemas"])?;
        defs = components["schemas"].clone();
        if !defs.as_object().is_some_and(|d| d.len() <= 16) {
            return Err(LIMIT);
        }
        rewrite(&mut defs)?;
        Schema::compile(&json!({"$defs":defs}))?;
    }
    let mut contracts = json!({});
    let mut routes = vec![];
    let mut samples = json!({});
    let mut budget = PROJECT_BYTES;
    for (path, item) in document["paths"].as_object().ok_or(OPEN)? {
        for (verb, op) in keys(item, &["get", "post", "put", "patch", "delete"])? {
            keys(
                op,
                &["operationId", "parameters", "requestBody", "responses"],
            )?;
            let operation = op["operationId"]
                .as_str()
                .filter(|id| safe(id))
                .ok_or(OPEN)?;
            let mut inputs = json!({});
            let mut target = path.clone();
            let mut names: BTreeSet<_> = parts(path)?.into_iter().filter_map(param).collect();
            if let Some(params) = op.get("parameters") {
                for item in params
                    .as_array()
                    .filter(|values| values.len() <= 32)
                    .ok_or(OPEN)?
                {
                    keys(item, &["name", "in", "required", "schema"])?;
                    let name = item["name"].as_str().filter(|s| safe(s)).ok_or(OPEN)?;
                    let src = item["in"].as_str().ok_or(OPEN)?;
                    let schema = resolve(&item["schema"], &defs)?;
                    match src {
                        "path" if names.remove(name) && item["required"] == true => {
                            match schema["type"].as_str() {
                                Some("integer") => {
                                    target = target
                                        .replace(&format!("{{{name}}}"), &format!("{{{name}:int}}"))
                                }
                                Some("string") => (),
                                _ => return Err(OPEN),
                            }
                        }
                        "query" if schema["type"] == "string" => (),
                        "header"
                            if schema["type"] == "string"
                                && http::allowed_header(name)
                                && name == name.to_ascii_lowercase() => {}
                        "cookie" if schema["type"] == "string" && name.starts_with("fixture_") => {}
                        _ => return Err(OPEN),
                    }
                    if let Some(required) = item.get("required")
                        && !required.is_boolean()
                    {
                        return Err(OPEN);
                    }
                    if inputs.get(src).is_none() {
                        inputs[src] = json!({"type":"object","properties":{},"required":[]})
                    }
                    if inputs[src]["properties"].get(name).is_some() {
                        return Err(COLLISION);
                    }
                    inputs[src]["properties"][name] = schema;
                    if item["required"] == true {
                        inputs[src]["required"]
                            .as_array_mut()
                            .ok_or(OPEN)?
                            .push(json!(name))
                    }
                }
            }
            if !names.is_empty() {
                return Err(OPEN);
            }
            if let Some(request) = op.get("requestBody") {
                keys(request, &["required", "content"])?;
                if request["required"] != true || verb == "get" {
                    return Err(OPEN);
                }
                let (schema, example) = payload(&request["content"], &defs)?;
                inputs["body"] = schema;
                samples[operation] = example;
            }
            let replies = op["responses"]
                .as_object()
                .filter(|m| m.len() == 1)
                .ok_or(OPEN)?;
            let (status, reply) = replies.iter().next().ok_or(OPEN)?;
            keys(reply, &["description", "content"])?;
            if !reply["description"].is_string() || status.len() != 3 {
                return Err(OPEN);
            }
            let (out, example) = payload(&reply["content"], &defs)?;
            let code = status.parse::<u16>().map_err(|_| OPEN)?;
            let route = json!({"id":operation,"method":verb.to_uppercase(),"path":target,"auth":auth,
                "response":{"status":code,"framing":"json","records":[example]}});
            let contract = json!({"schema":VERSION,"inputs":inputs,"output":out});
            budget = budget
                .checked_sub(route.to_string().len() + contract.to_string().len())
                .ok_or(LIMIT)?;
            routes.push(route);
            contracts[operation] = contract;
        }
    }
    if routes.is_empty() {
        return Err(OPEN);
    }
    let project = json!({"schema":"antigem.services/v1","id":id,"services":[{"kind":"http","id":service,
        "document":{"schema":"antigem.routes/v2","routes":routes},"contracts":contracts}]});
    Plan::compile(serde_json::from_value(project.clone()).map_err(|_| OPEN)?)?;
    Ok(
        json!({"project":project,"samples":samples,"review_required":true,
        "diagnostics":["references_inlined","descriptions_and_info_not_preserved","host_auth_external"]}),
    )
}

pub(in crate::server::custom::services) fn export(
    source: Project,
    service: String,
    samples: Value,
) -> Result<Value> {
    let plan = Plan::compile(source)?;
    let Some(Service::Http {
        document,
        identity: None,
        database: None,
        conditions,
        uploads,
        contracts,
        behaviors,
        ..
    }) = plan.lookup(&service)
    else {
        return Err(LOSS);
    };
    if !behaviors.is_empty()
        || !conditions.is_empty()
        || !uploads.is_empty()
        || document.schema != "antigem.routes/v2"
        || document.routes.is_empty()
    {
        return Err(LOSS);
    }
    let mut paths = json!({});
    let account = &document.routes[0].auth;
    for r in &document.routes {
        if r.response.framing != Framing::Json
            || !r.extract.is_empty()
            || !r.response.headers.is_empty()
            || r.path.contains(":*}")
            || r.path.contains(":string}")
            || &r.auth != account
            || matches!(r.method.as_str(), "OPTIONS" | "HEAD")
        {
            return Err(LOSS);
        }
        let spec = contracts.get(&r.id).ok_or(LOSS)?;
        keys(spec, &["schema", "inputs", "output"]).map_err(|_| LOSS)?;
        let mut params = vec![];
        let mut op = json!({"operationId":r.id});
        for (src, value) in spec["inputs"].as_object().ok_or(LOSS)? {
            if src == "body" {
                let example = samples.get(&r.id).ok_or(LOSS)?;
                op["requestBody"] =
                    json!({"required":true,"content":{(MIME):{"example":example,"schema":value}}});
            } else {
                keys(value, &["type", "properties", "required"]).map_err(|_| LOSS)?;
                if value["type"] != "object" {
                    return Err(LOSS);
                }
                for (name, schema) in value["properties"].as_object().ok_or(LOSS)? {
                    let required = value["required"]
                        .as_array()
                        .is_some_and(|a| a.contains(&json!(name)));
                    params.push(json!({"in":src,"name":name,"required":required,"schema":schema}));
                }
            }
        }
        if !params.is_empty() {
            op["parameters"] = json!(params)
        }
        op["responses"] = json!({(r.response.status.to_string()):{"description":"Synthetic example",
            "content":{(MIME):{"schema":spec["output"],"example":r.response.records[0]}}}});
        let path = r.path.replace(":int}", "}");
        if paths.get(&path).is_none() {
            paths[&path] = json!({})
        }
        paths[&path][r.method.to_lowercase()] = op;
    }
    let doc =
        json!({"openapi":"3.1.1","info":{"title":plan.source.id,"version":"1"},"paths":paths});
    let again = import(
        plan.source.id.clone(),
        service,
        account.clone(),
        doc.clone(),
    )?;
    let back = &again["project"]["services"][0];
    if back["contracts"] != json!(contracts) {
        return Err(LOSS);
    }
    for route in &document.routes {
        if !back["document"]["routes"].as_array().is_some_and(|rows| {
            rows.iter()
                .any(|row| row["id"] == route.id && row["path"] == route.path)
        }) {
            return Err(LOSS);
        }
    }
    Ok(
        json!({"document":doc,"diagnostics":["host_auth_external","example_contracts_round_trip_checked"]}),
    )
}
