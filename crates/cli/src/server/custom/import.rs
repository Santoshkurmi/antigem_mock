//! No resolver. Only inline OpenAPI example responses, requiring a second
//! preview and explicit activation after conversion.
use super::*;
const OPEN: Diagnostic = Diagnostic("unsupported_openapi");
fn subset<'a>(v: &'a Value, fields: &[&str]) -> Result<&'a serde_json::Map<String, Value>> {
    v.as_object()
        .filter(|m| m.keys().all(|k| fields.contains(&k.as_str())))
        .ok_or(OPEN)
}
pub(super) fn convert(v: Value, auth: String) -> Result<Document> {
    subset(&v, &["openapi", "info", "paths"])?;
    if !matches!(v["openapi"].as_str(), Some("3.1.0" | "3.0.3")) || !safe(&auth) {
        return Err(OPEN);
    }
    let info = subset(&v["info"], &["title", "version"])?;
    if !["title", "version"].iter().all(|k| {
        info.get(*k)
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    }) {
        return Err(OPEN);
    }
    let mut routes = vec![];
    for (path, item) in v["paths"].as_object().ok_or(OPEN)? {
        for (method, op) in subset(item, &["get", "post", "put", "patch", "delete"])? {
            subset(op, &["operationId", "parameters", "responses"])?;
            let id = op["operationId"].as_str().ok_or(OPEN)?;
            let mut query = vec![];
            let mut extract = BTreeMap::new();
            let mut path_keys: BTreeSet<_> = parts(path)?.into_iter().filter_map(param).collect();
            if let Some(params) = op.get("parameters") {
                for field in params.as_array().ok_or(OPEN)? {
                    subset(field, &["name", "in", "required", "schema"])?;
                    if field["required"] != true || field["schema"] != json!({"type":"string"}) {
                        return Err(OPEN);
                    }
                    let name = field["name"].as_str().ok_or(OPEN)?;
                    let source = field["in"].as_str().ok_or(OPEN)?;
                    match source {
                        "path" if path_keys.remove(name) => {}
                        "query" => query.push(name.to_owned()),
                        _ => return Err(OPEN),
                    }
                    if extract
                        .insert(name.into(), format!("{source}.{name}"))
                        .is_some()
                    {
                        return Err(OPEN);
                    }
                }
            }
            if !path_keys.is_empty() {
                return Err(OPEN);
            }
            let responses = op["responses"]
                .as_object()
                .filter(|m| m.len() == 1)
                .ok_or(OPEN)?;
            let (code, reply) = responses.iter().next().ok_or(OPEN)?;
            subset(reply, &["description", "content"])?;
            if !reply["description"].is_string() {
                return Err(OPEN);
            }
            subset(&reply["content"], &["application/json"])?;
            let example = subset(&reply["content"]["application/json"], &["example"])?
                .get("example")
                .ok_or(OPEN)?;
            let encoded = example.to_string();
            if encoded.contains("\"$get\"") || encoded.contains("\"$ref\"") {
                return Err(OPEN);
            }
            routes.push(Route {
                id: id.into(),
                method: method.to_uppercase(),
                path: path.clone(),
                auth: auth.clone(),
                query,
                extract,
                rule: None,
                extension: None,
                response: Output {
                    status: code.parse().map_err(|_| OPEN)?,
                    framing: Framing::Json,
                    records: vec![example.clone()],
                    event: None,
                    repeat: 1,
                    headers: BTreeMap::new(),
                },
            })
        }
    }
    if routes.is_empty() {
        return Err(OPEN);
    }
    Ok(Document {
        schema: "antigem.routes/v1".into(),
        routes,
    })
}
