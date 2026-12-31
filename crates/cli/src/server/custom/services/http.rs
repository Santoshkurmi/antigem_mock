//! Explicit v2 routing and typed selectors. The v1 designer retains its own
//! matching contract. No selector can see the host authorization header.
use super::*;
use hyper::HeaderMap;
pub(super) const MEDIA: Diagnostic = Diagnostic("unsupported_media");
pub(super) const METHOD: Diagnostic = Diagnostic("method_not_allowed");
pub(super) const ACCEPT: Diagnostic = Diagnostic("not_acceptable");
const MANY: Diagnostic = Diagnostic("ambiguous_value");
const CONVERT: Diagnostic = Diagnostic("invalid_conversion");
const ENCODING: Diagnostic = Diagnostic("invalid_encoding");
const SIZE: usize = 65536;
const PAIRS: usize = 128;

pub(super) fn known(method: &str) -> bool {
    matches!(
        method,
        "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS"
    )
}

fn segment(input: &str) -> Result<String> {
    let s = percent(input, false)?;
    if s.is_empty()
        || s.len() > 128
        || s.contains(['/', '\\', '%', '?', '#'])
        || matches!(s.as_str(), "." | "..")
        || mock_core::pack::sensitive(&s)
    {
        return Err(BAD);
    }
    Ok(s)
}

fn percent(raw: &str, plus: bool) -> Result<String> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut input = raw.bytes();
    while let Some(b) = input.next() {
        let byte = match b {
            b'%' => {
                let mut digit = || {
                    input
                        .next()
                        .and_then(|c| (c as char).to_digit(16))
                        .ok_or(ENCODING)
                };
                (digit()? * 16 + digit()?) as u8
            }
            b'+' if plus => b' ',
            _ => b,
        };
        if byte.is_ascii_control() {
            return Err(ENCODING);
        }
        bytes.push(byte);
    }
    String::from_utf8(bytes).map_err(|_| ENCODING)
}

#[derive(PartialEq)]
enum Part {
    Literal(String),
    Capture(String),
    Integer(String),
    Tail(String),
}
impl Part {
    fn parse(raw: &str, last: bool) -> Result<Self> {
        if let Some(spec) = param(raw) {
            let (key, kind) = spec.split_once(':').unwrap_or((spec, "string"));
            if !safe(key) {
                return Err(BAD);
            }
            match kind {
                "string" => Ok(Self::Capture(key.into())),
                "int" => Ok(Self::Integer(key.into())),
                "*" if last => Ok(Self::Tail(key.into())),
                _ => Err(BAD),
            }
        } else if raw.contains(['{', '}']) {
            Err(BAD)
        } else {
            Ok(Self::Literal(segment(raw)?))
        }
    }
    fn key(&self) -> Option<&str> {
        match self {
            Self::Literal(_) => None,
            Self::Capture(k) | Self::Integer(k) | Self::Tail(k) => Some(k),
        }
    }
}
pub(super) fn integer(raw: &str) -> Option<i64> {
    raw.parse()
        .ok()
        .filter(|v: &i64| v.unsigned_abs() <= 9007199254740991 && v.to_string() == raw)
}
fn overlap(a: &[Part], b: &[Part]) -> bool {
    use Part::*;
    for (x, y) in a.iter().zip(b) {
        match (x, y) {
            (Tail(_), _) | (_, Tail(_)) => return true,
            (Literal(a), Literal(b)) if a != b => return false,
            (Literal(value), Integer(_)) | (Integer(_), Literal(value))
                if integer(value).is_none() =>
            {
                return false;
            }
            _ => (),
        }
    }
    a.len() == b.len()
}

