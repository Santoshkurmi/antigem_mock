//! Server-side projections are compared to separately authored expectations.
//! The report cannot contain response text, headers, credentials or raw records.
use super::*;
use mock_core::validation::Schema;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Expect {
    pub headers: BTreeMap<String, String>,
    pub json: BTreeMap<String, Value>,
    #[serde(deserialize_with = "body")]
    pub body: Option<Value>,
    pub schema: Option<Value>,
    pub min_ms: Option<u64>,
    pub max_ms: Option<u64>,
    pub bytes: Option<usize>,
    pub sha256: Option<String>,
    pub frames: Option<Vec<Value>>,
    pub chunks: Option<usize>,
    pub data: BTreeMap<String, Value>,
    pub receipt: bool,
    pub no_effects: bool,
    pub privacy: bool,
    pub absent: Vec<String>,
    pub eventually: Option<Eventually>,
    pub lose_reply: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Eventually {
    pub deadline_ms: u64,
    pub interval_ms: u64,
    pub attempts: u32,
}
fn body<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}
fn pointer(k: &str) -> bool {
    k.is_empty()
        || k.len() <= 256
            && k.starts_with('/')
            && k[1..]
                .split('/')
                .all(|s| identifier(s) && !request::private_name(s))
}
fn header(k: &str) -> bool {
    matches!(
        k,
        "content-type"
            | "x-service-revision"
            | "content-length"
            | "cache-control"
            | "etag"
            | "vary"
            | "allow"
            | "content-encoding"
            | "content-language"
            | "transfer-encoding"
            | "retry-after"
    ) || k.starts_with("x-fixture-") && identifier(k)
}
impl Expect {
    pub fn check(&self, step: &Step) -> Result<()> {
        let read = matches!(step.request.method.as_str(), "GET" | "HEAD" | "OPTIONS");
        if self.headers.len() > 16
            || self.json.len() > 32
            || self.data.len() > 16
            || self.absent.len() > 16
            || self
                .json
                .keys()
                .chain(self.data.keys())
                .chain(self.absent.iter())
                .any(|k| !pointer(k))
            || self.headers.keys().any(|k| !header(k))
            || self.max_ms.is_some_and(|v| v > 30000)
            || self
                .min_ms
                .is_some_and(|v| v > self.max_ms.unwrap_or(30000))
            || self.frames.as_ref().is_some_and(|x| x.len() > 64)
            || self
                .sha256
                .as_ref()
                .is_some_and(|s| s.len() != 64 || !s.bytes().all(|v| v.is_ascii_hexdigit()))
            || self.eventually.as_ref().is_some_and(|t| {
                !read
                    || !(1..=16).contains(&t.attempts)
                    || !(10..=5000).contains(&t.deadline_ms)
                    || !(5..=t.deadline_ms).contains(&t.interval_ms)
            })
            || self.lose_reply
                && (read
                    || self.eventually.is_some()
                    || self.frames.is_some()
                    || !self.headers.is_empty()
                    || self.chunks.is_some()
                    || self.bytes.is_some()
                    || self.sha256.is_some()
                    || self.privacy)
            || self.receipt && read
        {
            return Err(BAD);
        }
        if let Some(s) = &self.schema {
            Schema::compile(s)?;
        }
        for v in self.headers.values() {
            plan::literal(&json!(v))?
        }
        for v in self
            .json
            .values()
            .chain(self.data.values())
            .chain(self.body.iter())
            .chain(self.schema.iter())
        {
            plan::literal(v)?;
        }
        if let Some(frames) = &self.frames {
            plan::literal(&json!(frames))?
        }
        Ok(())
    }
}
fn scrub(v: &Value) -> Value {
    match v {
        Value::Bool(_) | Value::Null | Value::Number(_) => v.clone(),
        Value::String(_) => json!("[text]"),
        Value::Object(v) => json!({"fields":v.len()}),
        Value::Array(v) => json!({"items":v.len()}),
    }
}
pub(super) fn difference(code: &str, field: &str, want: &Value, actual: &Value) -> Value {
    let path = if pointer(field) || header(field) || identifier(field) {
        field
    } else {
        "[field]"
    };
    json!({"code":code,"path":path,"expected":scrub(want),"actual":scrub(actual)})
}
pub(super) fn missing(code: &str) -> Value {
    json!({"code":code,"path":"","expected":true,"actual":false})
}
fn mismatch(code: &str, path: &str, a: &Value, b: &Value) -> Option<Value> {
    if a == b {
        return None;
    }
    if let (Some(aa), Some(bb)) = (a.as_array(), b.as_array()) {
        for (i, (left, right)) in aa.iter().zip(bb).enumerate() {
            if let Some(v) = mismatch(code, &format!("{path}/{i}"), left, right) {
                return Some(v);
            }
        }
        return Some(difference(code, path, &json!(aa.len()), &json!(bb.len())));
    }
    if let (Some(aa), Some(bb)) = (a.as_object(), b.as_object()) {
        for (key, left) in aa {
            let child = format!("{path}/{key}");
            let Some(right) = bb.get(key) else {
                return Some(difference(code, &child, left, &Value::Null));
            };
            if let Some(v) = mismatch(code, &child, left, right) {
                return Some(v);
            }
        }
    }
    Some(difference(code, path, a, b))
}
fn frames(reply: &Transfer) -> Option<Vec<Value>> {
    let text = std::str::from_utf8(&reply.data).ok()?.replace("\r\n", "\n");
    let media = &reply.headers.iter().find(|(k, _)| k == "content-type")?.1;
    if media.starts_with("text/event-stream") {
        if !text.is_empty() && !text.ends_with("\n\n") {
            return None;
        }
        let count = text
            .split("\n\n")
            .filter(|r| r.lines().any(|l| l.starts_with("data:")))
            .count();
        if count > 64 {
            return None;
        }
        return Some(events(&reply.data));
    }
    if media.contains("ndjson") {
        if !text.is_empty() && !text.ends_with('\n') {
            return None;
        }
        let lines = text
            .lines()
            .take(65)
            .map(|line| serde_json::from_str(line).ok())
            .collect::<Option<Vec<_>>>()?;
        return (lines.len() <= 64).then_some(lines);
    }
    None
}
fn compare_fields(code: &str, map: &BTreeMap<String, Value>, data: &Value) -> Option<Value> {
    for (k, v) in map {
        let Some(value) = data.pointer(k) else {
            let mut info = difference(code, k, v, &Value::Null);
            info["missing"] = json!(true);
            return Some(info);
        };
        if let Some(delta) = mismatch(code, k, v, value) {
            return Some(delta);
        }
    }
    None
}
pub(super) struct Observed<'a> {
    pub reply: &'a Transfer,
    pub millis: u64,
    pub before: &'a Value,
    pub after: &'a Value,
    pub saved: Option<&'a Value>,
}
impl Expect {
    pub fn compare(&self, step: &Step, obs: Observed<'_>) -> Option<Value> {
        let Observed {
            reply,
            millis,
            before,
            after,
            saved,
        } = obs;
        if reply.outcome != "complete" {
            let partial = reply.outcome == "interrupted"
                && !reply.data.is_empty()
                && reply.status == step.status;
            return Some(missing(if partial {
                "stream_incomplete"
            } else {
                "transport_failed"
            }));
        }
        if self.privacy
            && (reply.redacted
                || !reply.jar.is_empty()
                || plan::check_content(&reply.data).is_err())
        {
            return Some(missing("privacy"));
        }
        if self.lose_reply && saved.is_none() {
            return Some(missing("receipt"));
        }
        let status = if self.lose_reply {
            saved?["status"].as_u64().unwrap_or_default() as u16
        } else {
            reply.status
        };
        if status != step.status {
            return Some(difference(
                "status",
                "status",
                &json!(step.status),
                &json!(status),
            ));
        }
        for (k, want) in &self.headers {
            let values = reply
                .headers
                .iter()
                .filter(|(key, _)| k == key)
                .map(|(_, v)| v)
                .collect::<Vec<_>>();
            if values.len() != 1 || values[0] != want || values[0] == "[redacted]" {
                return Some(difference("header", k, &json!(true), &json!(false)));
            }
        }
        if let Some(limit) = self.max_ms
            && millis > limit
        {
            return Some(difference(
                "max_ms",
                "elapsed_ms",
                &json!(limit),
                &json!(millis),
            ));
        }
        if let Some(limit) = self.min_ms
            && millis < limit
        {
            return Some(difference(
                "min_ms",
                "elapsed_ms",
                &json!(limit),
                &json!(millis),
            ));
        }
        for (code, expected, observed) in [
            ("bytes", self.bytes, reply.data.len()),
            ("chunks", self.chunks, reply.count),
        ] {
            if let Some(n) = expected
                && n != observed
            {
                return Some(difference(code, code, &json!(n), &json!(observed)));
            }
        }
        if let Some(sha) = &self.sha256
            && *sha != format!("{:x}", Sha256::digest(&reply.data))
        {
            return Some(missing("digest"));
        }
        if let Some(want) = &self.frames {
            let Some(actual) = frames(reply) else {
                return Some(missing("frame_format"));
            };
            if let Some(delta) = mismatch("frames", "", &json!(want), &json!(actual)) {
                return Some(delta);
            }
        }
        if self.body.is_some()
            || self.schema.is_some()
            || !self.json.is_empty()
            || !self.absent.is_empty()
        {
            if reply.redacted {
                return Some(missing("privacy"));
            }
            let body = if self.lose_reply {
                saved?["body"].clone()
            } else if let Ok(body) = mock_core::decode(&reply.data, Format::Json) {
                body
            } else {
                return Some(missing("json"));
            };
            if let Some(want) = &self.body
                && let Some(delta) = mismatch("body", "", want, &body)
            {
                return Some(delta);
            }
            if let Some(delta) = compare_fields("json", &self.json, &body) {
                return Some(delta);
            }
            for path in &self.absent {
                if body.pointer(path).is_some() {
                    return Some(difference("absence", path, &json!(false), &json!(true)));
                }
            }
            if let Some(schema) = &self.schema {
                match Schema::compile(schema).and_then(|s| s.validate(&body, "", 1)) {
                    Ok(v) if v.is_empty() => (),
                    Ok(v) => {
                        return Some(difference(
                            "schema",
                            &v[0].path,
                            &json!(true),
                            &json!(false),
                        ));
                    }
                    Err(_) => return Some(missing("schema")),
                }
            }
        }
        if self.receipt {
            let Some(row) = saved else {
                return Some(missing("receipt"));
            };
            if row["status"] != reply.status
                || !self.lose_reply
                    && serde_json::from_slice::<Value>(&reply.data).ok().as_ref()
                        != Some(&row["body"])
            {
                return Some(missing("receipt_mismatch"));
            }
        }
        if self.no_effects && before != after {
            return mismatch("unexpected_write", "", before, after);
        }
        compare_fields("data", &self.data, after)
    }
}
