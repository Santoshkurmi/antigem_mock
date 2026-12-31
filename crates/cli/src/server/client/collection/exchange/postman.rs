//! Explicit Postman v2.1.0 JSON subset. Scripts never enter an executable field.
use super::*;
use request::Pairs;
const SCHEMAS: [&str; 3] = [
    POSTMAN,
    "https://schema.postman.com/collection/v2.1.0/collection.json",
    "https://schema.getpostman.com/json/draft-07/collection/v2.1.0/collection.json",
];

fn disabled(v: &Value) -> Result<bool> {
    v.get("disabled")
        .map_or(Ok(false), |v| v.as_bool().ok_or(INVALID_FORMAT))
}
fn description(value: &Value) -> Result<Value> {
    match value {
        Value::String(s) => Ok(json!(s)),
        Value::Object(_) => Ok(json!(text(&value["content"])?)),
        _ => Err(INVALID_FORMAT),
    }
}
fn events(owner: &Value, at: &str, report: &mut Report) -> Result<()> {
    for (i, event) in list(owner, "event")?.iter().enumerate() {
        keys(event, &["listen", "script", "disabled", "id"])?;
        let code = &event["script"];
        keys(code, &["type", "exec", "name", "id"])?;
        if !matches!(event["listen"].as_str(), Some("test" | "prerequest"))
            || !code["exec"].is_string()
                && !code["exec"]
                    .as_array()
                    .is_some_and(|a| a.iter().all(Value::is_string))
        {
            return Err(UNSUPPORTED);
        }
        let reason = if disabled(event)? {
            "disabled_script_inert"
        } else {
            "script_inert"
        };
        report.kept(&format!("{at}/event/{i}"), reason);
    }
    Ok(())
}
fn auth(value: &Value, binding: Option<&str>, at: &str, report: &mut Report) -> Result<Value> {
    let kind = text(&value["type"])?;
    keys(value, &["type", kind])?;
    if kind == "noauth" {
        return Ok(json!("none"));
    }
    let scheme = match kind {
        "basic" => "basic",
        "bearer" => "bearer",
        "apikey" => "key",
        _ => return Err(UNSUPPORTED),
    };
    if binding.is_none() {
        return Err(SECRET);
    }
    let mut found = BTreeSet::new();
    for part in list(value, kind)? {
        keys(part, &["key", "value", "type"])?;
        let key = text(&part["key"])?;
        if !found.insert(key) {
            return Err(INVALID_FORMAT);
        }
        let value = text(&part["value"])?;
        match (kind, key) {
            ("apikey", "key") if value.eq_ignore_ascii_case("x-api-key") => (),
            ("apikey", "in") if value == "header" => (),
            ("basic", "username" | "password") | ("bearer", "token") | ("apikey", "value") => {
                if !value
                    .strip_prefix("{{")
                    .and_then(|v| v.strip_suffix("}}"))
                    .is_some_and(identifier)
                {
                    return Err(SECRET);
                }
            }
            _ => return Err(UNSUPPORTED),
        }
    }
    let valid = match scheme {
        "basic" => found.len() == 2,
        "key" => found.len() == 3,
        _ => found.len() == 1,
    };
    if !valid {
        return Err(INVALID_FORMAT);
    }
    report.loss(at, "bind_a_new_synthetic_identity");
    Ok(json!(scheme))
}
fn variables(rows: &[Value], env: bool, at: &str, report: &mut Report) -> Result<Value> {
    let mut out = Map::new();
    let mut seen = BTreeSet::new();
    for (i, row) in rows.iter().enumerate() {
        keys(
            row,
            &[
                "key",
                "id",
                "value",
                "type",
                "name",
                "description",
                "disabled",
                "enabled",
                "system",
            ],
        )?;
        let field = format!("{at}/{i}");
        let k = text(&row["key"])?;
        if !identifier(k) || !seen.insert(k) {
            return Err(INVALID_FORMAT);
        }
        if request::private_name(k) || row["type"] == "secret" || row["system"] == true {
            return Err(SECRET);
        }
        let v = text(&row["value"])?;
        if k == "baseUrl" {
            if !matches!(v, "" | "https://shop.invalid" | "{{baseUrl}}")
                && !v.strip_prefix("http://127.0.0.1:").is_some_and(|s| {
                    s.split_once("/services/v1/")
                        .is_some_and(|(port, service)| {
                            port.parse::<u16>().is_ok() && identifier(service)
                        })
                })
            {
                return Err(UNSUPPORTED);
            }
            report.loss(&field, "base_rebound_to_simulator");
            continue;
        }
        if mock_core::pack::sensitive(v) {
            return Err(SECRET);
        }
        let enabled = row
            .get("enabled")
            .map_or(Ok(true), |v| v.as_bool().ok_or(INVALID_FORMAT))?;
        if disabled(row)? || !enabled {
            report.kept(&field, "disabled_variable");
            continue;
        }
        if row
            .get("type")
            .is_some_and(|v| !matches!(v.as_str(), Some("string" | "default" | "any")))
        {
            return Err(UNSUPPORTED);
        }
        if !env && row.get("enabled").is_some() {
            return Err(INVALID_FORMAT);
        }
        out.insert(k.into(), json!(v));
    }
    Ok(Value::Object(out))
}
pub(super) fn environment(raw: &str, report: &mut Report) -> Result<Value> {
    let doc = checked(raw)?;
    keys(
        &doc,
        &[
            "id",
            "name",
            "values",
            "_postman_variable_scope",
            "_postman_exported_at",
            "_postman_exported_using",
        ],
    )?;
    if !doc["name"].is_string()
        || !doc["values"].is_array()
        || doc
            .get("_postman_variable_scope")
            .is_some_and(|v| v != "environment")
    {
        return Err(INVALID_FORMAT);
    }
    report.mapped("/values", "public_environment_strings");
    variables(list(&doc, "values")?, true, "/values", report)
}

