use super::*;
type Vars = BTreeMap<String, Value>;
const MAX: usize = 131072;

fn one() -> u32 {
    1
}
fn success() -> Value {
    json!(200)
}
#[derive(Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
enum Encoding {
    #[default]
    Json,
    Array,
    Text,
    Binary,
    Sse,
    Ndjson,
    Multipart,
    Empty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Response {
    #[serde(default = "one")]
    pub weight: u32,
    #[serde(default = "success")]
    status: Value,
    #[serde(default)]
    headers: BTreeMap<String, Value>,
    #[serde(default)]
    cookie: Option<Cookie>,
    #[serde(default)]
    pub(super) etag: bool,
    #[serde(default)]
    encoding: Encoding,
    #[serde(default)]
    body: Value,
    #[serde(default = "one")]
    repeat: u32,
    event: Option<String>,
    #[serde(default)]
    pub(super) delivery: Delivery,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cookie {
    name: String,
    value: Value,
}

fn template(v: &Value, fields: &BTreeSet<&str>) -> Result<()> {
    match v {
        Value::Object(obj) if obj.contains_key("$get") => {
            if obj.len() != 1 || !v["$get"].as_str().is_some_and(|s| fields.contains(s)) {
                return Err(MISSING);
            }
        }
        Value::Object(obj) if obj.contains_key("$if") => {
            if !v["$if"].as_str().is_some_and(|s| fields.contains(s))
                || !obj.contains_key("then")
                || obj
                    .keys()
                    .any(|k| !matches!(k.as_str(), "$if" | "then" | "else"))
            {
                return Err(BAD_PLAN);
            }
            template(&v["then"], fields)?;
            template(&v["else"], fields)?;
        }
        Value::Object(obj) => {
            for (k, child) in obj {
                if k.starts_with('$')
                    || matches!(k.as_str(), "__proto__" | "prototype" | "constructor")
                    || mock_core::pack::sensitive(k)
                {
                    return Err(BAD_PLAN);
                }
                template(child, fields)?;
            }
        }
        Value::Array(items) => {
            for value in items {
                template(value, fields)?
            }
        }
        Value::String(s) if mock_core::pack::sensitive(s) => return Err(BAD_PLAN),
        _ => (),
    }
    Ok(())
}
fn debit(left: &mut usize, n: usize) -> Result<()> {
    *left = left.checked_sub(n).ok_or(LIMIT)?;
    Ok(())
}
fn expand(v: &Value, vars: &Vars, left: &mut usize) -> Result<Option<Value>> {
    debit(left, 1)?;
    let value = match v {
        Value::Object(map) if map.contains_key("$get") => {
            let entry = vars
                .get(v["$get"].as_str().ok_or(BAD_PLAN)?)
                .ok_or(MISSING)?;
            debit(left, entry.to_string().len())?;
            entry.clone()
        }
        Value::Object(map) if map.contains_key("$if") => {
            let positive = vars
                .get(v["$if"].as_str().ok_or(BAD_PLAN)?)
                .and_then(Value::as_bool)
                .ok_or(BAD_PLAN)?;
            return match map.get(if positive { "then" } else { "else" }) {
                Some(child) => expand(child, vars, left),
                None => Ok(None),
            };
        }
        Value::Object(map) => {
            let mut row = json!({});
            for (k, child) in map {
                debit(left, k.len())?;
                if let Some(value) = expand(child, vars, left)? {
                    row[k] = value
                }
            }
            row
        }
        Value::Array(items) => {
            let mut row = vec![];
            for child in items {
                if let Some(value) = expand(child, vars, left)? {
                    row.push(value)
                }
            }
            Value::Array(row)
        }
        _ => {
            debit(left, v.to_string().len())?;
            v.clone()
        }
    };
    Ok(Some(value))
}
fn present(v: &Value, vars: &Vars, left: &mut usize) -> Result<Value> {
    expand(v, vars, left)?.ok_or(BAD_PLAN)
}
fn scalar(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.to_owned()),
        Value::Number(_) | Value::Bool(_) => Ok(v.to_string()),
        _ => Err(BAD_PLAN),
    }
}
fn valid_status(status: u16, empty: bool) -> bool {
    (matches!(status,200..=299|400..=599)) && (!matches!(status, 204 | 205) || empty)
}
fn header(k: &str, v: &str) -> Result<()> {
    if !(k.starts_with("x-fixture-") || matches!(k, "content-language" | "retry-after"))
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
        return Err(BAD_PLAN);
    }
    Ok(())
}