#[derive(Clone, Copy, PartialEq)]
enum Convert {
    Identity,
    Int,
    Bool,
    Text,
    Exists,
}
struct Selector {
    source: String,
    key: String,
    many: bool,
    optional: bool,
    convert: Convert,
}
pub(super) fn allowed_header(name: &str) -> bool {
    matches!(
        name,
        "accept-language" | "content-language" | "x-request-id"
    ) || (name.starts_with("x-client-")
        && name.len() <= 64
        && safe(name)
        && !["key", "auth", "token", "secret", "cookie", "password"]
            .iter()
            .any(|part| name.contains(part)))
}
impl Selector {
    fn compile(expression: &str, params: &BTreeSet<&str>) -> Result<Self> {
        if expression.is_empty() || expression.len() > 256 {
            return Err(BAD);
        }
        let (field, cast) = expression.split_once('|').unwrap_or((expression, "native"));
        let convert = match cast {
            "int" => Convert::Int,
            "bool" => Convert::Bool,
            "string" => Convert::Text,
            "native" => Convert::Identity,
            "exists" => Convert::Exists,
            _ => return Err(BAD),
        };
        let optional = field.ends_with('?');
        let field = field.strip_suffix('?').unwrap_or(field);
        let many = field.ends_with("[]");
        let field = field.strip_suffix("[]").unwrap_or(field);
        let (source, key) = field.split_once('.').unwrap_or((field, ""));
        let mut key = key.to_owned();
        let valid = match source {
            "claim" => {
                !many
                    && matches!(
                        key.as_str(),
                        "subject"
                            | "tenant"
                            | "roles"
                            | "scopes"
                            | "scheme"
                            | "issuer"
                            | "audience"
                    )
            }
            "file" | "part" => uploads::selector(&key, source),
            "path" => !many && params.contains(key.as_str()),
            "query" | "form" => {
                safe(&key)
                    && !matches!(
                        key.to_ascii_lowercase().as_str(),
                        "access_token"
                            | "token"
                            | "authorization"
                            | "api_key"
                            | "password"
                            | "secret"
                    )
            }
            "filter" => key.split_once('.').is_some_and(|(name, op)| {
                safe(name)
                    && matches!(
                        op,
                        "gt" | "lt" | "eq" | "ne" | "gte" | "lte" | "in" | "contains"
                    )
            }),
            "header" => {
                key.make_ascii_lowercase();
                allowed_header(&key)
            }
            "cookie" => key.starts_with("fixture_") && safe(&key),
            "body" => {
                !many && !key.is_empty() && key.split('.').count() <= 16 && key.split('.').all(safe)
            }
            "text" => !many && field == "text",
            "binary" => !many && matches!(key.as_str(), "size" | "sha256"),
            _ => false,
        };
        if !valid {
            return Err(BAD);
        }
        Ok(Self {
            source: source.into(),
            key,
            many,
            optional,
            convert,
        })
    }

    fn convert(&self, value: Value) -> Result<Value> {
        match self.convert {
            Convert::Int => match value {
                Value::String(s) => integer(&s).map(|n| json!(n)).ok_or(CONVERT),
                Value::Number(n) => integer(&n.to_string()).map(|n| json!(n)).ok_or(CONVERT),
                _ => Err(CONVERT),
            },
            Convert::Bool => match value {
                Value::Bool(_) => Ok(value),
                Value::String(s) if s == "true" || s == "false" => Ok(json!(s == "true")),
                _ => Err(CONVERT),
            },
            Convert::Text if value.is_boolean() || value.is_number() => {
                Ok(json!(value.to_string()))
            }
            Convert::Text if !value.is_string() => Err(CONVERT),
            _ => Ok(value),
        }
    }