#[derive(Default)]
struct Walk {
    folders: Vec<Value>,
    rows: Vec<Row>,
    ids: BTreeSet<String>,
}
impl Walk {
    fn collect(
        &mut self,
        owner: &Value,
        parent: Option<&str>,
        path: &str,
        depth: u8,
        input: &Input,
        report: &mut Report,
    ) -> Result<()> {
        if depth > 8 || self.rows.len() > 48 || self.folders.len() > 16 {
            return Err(LIMIT);
        }
        for (i, node) in list(owner, "item")?.iter().enumerate() {
            let at = format!("{path}/item/{i}");
            let name = text(&node["name"])?;
            if name.is_empty() || name.len() > 128 {
                return Err(INVALID_FORMAT);
            }
            events(node, &at, report)?;
            if node.get("item").is_some() {
                keys(
                    node,
                    &[
                        "name",
                        "description",
                        "variable",
                        "item",
                        "event",
                        "auth",
                        "id",
                    ],
                )?;
                let id = node["id"]
                    .as_str()
                    .filter(|s| identifier(s))
                    .map_or_else(|| format!("folder{}", self.folders.len() + 1), String::from);
                let mut folder = json!({"id":id,"title":name});
                if let Some(p) = parent {
                    folder["parent"] = json!(p)
                }
                if let Some(v) = node.get("auth").filter(|v| !v.is_null()) {
                    folder["auth"] =
                        auth(v, input.binding.as_deref(), &format!("{at}/auth"), report)?
                }
                if let Some(v) = node.get("description") {
                    folder["description"] = description(v)?
                }
                if node.get("variable").is_some() {
                    variables(list(node, "variable")?, false, &at, report)?;
                    report.kept(&format!("{at}/variable"), "folder_variables_in_source");
                }
                self.folders.push(folder);
                self.collect(node, Some(&id), &at, depth + 1, input, report)?;
            } else {
                keys(
                    node,
                    &[
                        "name",
                        "id",
                        "description",
                        "variable",
                        "request",
                        "event",
                        "response",
                    ],
                )?;
                let candidate = node.get("id").map(text).transpose()?.unwrap_or(name);
                let id = if identifier(candidate) && !self.ids.contains(candidate) {
                    candidate.into()
                } else {
                    report.loss(&format!("{at}/id"), "generated_stable_id");
                    format!("request{}", self.rows.len() + 1)
                };
                if !self.ids.insert(id.clone()) {
                    return Err(INVALID_FORMAT);
                }
                let mut step = json!({"id":id,"description":name});
                if let Some(v) = node.get("description") {
                    step["description"] = description(v)?
                }
                if let Some(p) = parent {
                    step["folder"] = json!(p)
                }
                self.rows.push(Row {
                    path: at,
                    raw: node.clone(),
                    partial: step,
                });
                if self.rows.len() > 48 {
                    return Err(LIMIT);
                }
            }
        }
        Ok(())
    }
}
// A public environment must never turn an auth placeholder into a portable secret.
// Walk disabled as well as active scopes and original response requests.
fn references(value: &Value, aliases: &mut BTreeSet<String>, public: &mut BTreeSet<String>) {
    match value {
        Value::Array(rows) => {
            for row in rows {
                references(row, aliases, public)
            }
        }
        Value::Object(fields) => {
            for scope in ["variable", "values"] {
                if let Some(items) = fields.get(scope).and_then(Value::as_array) {
                    public.extend(
                        items
                            .iter()
                            .filter_map(|v| v["key"].as_str())
                            .map(str::to_owned),
                    );
                }
            }
            if let Some(auth) = fields.get("auth") {
                for kind in ["bearer", "apikey", "basic"] {
                    if let Some(items) = auth[kind].as_array() {
                        for item in items {
                            if let Some(key) = item["value"]
                                .as_str()
                                .and_then(|v| v.strip_prefix("{{"))
                                .and_then(|v| v.strip_suffix("}}"))
                            {
                                aliases.insert(key.to_owned());
                            }
                        }
                    }
                }
            }
            for child in fields.values() {
                references(child, aliases, public)
            }
        }
        _ => (),
    }
}
pub(super) fn begin(
    input: &Input,
    draft: &mut Value,
    report: &mut Report,
    env: &str,
) -> Result<Vec<Row>> {
    let doc = checked(&input.text)?;
    let (mut aliases, mut public) = (BTreeSet::new(), BTreeSet::new());
    references(&doc, &mut aliases, &mut public);
    if let Some(env) = &input.environment {
        references(&checked(env)?, &mut aliases, &mut public)
    }
    if !aliases.is_disjoint(&public) {
        return Err(SECRET);
    }
    keys(&doc, &["info", "auth", "item", "event", "variable"])?;
    keys(
        &doc["info"],
        &["name", "_postman_id", "schema", "description", "version"],
    )?;
    if text(&doc["info"]["name"])?.is_empty() || !SCHEMAS.contains(&text(&doc["info"]["schema"])?) {
        return Err(UNSUPPORTED);
    }
    if let Some(value) = doc["info"].get("description") {
        draft["description"] = description(value)?
    }
    if let Some(binding) = &input.binding {
        draft["binding"] = json!(binding)
    }
    if let Some(v) = doc.get("auth").filter(|v| !v.is_null()) {
        draft["auth"] = auth(v, input.binding.as_deref(), "/auth", report)?
    }
    if let Some(raw) = &input.environment {
        draft["environments"][env] = environment(raw, report)?
    }
    draft["variables"] = variables(list(&doc, "variable")?, false, "/variable", report)?;
    events(&doc, "", report)?;
    let mut walk = Walk::default();
    walk.collect(&doc, None, "", 0, input, report)?;
    draft["folders"] = json!(walk.folders);
    report.kept("/info", "source_metadata");
    report.mapped("/item", "depth_first_request_order");
    Ok(walk.rows)
}

