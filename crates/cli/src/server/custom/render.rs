use super::*;
use mock_core::{
    input::Mode,
    rules::{Finish, Position, ResponsePlan},
};

type Vars = BTreeMap<String, Value>;
const HEADER: Diagnostic = Diagnostic("forbidden_route_header");
const MAX: usize = 131072;

impl Route {
    pub(super) fn extract(
        &self,
        s: &State,
        g: &Grant,
        head: &Parts,
        bytes: &[u8],
        params: &BTreeMap<&str, &str>,
    ) -> Result<Vars> {
        let mut vars = self.bindings(head.uri.query(), bytes, params)?;
        if let Some(rule) = &self.rule {
            let prompt = vars[&rule.prompt].as_str().ok_or(MISSING)?;
            let catalog = g
                .pinned
                .clone()
                .unwrap_or_else(|| s.registry.lock().unwrap().current.clone());
            let input = json!({"model":rule.model,"messages":[{"role":"user","content":prompt}]});
            let turn = super::super::inspect::normalize(
                input.to_string().as_bytes(),
                &catalog,
                Some(g),
                Mode::Strict,
            )
            .map_err(|_| SCOPE)?;
            let active = s
                .scenario
                .lock()
                .unwrap()
                .source()
                .ok_or(Diagnostic("scenario_missing"))?;
            let decision =
                active.scoped("openai", &turn, &mut Position::default(), false, &g.hints);
            if decision.reason.is_some()
                || decision.generator.is_some()
                || !decision.wire.calls.is_empty()
                || decision.wire.reasoning.is_some()
            {
                return Err(Diagnostic("unsupported_route_plan"));
            }
            let Some(ResponsePlan::Message {
                parts,
                finish: Finish::Stop,
                ..
            }) = decision.plan
            else {
                return Err(Diagnostic("route_miss"));
            };
            if parts.iter().map(String::len).sum::<usize>() > 4096 {
                return Err(LIMIT);
            }
            vars.insert("reply".into(), json!(parts.concat()));
        }
        Ok(vars)
    }
    pub(super) fn bindings(
        &self,
        raw_query: Option<&str>,
        bytes: &[u8],
        params: &BTreeMap<&str, &str>,
    ) -> Result<Vars> {
        let mut query = BTreeMap::new();
        for (key, value) in form_urlencoded::parse(raw_query.unwrap_or("").as_bytes()) {
            if !self.query.iter().any(|k| k == &key)
                || value.len() > 2048
                || query.insert(key.into_owned(), value.into_owned()).is_some()
            {
                return Err(BAD);
            }
        }
        if query.len() != self.query.len() {
            return Err(MISSING);
        }
        let data = if bytes.is_empty() {
            Value::Null
        } else {
            decode(bytes, Format::Json)?
        };
        let mut vars = Vars::new();
        for (id, selector) in &self.extract {
            let (kind, key) = selector.split_once('.').ok_or(BAD)?;
            let v = match kind {
                "body" => key
                    .split('.')
                    .try_fold(&data, |v, k| v.get(k))
                    .ok_or(MISSING)?
                    .clone(),
                "query" => json!(query.get(key).ok_or(MISSING)?),
                "path" => json!(params.get(key).ok_or(MISSING)?),
                _ => return Err(BAD),
            };
            if v.is_null()
                || v.is_object()
                || v.is_array()
                || v.to_string().len() > 4096
                || mock_core::pack::sensitive(&v.to_string())
            {
                return Err(BAD);
            }
            vars.insert(id.clone(), v);
        }
        Ok(vars)
    }
}
fn validate(v: &Value, names: &BTreeSet<&str>) -> Result<()> {
    match v {
        Value::Object(map) if map.contains_key("$get") => {
            if map.len() != 1 || !map["$get"].as_str().is_some_and(|n| names.contains(n)) {
                return Err(MISSING);
            }
        }
        Value::Object(map) => {
            for (k, x) in map {
                if matches!(
                    k.as_str(),
                    "$ref" | "$dynamicRef" | "__proto__" | "constructor" | "prototype"
                ) || mock_core::pack::sensitive(k)
                {
                    return Err(BAD);
                }
                validate(x, names)?
            }
        }
        Value::Array(items) => {
            for x in items {
                validate(x, names)?
            }
        }
        Value::String(s) if mock_core::pack::sensitive(s) => return Err(BAD),
        Value::Number(n)
            if n.as_u64().is_some_and(|v| v > 9007199254740991)
                || n.as_i64()
                    .is_some_and(|v| v.unsigned_abs() > 9007199254740991) =>
        {
            return Err(BAD);
        }
        _ => {}
    }
    Ok(())
}
fn expand(v: &Value, vars: &Vars, left: &mut usize) -> Result<Value> {
    let cost = match v {
        Value::Object(map) if map.contains_key("$get") => {
            let val = vars.get(map["$get"].as_str().ok_or(BAD)?).ok_or(MISSING)?;
            *left = left.checked_sub(val.to_string().len()).ok_or(LIMIT)?;
            return Ok(val.clone());
        }
        Value::Object(map) => {
            let mut result = serde_json::Map::new();
            for (k, x) in map {
                *left = left.checked_sub(k.len() + 4).ok_or(LIMIT)?;
                result.insert(k.clone(), expand(x, vars, left)?);
            }
            return Ok(Value::Object(result));
        }
        Value::Array(list) => {
            let mut rows = vec![];
            for x in list {
                *left = left.checked_sub(1).ok_or(LIMIT)?;
                rows.push(expand(x, vars, left)?)
            }
            return Ok(Value::Array(rows));
        }
        _ => v.to_string().len(),
    };
    *left = left.checked_sub(cost).ok_or(LIMIT)?;
    Ok(v.clone())
}
impl Output {
    pub(super) fn validate(&self, names: &BTreeSet<&str>) -> Result<()> {
        use Framing::*;
        if !matches!(self.status,200..=203|400..=499|500..=599) || self.headers.len() > 8 {
            return Err(BAD);
        }
        for (k, v) in &self.headers {
            if !(k.starts_with("x-fixture-")
                || matches!(k.as_str(), "retry-after" | "content-language"))
                || k.len() > 64
                || !k
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || v.len() > 256
                || v.is_empty()
                || !v.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
                || mock_core::pack::sensitive(v)
                || k == "retry-after" && v.parse::<u16>().is_err()
            {
                return Err(HEADER);
            }
        }
        if self.records.is_empty()
            || self.repeat == 0
            || self.records.len().saturating_mul(self.repeat) > 128
            || matches!(self.framing, Json | Binary)
                && (self.records.len() != 1 || self.repeat != 1)
        {
            return Err(LIMIT);
        }
        if self.framing == Sse {
            if !self.event.as_deref().is_some_and(safe) {
                return Err(BAD);
            }
        } else if self.event.is_some() {
            return Err(BAD);
        }
        if self.framing == Binary {
            let data = STANDARD
                .decode(self.records[0].as_str().ok_or(BAD)?)
                .map_err(|_| BAD)?;
            if data.is_empty() || data.len() > 32768 {
                return Err(LIMIT);
            }
        } else {
            for v in &self.records {
                validate(v, names)?
            }
        }
        Ok(())
    }
    pub(super) fn render(&self, vars: &mut Vars) -> Result<Reply> {
        let (mime, payload) = self.encode(vars)?;
        self.reply(mime, payload)
    }
    pub(super) fn encode(&self, vars: &mut Vars) -> Result<(&'static str, Vec<u8>)> {
        use Framing::*;
        let mut payload = Vec::new();
        let mime = match self.framing {
            Json | Array => "application/json",
            Binary | Length => "application/octet-stream",
            Sse => "text/event-stream",
            Ndjson => "application/x-ndjson",
        };
        if self.framing == Array {
            payload.push(b'[')
        }
        let mut left = MAX;
        for i in 0..self.repeat {
            vars.insert("index".into(), json!(i));
            for row in &self.records {
                if self.framing == Binary {
                    payload = STANDARD.decode(row.as_str().ok_or(BAD)?).map_err(|_| BAD)?;
                    continue;
                }
                let encoded = expand(row, vars, &mut left)?.to_string();
                match self.framing {
                    Sse => payload.extend(
                        format!("event: {}\ndata: ", self.event.as_deref().ok_or(BAD)?).as_bytes(),
                    ),
                    Length => payload.extend((encoded.len() as u32).to_be_bytes()),
                    Array if payload.len() > 1 => payload.push(b','),
                    _ => {}
                }
                payload.extend(encoded.as_bytes());
                if matches!(self.framing, Sse | Ndjson) {
                    payload.push(b'\n')
                }
                if self.framing == Sse {
                    payload.push(b'\n')
                }
                if payload.len() >= MAX {
                    return Err(LIMIT);
                }
            }
        }
        if self.framing == Array {
            payload.push(b']')
        }
        Ok((mime, payload))
    }
    pub(super) fn reply(&self, mime: &'static str, payload: Vec<u8>) -> Result<Reply> {
        let mut response = Response::builder()
            .status(self.status)
            .header("cache-control", "no-store")
            .header("content-type", mime)
            .header("x-content-type-options", "nosniff")
            .header("content-security-policy", "sandbox; default-src 'none'");
        for (k, v) in &self.headers {
            response = response.header(k, v)
        }
        response
            .body(full(Bytes::from(payload)))
            .map_err(|_| HEADER)
    }
}