    fn bind(&self, input: &Input<'_>) -> Result<(Value, Value)> {
        let one = |value: Option<Value>| value.into_iter().collect::<Vec<_>>();
        let strings = |pairs: &Pairs| {
            pairs
                .iter()
                .filter(|(k, _)| k == &self.key)
                .map(|(_, s)| json!(s))
                .collect::<Vec<_>>()
        };
        let mut raw = match self.source.as_str() {
            "claim" => one(input.claims.get(&self.key).cloned()),
            "file" | "part" => match &input.body {
                Body::Upload(batch) => batch.values(&self.source, &self.key)?,
                _ => return Err(http::MEDIA),
            },
            "query" => strings(&input.query),
            "filter" => strings(&input.filters),
            "path" => one(input.path.get(&self.key).cloned()),
            "form" => match &input.body {
                Body::Form(data) => strings(data),
                _ => return Err(MEDIA),
            },
            "header" => input
                .headers
                .get_all(&self.key)
                .iter()
                .map(|v| v.to_str().map(|s| json!(s)).map_err(|_| ENCODING))
                .collect::<Result<Vec<_>>>()?,
            "cookie" => strings(&input.cookies),
            "body" => match &input.body {
                Body::Json(value) => {
                    let mut node = Some(value);
                    for key in self.key.split('.') {
                        node = match node {
                            Some(Value::Object(obj)) => obj.get(key),
                            Some(Value::Array(items)) => {
                                items.get(key.parse::<usize>().map_err(|_| CONVERT)?)
                            }
                            None => None,
                            _ => return Err(CONVERT),
                        };
                    }
                    one(node.cloned())
                }
                _ => return Err(MEDIA),
            },
            "text" => match input.body {
                Body::Text(value) => vec![json!(value)],
                _ => return Err(MEDIA),
            },
            "binary" => match input.body {
                Body::Binary(bytes) => vec![if self.key == "size" {
                    json!(bytes.len())
                } else {
                    json!(hash(bytes))
                }],
                _ => return Err(MEDIA),
            },
            _ => return Err(INVALID),
        };
        let count = raw.len();
        if count > 1 && !self.many {
            return Err(MANY);
        }
        let value = if self.convert == Convert::Exists {
            json!(count > 0)
        } else if count == 0 && !self.optional {
            return Err(MISSING);
        } else if self.many {
            Value::Array(
                raw.into_iter()
                    .map(|v| self.convert(v))
                    .collect::<Result<_>>()?,
            )
        } else if let Some(v) = raw.pop() {
            self.convert(v)?
        } else {
            Value::Null
        };
        let shape = if count == 0 {
            "missing"
        } else {
            match &value {
                Value::Null => "null",
                Value::String(s) if s.is_empty() => "empty",
                Value::String(_) => "string",
                Value::Bool(_) => "boolean",
                Value::Number(_) => "number",
                Value::Array(_) => "array",
                Value::Object(_) => "object",
            }
        };
        let encoded = value.to_string();
        if encoded.len() > 16384 {
            return Err(LIMIT);
        }
        if mock_core::pack::sensitive(&encoded)
            && !(self.source == "claim" && self.key == "scheme" && value == "api_key")
        {
            return Err(BAD);
        }
        Ok((
            value,
            json!({"origin":self.source,"count":count,"shape":shape}),
        ))
    }
}

type Pairs = Vec<(String, String)>;
pub(super) fn pairs(raw: &str) -> Result<Pairs> {
    if raw.is_empty() {
        return Ok(vec![]);
    }
    let mut output = vec![];
    for pair in raw.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent(key, true)?;
        let value = percent(value, true)?;
        if key.is_empty() || key.len() > 128 || value.len() > 4096 || output.len() >= PAIRS {
            return Err(LIMIT);
        }
        output.push((key, value));
    }
    Ok(output)
}

fn filters(pairs: &Pairs) -> Result<Pairs> {
    let mut output = vec![];
    for (name, value) in pairs {
        if let Some(spec) = name.strip_prefix("filter[") {
            let (field, op) = spec
                .strip_suffix(']')
                .and_then(|s| s.split_once("]["))
                .ok_or(BAD)?;
            if !safe(field)
                || !matches!(
                    op,
                    "gt" | "lt" | "eq" | "ne" | "gte" | "lte" | "in" | "contains"
                )
            {
                return Err(BAD);
            }
            output.push((format!("{field}.{op}"), value.clone()));
        }
    }
    Ok(output)
}