impl Response {
    pub fn validate(&self, fields: &BTreeSet<&str>, checked: bool) -> Result<()> {
        use Encoding::*;
        if self.weight == 0
            || self.weight > 100000
            || !(1..=128).contains(&self.repeat)
            || self.repeat != 1 && matches!(self.encoding, Json | Empty | Binary)
            || (self.encoding == Sse) != self.event.is_some()
            || self.event.as_deref().is_some_and(|key| !safe(key))
            || checked && !matches!(self.encoding, Json | Array)
            || self.headers.len() > 8
            || self.encoding == Empty && !self.body.is_null()
        {
            return Err(BAD_PLAN);
        }
        template(&self.status, fields)?;
        if !self.status.is_object()
            && !self
                .status
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .is_some_and(|code| valid_status(code, self.encoding == Empty))
        {
            return Err(BAD_PLAN);
        }
        for (name, value) in &self.headers {
            template(value, fields)?;
            if value.is_object() {
                header(name, "1")?
            } else {
                header(name, &scalar(value)?)?
            }
        }
        if let Some(cookie) = &self.cookie {
            if !cookie.name.starts_with("fixture_") || !safe(&cookie.name) {
                return Err(BAD_PLAN);
            }
            template(&cookie.value, fields)?;
        }
        if self.encoding == Binary {
            let bytes = STANDARD
                .decode(self.body.as_str().ok_or(BAD_PLAN)?)
                .map_err(|_| BAD_PLAN)?;
            if bytes.is_empty() || bytes.len() > 32768 {
                return Err(LIMIT);
            }
        } else {
            template(&self.body, fields)?
        }
        if self.delivery.manual
            && (self.encoding != Text || self.cookie.is_some() || self.etag || self.repeat != 1)
        {
            return Err(BAD_PLAN);
        }
        self.delivery.validate()?;
        Ok(())
    }
    pub fn render(&self, fields: &Vars, headers: &HeaderMap, jitter: u64) -> Result<ResultPlan> {
        use Encoding::*;
        let mut left = MAX;
        let mut vars = fields.clone();
        vars.insert("index".into(), json!(0));
        let mut code = present(&self.status, &vars, &mut left)?
            .as_u64()
            .and_then(|s| s.try_into().ok())
            .ok_or(BAD_PLAN)?;
        if !valid_status(code, self.encoding == Empty) {
            return Err(BAD_PLAN);
        }
        let mut out = BTreeMap::new();
        for (k, v) in &self.headers {
            let value = scalar(&present(v, &vars, &mut left)?)?;
            header(k, &value)?;
            out.insert(k.clone(), value);
        }
        if let Some(cookie) = &self.cookie {
            let value = scalar(&present(&cookie.value, &vars, &mut left)?)?;
            if !safe(&value) {
                return Err(BAD_PLAN);
            }
            out.insert(
                "set-cookie".into(),
                format!(
                    "{}={value}; Path=/services/v1/; HttpOnly; SameSite=Strict",
                    cookie.name
                ),
            );
        }
        let mime = match self.encoding {
            Json | Array => "application/json",
            Empty | Binary => "application/octet-stream",
            Text => "text/plain",
            Sse => "text/event-stream",
            Ndjson => "application/x-ndjson",
            Multipart => "multipart/mixed; boundary=antigem-fixture",
        };
        let mut payload = Vec::new();
        if self.encoding == Array {
            payload.push(b'[')
        }
        for n in 0..self.repeat {
            vars.insert("index".into(), json!(n));
            let row = present(&self.body, &vars, &mut left)?;
            match self.encoding {
                Empty => (),
                Text => payload.extend(scalar(&row)?.as_bytes()),
                Binary => {
                    payload = STANDARD
                        .decode(row.as_str().ok_or(BAD_PLAN)?)
                        .map_err(|_| BAD_PLAN)?
                }
                Array | Json => {
                    if n > 0 {
                        payload.push(b',')
                    }
                    payload.extend(row.to_string().as_bytes());
                }
                Sse => payload.extend(
                    format!(
                        "event: {}\ndata: {row}\n\n",
                        self.event.as_ref().ok_or(BAD_PLAN)?
                    )
                    .as_bytes(),
                ),
                Ndjson => payload.extend(format!("{row}\n").as_bytes()),
                Multipart => payload.extend(
                    format!("--antigem-fixture\r\nContent-Type: application/json\r\n\r\n{row}\r\n")
                        .as_bytes(),
                ),
            }
            if payload.len() > MAX {
                return Err(LIMIT);
            }
        }
        if self.encoding == Array {
            payload.push(b']')
        }
        if self.encoding == Multipart {
            payload.extend(b"--antigem-fixture--\r\n")
        }
        if payload.len() > MAX {
            return Err(LIMIT);
        }
        if self.etag && code == 200 {
            let cache = format!("\"{}\"", hash(&payload));
            if headers
                .get_all("if-none-match")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|line| line.split(','))
                .map(str::trim)
                .any(|v| v == "*" || v.strip_prefix("W/").unwrap_or(v) == cache)
            {
                code = 304;
                payload.clear();
            }
            out.insert("etag".into(), cache);
            out.insert(
                "cache-control".into(),
                "private, max-age=0, must-revalidate".into(),
            );
        }
        Ok(ResultPlan {
            problem: None,
            status: code,
            mime,
            payload,
            action: Action {
                branch: String::new(),
                headers: out,
                timing: self.delivery.resolved(jitter),
                details: Value::Null,
            },
        })
    }
}
