use super::*;

pub(super) fn exports(index: &Value) -> Result<BTreeMap<String, String>> {
    let provenance = json!({"generator":GENERATOR,"source":index["source"],"revision":index["revision"],
        "losses":index["losses"],"guide":"reference.html#limits"});
    let info = json!({"title":index["project"],"version":format!("1.0.{}",index["revision"])});
    let mut api = json!({"openapi":"3.1.0","info":info,"paths":{},"components":{"schemas":{}},"x-antigem":provenance});
    let mut events = json!({"asyncapi":"2.6.0","info":info,"channels":{},"components":{"messages":{}},"x-antigem":provenance});
    let mut schema = json!({"$schema":"https://json-schema.org/draft/2020-12/schema","$defs":{},"title":index["project"],"x-antigem":provenance});
    for op in index["operations"].as_array().unwrap() {
        let id = op["id"].as_str().ok_or(BAD_DOC)?;
        let path = op["path"].as_str().ok_or(BAD_DOC)?;
        let verb = op["method"].as_str().ok_or(BAD_DOC)?.to_ascii_lowercase();
        let mut entry = json!({"operationId":id,"parameters":op["parameters"],"responses":{
            "default":{"description":"See the reference for request, scope, validation and concurrency failures."}},
            "x-antigem":{"link":format!("reference.html#op-{id}"),"rules":op["rules"],"workflow":op["workflow"],"identity":op["identity"],"retry":op["retry"],"effect":op["effect"]}});
        for key in ["input", "output"] {
            if op[key].is_null() {
                continue;
            }
            let field = format!("{id}.{key}");
            schema["$defs"][&field] = op[key].clone();
            api["components"]["schemas"][&field] = op[key].clone();
            let local = json!({"$ref":format!("#/components/schemas/{field}")});
            if key == "input" {
                let media = op["media"].as_str().ok_or(BAD_DOC)?;
                entry["requestBody"] = json!({"content":{(media):{"schema":local}}});
            } else {
                let media = op["response_media"].as_str().ok_or(BAD_DOC)?;
                let status = op["status"].to_string();
                entry["responses"][status] = json!({"description":"Declared fixture or collection response","content":{(media):{"schema":local}}});
            }
        }
        if !matches!(
            verb.as_str(),
            "get" | "post" | "put" | "patch" | "delete" | "head" | "options"
        ) || !api["paths"][path][&verb].is_null()
        {
            api["x-antigem"]["losses"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!(
                    "{id} has a method or overlapping template outside this export."
                )));
            continue;
        }
        api["paths"][path][verb] = entry;
    }
    for event in index["events"].as_array().unwrap() {
        let id = event["id"].as_str().ok_or(BAD_DOC)?;
        let direction = if event["direction"] == "receive" {
            "subscribe"
        } else {
            "publish"
        };
        schema["$defs"][format!("{id}.event")] = event["payload"].clone();
        events["components"]["messages"][id] = json!({"name":event["name"],"payload":event["payload"],
           "x-antigem":{"delivery":event["delivery"],"link":format!("reference.html#event-{id}")}});
        events["channels"][id] = json!({(direction):{"operationId":id,"message":{"$ref":format!("#/components/messages/{id}")}}});
    }
    Ok(BTreeMap::from([
        ("schema".into(), schema.to_string()),
        ("openapi".into(), api.to_string()),
        ("asyncapi".into(), events.to_string()),
    ]))
}