enum Body<'a> {
    Upload(uploads::Batch),
    Empty,
    Json(Value),
    Form(Pairs),
    Text(&'a str),
    Binary(&'a [u8]),
}
impl<'a> Body<'a> {
    fn parse(headers: &HeaderMap, raw: &'a [u8]) -> Result<Self> {
        if raw.len() > SIZE {
            return Err(LIMIT);
        }
        if headers.contains_key("content-encoding")
            || headers.get_all("content-type").iter().count() > 1
        {
            return Err(MEDIA);
        }
        let Some(v) = headers.get("content-type") else {
            return if raw.is_empty() {
                Ok(Self::Empty)
            } else {
                Err(MEDIA)
            };
        };
        let mut media = v.to_str().map_err(|_| MEDIA)?.split(';');
        let name = media.next().ok_or(MEDIA)?.trim().to_ascii_lowercase();
        if let Some(param) = media.next()
            && (!param.trim().eq_ignore_ascii_case("charset=utf-8") || media.next().is_some())
        {
            return Err(MEDIA);
        }
        let text = || std::str::from_utf8(raw).map_err(|_| ENCODING);
        match name.as_str() {
            "application/json" => Ok(Self::Json(decode(raw, Format::Json)?)),
            "application/x-www-form-urlencoded" => Ok(Self::Form(pairs(text()?)?)),
            "text/plain" => Ok(Self::Text(text()?)),
            "application/octet-stream" => Ok(Self::Binary(raw)),
            _ => Err(MEDIA),
        }
    }
}
struct Input<'a> {
    claims: Value,
    body: Body<'a>,
    path: BTreeMap<String, Value>,
    headers: &'a HeaderMap,
    cookies: Pairs,
    query: Pairs,
    filters: Pairs,
}

fn cookies(headers: &HeaderMap) -> Result<Pairs> {
    let mut output = vec![];
    for value in headers.get_all("cookie") {
        for pair in value.to_str().map_err(|_| ENCODING)?.split(';') {
            let (key, value) = pair.trim().split_once('=').ok_or(BAD)?;
            if output.len() >= 32 || key.len() > 64 || value.len() > 1024 {
                return Err(LIMIT);
            }
            if key.starts_with("fixture_") {
                output.push((key.into(), value.into()))
            }
        }
    }
    Ok(output)
}

fn acceptable(headers: &HeaderMap, mime: &str) -> Result<()> {
    if !headers.contains_key("accept") {
        return Ok(());
    }
    let mut best = None;
    for value in headers.get_all("accept") {
        for range in value.to_str().map_err(|_| ACCEPT)?.split(',') {
            let mut fields = range.split(';');
            let name = fields.next().ok_or(ACCEPT)?.trim().to_ascii_lowercase();
            let rank = if name == mime {
                2
            } else if name == "*/*" {
                0
            } else if name
                .strip_suffix("/*")
                .is_some_and(|kind| mime.split('/').next() == Some(kind))
            {
                1
            } else {
                continue;
            };
            let mut q = 1.0;
            for param in fields {
                let (key, value) = param.trim().split_once('=').ok_or(ACCEPT)?;
                if !key.eq_ignore_ascii_case("q") {
                    return Err(ACCEPT);
                }
                q = value.parse::<f64>().map_err(|_| ACCEPT)?;
                if !(0.0..=1.0).contains(&q) {
                    return Err(ACCEPT);
                }
            }
            if best.is_none_or(|(r, prev)| rank > r || rank == r && q > prev) {
                best = Some((rank, q))
            }
        }
    }
    if best.is_some_and(|(_, q)| q > 0.0) {
        Ok(())
    } else {
        Err(ACCEPT)
    }
}