fn pairs(rows: &[Value], at: &str, report: &mut Report) -> Result<Pairs> {
    let mut out = vec![];
    for (i, v) in rows.iter().enumerate() {
        keys(v, &["key", "value", "type", "description", "disabled"])?;
        let k = text(&v["key"])?;
        let value = text(&v["value"])?;
        if request::private_name(k) || credentials_in(value) {
            return Err(SECRET);
        }
        if v.get("type").is_some_and(|t| t != "text" && t != "string") {
            return Err(FILE);
        }
        if disabled(v)? {
            report.kept(&format!("{at}/{i}"), "disabled_field");
            continue;
        }
        out.push((k.to_owned(), value.to_owned()))
    }
    Ok(out)
}
fn target(
    raw: &Value,
    input: &Input,
    origin: &str,
    at: &str,
    report: &mut Report,
) -> Result<Value> {
    if raw.is_object() {
        keys(
            raw,
            &[
                "raw", "protocol", "host", "path", "port", "query", "variable",
            ],
        )?;
        if ["protocol", "host", "path", "port"]
            .iter()
            .any(|k| raw.get(*k).is_some())
        {
            report.kept(at, "raw_url_authoritative")
        }
    }
    let url = relative(
        raw.as_str()
            .unwrap_or_else(|| raw["raw"].as_str().unwrap_or_default()),
        &input.service,
        origin,
    )?;
    let mut request = json!({});
    let mut path = url;
    if raw.get("query").is_some() {
        let supplied = pairs(list(raw, "query")?, &format!("{at}/query"), report)?;
        if let Some((base, original)) = url.split_once('?') {
            path = base;
            let actual = form_urlencoded::parse(original.as_bytes())
                .into_owned()
                .collect::<Pairs>();
            if actual != supplied {
                report.loss(at, "structured_query_overrides_raw")
            }
        }
        request["query"] = json!(supplied)
    }
    let mut route = path.to_owned();
    for var in list(raw, "variable")? {
        let k = text(&var["key"])?;
        let value = text(&var["value"])?;
        let marker = format!(":{k}");
        if !identifier(k)
            || request::private_name(k)
            || disabled(var)?
            || !path.split('/').any(|s| s == marker)
            || request["path"].get(k).is_some()
        {
            return Err(INVALID_FORMAT);
        }
        route = route
            .split('/')
            .map(|s| {
                if s == marker {
                    format!("{{{k}}}")
                } else {
                    s.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        request["path"][k] = json!(value)
    }
    request["url"] = json!(route);
    Ok(request)
}
fn body(v: &Value, media: Option<String>, at: &str, report: &mut Report) -> Result<Value> {
    if disabled(v)? {
        let mut check = v.clone();
        check["disabled"] = json!(false);
        body(&check, media, at, report)?;
        report.kept(at, "disabled_body");
        return Ok(Value::Null);
    }
    match text(&v["mode"])? {
        "raw" => {
            keys(v, &["mode", "raw", "options", "disabled"])?;
            let raw = text(&v["raw"])?;
            plan::check_content(raw.as_bytes())?;
            let default = match v.pointer("/options/raw/language").and_then(Value::as_str) {
                Some("json") => "application/json",
                Some("xml") => "application/xml",
                Some("html") => "text/html",
                _ => "text/plain",
            };
            let media = media.unwrap_or_else(|| default.into());
            if request::mime(&media).is_err() {
                return Err(UNSUPPORTED);
            }
            Ok(json!({"kind":"raw","media":media,"value":raw}))
        }
        "urlencoded" => {
            keys(v, &["mode", "urlencoded", "disabled"])?;
            if media.is_some_and(|v| v != "application/x-www-form-urlencoded") {
                return Err(UNSUPPORTED);
            }
            let fields = pairs(list(v, "urlencoded")?, at, report)?;
            Ok(json!({"kind":"form","fields":fields}))
        }
        "formdata" => {
            keys(v, &["mode", "formdata", "disabled"])?;
            if media.is_some_and(|v| v != "multipart/form-data") {
                return Err(UNSUPPORTED);
            }
            let parts = pairs(list(v, "formdata")?, at, report)?
                .into_iter()
                .map(|(k, v)| json!({"name":k,"value":v}))
                .collect::<Vec<_>>();
            report.loss(at, "multipart_boundary_is_regenerated");
            Ok(json!({"kind":"multipart","parts":parts}))
        }
        "file" => Err(FILE),
        _ => Err(UNSUPPORTED),
    }
}
pub(super) fn step(row: &Row, input: &Input, origin: &str, report: &mut Report) -> Result<Value> {
    let mut result = row.partial.clone();
    let item = &row.raw;
    let request = &item["request"];
    let path = &row.path;
    let mut spec = if request.is_string() {
        let mut value = target(request, input, origin, path, report)?;
        value["method"] = json!("GET");
        value
    } else {
        keys(
            request,
            &["url", "auth", "method", "description", "header", "body"],
        )?;
        if let Some(a) = request.get("auth").filter(|v| !v.is_null()) {
            result["auth"] = auth(a, input.binding.as_deref(), path, report)?
        }
        if request.get("description").is_some() {
            report.kept(path, "request_description")
        }
        let mut spec = target(
            &request["url"],
            input,
            origin,
            &format!("{path}/request/url"),
            report,
        )?;
        spec["method"] = json!(text(&request["method"])?);
        let mut media = None;
        let mut headers = vec![];
        let items = pairs(
            list(request, "header")?,
            &format!("{path}/request/header"),
            report,
        )?;
        for (k, v) in items {
            if k.eq_ignore_ascii_case("content-type") {
                if media.replace(v).is_some() {
                    return Err(INVALID_FORMAT);
                }
            } else {
                headers.push((k, v))
            }
        }
        spec["headers"] = json!(headers);
        if let Some(v) = request.get("body").filter(|v| !v.is_null()) {
            let content = body(v, media, &format!("{path}/request/body"), report)?;
            if !content.is_null() {
                spec["body"] = content
            }
        } else if media.is_some() {
            return Err(UNSUPPORTED);
        }
        spec
    };
    if item.get("variable").is_some() {
        spec["variables"] = variables(list(item, "variable")?, false, path, report)?
    }
    let mut examples = vec![];
    for response in list(item, "response")? {
        keys(
            response,
            &[
                "id",
                "name",
                "code",
                "body",
                "status",
                "header",
                "responseTime",
                "originalRequest",
                "_postman_previewlanguage",
                "cookie",
            ],
        )?;
        if response
            .get("cookie")
            .is_some_and(|v| v.as_array().is_none_or(|v| !v.is_empty()))
        {
            return Err(SECRET);
        }
        if let Some(original) = response.get("originalRequest") {
            let probe = Row {
                path: format!("{path}/response/originalRequest"),
                raw: json!({"request":original}),
                partial: json!({"id":"source"}),
            };
            let mut ignored = Report::default();
            step(&probe, input, origin, &mut ignored)?;
            report.kept(&probe.path, "example_request_not_executed");
        }
        pairs(list(response, "header")?, path, report)?;
        let code = response["code"]
            .as_u64()
            .filter(|n| (100..=599).contains(n))
            .ok_or(INVALID_FORMAT)?;
        let raw = text(&response["body"])?;
        plan::check_content(raw.as_bytes())?;
        examples.push(json!({"status":code,"body":raw}));
        report.kept(&format!("{path}/response"), "response_metadata");
    }
    if examples.is_empty() {
        report.loss(
            &format!("{path}/status"),
            "default_200_review_expected_status",
        )
    }
    result["status"] = json!(
        examples
            .first()
            .and_then(|v| v["status"].as_u64())
            .unwrap_or(200)
    );
    if !examples.is_empty() {
        result["examples"] = json!(examples)
    }
    report.mapped(
        &format!("{path}/request"),
        &format!("step:{}", text(&result["id"])?),
    );
    result["request"] = spec;
    Ok(result)
}

fn fields(values: &Value) -> Result<Vec<Value>> {
    values.as_array().map_or(Ok(vec![]), |pairs| {
        pairs
            .iter()
            .map(|pair| Ok(json!({"key":text(&pair[0])?,"value":text(&pair[1])?})))
            .collect()
    })
}
fn variable_rows(values: &Value, env: bool) -> Vec<Value> {
    values
        .as_object()
        .into_iter()
        .flat_map(|m| m.iter())
        .map(|(k, v)| {
            let mut row = json!({"key":k,"value":v,"type":"string"});
            if env {
                row["enabled"] = json!(true)
            }
            row
        })
        .collect()
}
fn authorization(scheme: &Value, at: &str, notes: &mut Report) -> Result<Value> {
    notes.loss(at, "public_placeholders_only");
    Ok(match text(scheme)? {
        "basic" => {
            json!({"type":"basic","basic":[{"key":"username","value":"{{loginName}}","type":"string"},{"key":"password","value":"{{loginPass}}","type":"string"}]})
        }
        "bearer" | "refresh" => {
            json!({"type":"bearer","bearer":[{"key":"token","value":"{{sessionValue}}","type":"string"}]})
        }
        "key" => {
            json!({"type":"apikey","apikey":[{"key":"in","value":"header"},{"key":"key","value":"X-API-Key"},{"key":"value","value":"{{localKey}}"}]})
        }
        "cookie" => {
            notes.loss(at, "cookie_jar_not_exported");
            json!({"type":"noauth"})
        }
        _ => json!({"type":"noauth"}),
    })
}
fn item(step: &Value, report: &mut Report) -> Result<Value> {
    let spec = &step["request"];
    let id = text(&step["id"])?;
    let at = format!("/steps/{id}");
    let mut raw = text(&spec["url"])?.to_owned();
    let mut vars = vec![];
    if let Some(params) = spec["path"].as_object() {
        for (k, v) in params {
            let key = format!("{{{k}}}");
            if !raw.split('/').any(|p| p == key) {
                return Err(UNSUPPORTED);
            }
            raw = raw.replace(&key, &format!(":{k}"));
            vars.push(json!({"key":k,"value":v}))
        }
    }
    let mut url = json!({"raw":format!("{{{{baseUrl}}}}{raw}")});
    if !vars.is_empty() {
        url["variable"] = json!(vars)
    }
    let query = fields(&spec["query"])?;
    if !query.is_empty() {
        if raw.contains('?') {
            return Err(UNSUPPORTED);
        }
        let mut encoded = form_urlencoded::Serializer::new(String::new());
        for row in &query {
            encoded.append_pair(text(&row["key"])?, text(&row["value"])?);
        }
        url["raw"] = json!(format!("{{{{baseUrl}}}}{raw}?{}", encoded.finish()));
        url["query"] = json!(query)
    }
    let mut request = json!({"method":spec["method"],"url":url});
    if let Some(a) = step.get("auth").filter(|v| !v.is_null()) {
        request["auth"] = authorization(a, &at, report)?
    }
    let mut headers = fields(&spec["headers"])?;
    let body = &spec["body"];
    match body["kind"].as_str().unwrap_or("empty") {
        "empty" => (),
        "text" | "raw" | "json" => {
            let (media, value) = match text(&body["kind"])? {
                "json" => ("application/json", body["value"].to_string()),
                "raw" => (text(&body["media"])?, text(&body["value"])?.to_owned()),
                _ => ("text/plain", text(&body["value"])?.to_owned()),
            };
            headers.push(json!({"key":"Content-Type","value":media}));
            request["body"] = json!({"mode":"raw","raw":value})
        }
        "form" => {
            request["body"] = json!({"mode":"urlencoded","urlencoded":fields(&body["fields"])?})
        }
        "multipart" => {
            let mut entries = vec![];
            for part in list(body, "parts")? {
                if !part["filename"].is_null()
                    || !part["media"].is_null()
                    || !part["base64"].is_null()
                {
                    return Err(FILE);
                }
                entries.push(json!({"key":part["name"],"value":part["value"],"type":"text"}))
            }
            request["body"] = json!({"mode":"formdata","formdata":entries})
        }
        _ => return Err(UNSUPPORTED),
    }
    request["header"] = json!(headers);
    let mut result = json!({"name":id,"id":id,"request":request});
    if let Some(d) = step.get("description") {
        result["description"] = d.clone()
    }
    if spec.get("variables").is_some() {
        result["variable"] = json!(variable_rows(&spec["variables"], false))
    }
    let mut examples = vec![];
    for example in list(step, "examples")? {
        let raw = &example["body"];
        if !example["status"].is_u64() {
            return Err(UNSUPPORTED);
        }
        examples.push(json!({"code":example["status"],"body":raw.as_str().map_or_else(||raw.to_string(),String::from)}));
    }
    if examples.first().is_none_or(|v| v["code"] != step["status"]) {
        report.loss(&format!("{at}/status"), "expectation_not_an_example")
    }
    if !examples.is_empty() {
        result["response"] = json!(examples)
    }
    for field in [
        "checks",
        "branch",
        "depends",
        "wait_ms",
        "capture",
        "max_visits",
        "tags",
    ] {
        if step.get(field).is_some() {
            report.loss(&format!("{at}/{field}"), "workflow_field_not_exported")
        }
    }
    if spec.get("timeout_ms").is_some() {
        report.loss(
            &format!("{at}/request/timeout_ms"),
            "client_timeout_not_exported",
        )
    }
    Ok(result)
}
fn folder(
    v: &Value,
    parent: Option<&str>,
    report: &mut Report,
    order: &mut Vec<String>,
) -> Result<Vec<Value>> {
    let mut items = vec![];
    for f in list(v, "folders")?
        .iter()
        .filter(|f| f["parent"].as_str() == parent)
    {
        let id = text(&f["id"])?;
        let mut node = json!({"name":f["title"],"id":id,"item":folder(v,Some(id),report,order)?});
        if let Some(a) = f.get("auth") {
            node["auth"] = authorization(a, &format!("/folders/{id}/auth"), report)?
        }
        if let Some(d) = f.get("description") {
            node["description"] = d.clone()
        }
        if f.get("tags").is_some() {
            report.loss(&format!("/folders/{id}/tags"), "tags_not_exported")
        }
        items.push(node)
    }
    for s in list(v, "steps")?
        .iter()
        .filter(|s| s["folder"].as_str() == parent)
    {
        order.push(text(&s["id"])?.to_owned());
        items.push(item(s, report)?)
    }
    Ok(items)
}
pub(super) fn export(
    v: &Value,
    c: &Collection,
    env: &str,
    format: &str,
    report: &mut Report,
) -> Result<Value> {
    if !c.environments.contains_key(env) {
        return Err(INVALID_FORMAT);
    }
    if format == "environment" {
        report.mapped(&format!("/environments/{env}"), "public_variables_only");
        return Ok(
            json!({"name":env,"_postman_variable_scope":"environment","values":variable_rows(&v["environments"][env],true)}),
        );
    }
    let mut order = vec![];
    let items = folder(v, None, report, &mut order)?;
    if order.iter().ne(c.steps.iter().map(|s| &s.id)) {
        report.loss("/steps", "requests_grouped_by_folder")
    }
    for field in ["tags", "binding", "setup", "teardown", "start"] {
        if v.get(field).is_some() {
            report.loss(&format!("/{field}"), "native_only")
        }
    }
    report.loss("/environments", "export_environment_separately");
    report.loss("/steps", "linear_postman_order_without_scripts");
    let mut result = json!({"info":{"name":v["id"],"schema":POSTMAN},"item":items,"variable":variable_rows(&v["variables"],false)});
    if let Some(auth) = v.get("auth") {
        result["auth"] = authorization(auth, "/auth", report)?
    }
    if let Some(d) = v.get("description") {
        result["info"]["description"] = d.clone()
    }
    Ok(result)
}