fn grouped(data: &Pairs) -> Value {
    let mut grouped: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, value) in data {
        grouped.entry(name).or_default().push(value);
    }
    let mut row = json!({});
    for (key, items) in grouped {
        row[key] = if items.len() == 1 {
            json!(items[0])
        } else {
            json!(items)
        };
    }
    row
}
impl Input<'_> {
    fn context(&self) -> Result<Value> {
        let mut headers = vec![];
        for (name, value) in self.headers {
            if allowed_header(name.as_str()) {
                headers.push((
                    name.to_string(),
                    value.to_str().map_err(|_| BAD)?.to_owned(),
                ));
            }
        }
        let mut context = json!({"path":self.path,"claim":self.claims,"query":grouped(&self.query),
            "header":grouped(&headers),"cookie":grouped(&self.cookies)});
        match &self.body {
            Body::Json(v) => context["body"] = v.clone(),
            Body::Form(pairs) => context["form"] = grouped(pairs),
            Body::Upload(batch) => {
                let (files, fields) = batch.contract_values();
                context["files"] = files;
                context["part"] = fields;
            }
            Body::Text(value) => context["body"] = json!(value),
            Body::Binary(data) => context["body"] = json!({"size":data.len()}),
            Body::Empty => (),
        }
        Ok(context)
    }
}
struct Pattern {
    behavior: Option<behavior::Program>,
    contract: Option<Box<contracts::Program>>,
    method: String,
    path: Vec<Part>,
    selectors: BTreeMap<String, Selector>,
}
impl Pattern {
    fn capture(&self, segments: &[String]) -> Option<BTreeMap<String, Value>> {
        if self.path.len() > segments.len()
            || self.path.len() != segments.len() && !matches!(self.path.last(), Some(Part::Tail(_)))
        {
            return None;
        }
        let mut vars = BTreeMap::new();
        for (i, part) in self.path.iter().enumerate() {
            let segment = &segments[i];
            match part {
                Part::Literal(l) if l != segment => return None,
                Part::Literal(_) => (),
                Part::Integer(k) => {
                    vars.insert(k.clone(), json!(integer(segment)?));
                }
                Part::Capture(k) => {
                    vars.insert(k.clone(), json!(segment));
                }
                Part::Tail(k) => {
                    vars.insert(k.clone(), json!(&segments[i..]));
                }
            }
        }
        Some(vars)
    }
}
pub(super) struct Router {
    patterns: Vec<Pattern>,
}
impl Router {
    pub(super) fn recheck(&self, document: &Document, decision: &Decision) -> Result<()> {
        let index = document
            .routes
            .iter()
            .position(|r| r.id == decision.route.id)
            .ok_or(MISS)?;
        if let Some(c) = &self.patterns[index].contract
            && c.checks_output()
            && c.output(&decode(&decision.payload, Format::Json)?, "default")?
                .is_some()
        {
            return Err(Diagnostic("script_validation"));
        }
        Ok(())
    }
    pub fn compile(
        doc: &Document,
        contracts: &BTreeMap<String, Value>,
        behaviors: &BTreeMap<String, Value>,
    ) -> Result<Self> {
        if contracts
            .keys()
            .chain(behaviors.keys())
            .any(|id| !doc.routes.iter().any(|r| r.id == *id))
        {
            return Err(INVALID);
        }

        if doc.routes.len() > 64 || json!(doc).to_string().len() > PROJECT_BYTES {
            return Err(LIMIT);
        }
        let mut ids = BTreeSet::new();
        let mut patterns = Vec::<Pattern>::new();
        for route in &doc.routes {
            if !safe(&route.id)
                || !safe(&route.auth)
                || !known(&route.method)
                || route.rule.is_some()
                || route.extension.is_some()
                || route.extract.len() > 48
                || !route.query.is_empty()
            {
                return Err(BAD);
            }
            if !ids.insert(&route.id) {
                return Err(COLLISION);
            }
            let parts = parts(&route.path)?;
            let path = parts
                .iter()
                .enumerate()
                .map(|(i, s)| Part::parse(s, i + 1 == parts.len()))
                .collect::<Result<Vec<_>>>()?;
            if matches!(path.first(),Some(Part::Literal(s)) if matches!(s.as_str(),"_auth"|"_files"|"control"|"health"|"services"|"custom"|"oauth"|"openai"|"anthropic"|"gemini"))
            {
                return Err(COLLISION);
            }
            if patterns
                .iter()
                .any(|prev| prev.method == route.method && overlap(&prev.path, &path))
            {
                return Err(COLLISION);
            }
            let mut params = BTreeSet::new();
            for key in path.iter().filter_map(Part::key) {
                if !params.insert(key) {
                    return Err(BAD);
                }
            }
            let mut selectors = BTreeMap::new();
            let mut names = BTreeSet::from(["index"]);
            for (key, value) in &route.extract {
                if !safe(key) || !names.insert(key.as_str()) {
                    return Err(BAD);
                }
                selectors.insert(key.clone(), Selector::compile(value, &params)?);
            }
            route.response.validate(&names)?;
            let contract = contracts
                .get(&route.id)
                .map(contracts::Program::compile)
                .transpose()?
                .map(Box::new);
            if contract.as_ref().is_some_and(|c| c.checks_output())
                && !matches!(route.response.framing, Framing::Json | Framing::Array)
            {
                return Err(INVALID);
            }
            let behavior = behaviors
                .get(&route.id)
                .map(|value| {
                    behavior::Program::compile(
                        value,
                        &names,
                        contract.as_ref().is_some_and(|p| p.checks_output()),
                        &route.method,
                    )
                })
                .transpose()?;
            patterns.push(Pattern {
                behavior,
                contract,
                method: route.method.clone(),
                path,
                selectors,
            });
        }
        Ok(Self { patterns })
    }

    fn segments(tail: &str) -> Result<Vec<String>> {
        if tail.len() > 4096 || tail.split('/').count() > 24 {
            return Err(LIMIT);
        }
        tail.split('/').map(segment).collect()
    }
    pub fn allow(&self, tail: &str) -> Option<String> {
        let segments = Self::segments(tail).ok()?;
        let mut methods = BTreeSet::new();
        for rule in &self.patterns {
            if rule.capture(&segments).is_some() {
                methods.insert(rule.method.as_str());
                if rule.method == "GET" {
                    methods.insert("HEAD");
                }
            }
        }
        Some(methods.into_iter().collect::<Vec<_>>().join(", "))
    }
    pub fn evaluate<'a>(
        &self,
        doc: &'a Document,
        conditions: &BTreeMap<String, Condition>,
        request: Incoming<'_>,
    ) -> Result<Decision<'a>> {
        let Incoming {
            method,
            uri,
            tail,
            account,
            policy,
            uploads,
            context,
            headers,
            body,
        } = request;
        let segments = Self::segments(tail)?;
        let mut matched = false;
        let mut selected = None;
        for (index, pattern) in self.patterns.iter().enumerate() {
            let Some(path) = pattern.capture(&segments) else {
                continue;
            };
            matched = true;
            if pattern.method == method {
                selected = Some((index, pattern, path));
                break;
            }
            if method == "HEAD" && pattern.method == "GET" {
                selected = Some((index, pattern, path))
            }
        }
        let (index, pattern, path) = selected.ok_or(if matched { METHOD } else { MISS })?;
        let route = &doc.routes[index];
        if route.auth != account {
            return Err(SCOPE);
        }
        if !matches!(method, "POST" | "PUT" | "PATCH" | "DELETE") && !body.is_empty() {
            return Err(BAD);
        }
        let claims = if let Some(policy) = policy {
            policy.authorize(&route.id, &path, context.principal)?
        } else if context.principal.is_some() {
            return Err(SCOPE);
        } else {
            Value::Null
        };
        let query = pairs(uri.query().unwrap_or_default())?;
        let mut input = Input {
            claims,
            body: if matches!(method, "GET" | "HEAD" | "OPTIONS")
                && body.is_empty()
                && !headers.contains_key("content-encoding")
            {
                Body::Empty
            } else if let Some(settings) = uploads.get(&route.id) {
                Body::Upload(settings.prepare(headers, body, context.store)?)
            } else {
                Body::parse(headers, body)?
            },
            headers,
            path,
            cookies: cookies(headers)?,
            filters: filters(&query)?,
            query,
        };
        let language = headers
            .get("accept-language")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.split([',', ';']).next())
            .map(str::trim)
            .unwrap_or("default");
        if let Some(contract) = &pattern.contract {
            let mut context = input.context()?;
            if let Some(problem) = contract.input(&mut context, language)? {
                return Ok(problem.decision(route));
            }
            if let Body::Json(ref mut body) = input.body {
                *body = context["body"].take();
            }
        }
        let mut vars = BTreeMap::new();
        let mut origins = BTreeMap::new();
        let mut budget = SIZE;
        for (name, selector) in &pattern.selectors {
            let (value, info) = selector.bind(&input)?;
            budget = budget.checked_sub(value.to_string().len()).ok_or(LIMIT)?;
            vars.insert(name.clone(), value);
            origins.insert(name.clone(), info);
        }
        let condition = conditions.get(&route.id);
        if condition.is_some_and(|c| vars.get(&c.field) != Some(&c.equals)) {
            return Err(MISS);
        }
        let fields = vars.clone();
        let (mime, mut payload, status, action) = if let Some(program) = &pattern.behavior {
            let result = program.render(route, &vars, &origins, &context.session, headers)?;
            if result.action.timing.manual
                && (method == "HEAD"
                    || uploads.contains_key(&route.id)
                    || result.payload.len() > 4096)
            {
                return Err(INVALID);
            }
            if let Some(error) = result.problem {
                return Ok(Decision {
                    route,
                    origins,
                    fields,
                    invalid: true,
                    negative: false,
                    status: result.status,
                    conditional: true,
                    head_length: None,
                    validation: Some(error),
                    batch: None,
                    mime: result.mime,
                    payload: result.payload,
                    action: Some(result.action),
                });
            }
            (
                result.mime,
                result.payload,
                result.status,
                Some(result.action),
            )
        } else {
            let (media, payload) = route.response.encode(&mut vars)?;
            (media, payload, route.response.status, None)
        };
        let mut validation = None;
        if let Some(contract) = &pattern.contract
            && status != 304
            && contract.checks_output()
        {
            let value = decode(&payload, Format::Json)?;
            if let Some(problem) = contract.output(&value, language)? {
                if !contract.intentional() {
                    return Ok(problem.decision(route));
                }
                validation = Some(problem.error)
            } else if contract.intentional() {
                return Err(Diagnostic("negative_fixture_valid"));
            }
        }
        acceptable(headers, mime.split(';').next().unwrap_or(mime))?;
        let head_length = (method == "HEAD").then_some(payload.len());
        if method == "HEAD" {
            payload.clear()
        }
        Ok(Decision {
            route,
            mime,
            payload,
            conditional: condition.is_some(),
            head_length,
            status,
            action,
            invalid: false,
            negative: validation.is_some(),
            validation,
            batch: if let Body::Upload(batch) = input.body {
                Some(batch)
            } else {
                None
            },
            origins,
            fields,
        })
    }
}

pub(super) struct Incoming<'a> {
    pub policy: Option<&'a identity::Policy>,
    pub uploads: &'a BTreeMap<String, uploads::Policy>,
    pub context: Execution<'a>,
    pub method: &'a str,
    pub uri: &'a Uri,
    pub tail: &'a str,
    pub account: &'a str,
    pub headers: &'a HeaderMap,
    pub body: &'a [u8],
}
pub(super) fn sample_headers(
    headers: &[(String, String)],
    content: Option<&str>,
) -> Result<HeaderMap> {
    if headers.len() > 32 {
        return Err(LIMIT);
    }
    let mut result = HeaderMap::new();
    for (name, value) in headers {
        let key = name.to_ascii_lowercase();
        if !(allowed_header(&key) || matches!(key.as_str(), "accept" | "cookie" | "if-none-match"))
            || value.len() > 2048
            || mock_core::pack::sensitive(value)
        {
            return Err(BAD);
        }
        let key = hyper::header::HeaderName::from_bytes(key.as_bytes()).map_err(|_| BAD)?;
        result.append(key, value.parse().map_err(|_| BAD)?);
    }
    if let Some(mime) = content {
        result.insert("content-type", mime.parse().map_err(|_| BAD)?);
    }
    Ok(result)
}
