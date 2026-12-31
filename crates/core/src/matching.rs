//! Bounded declarative request predicates. Runtime values are never serialized in explanations.
use crate::{
    Diagnostic, Result,
    input::{Part, Turn},
};
use regex_lite::{Regex, RegexBuilder};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

const BAD: Diagnostic = Diagnostic("invalid_condition");
const LIMIT: Diagnostic = Diagnostic("evaluation_limit");

#[derive(Debug, Default, Clone)]
pub struct Hints {
    pub attempt: u32,
    pub load: u32,
    pub event: Option<u64>,
    pub group: Option<String>,
    pub region: Option<String>,
    pub time_ms: u64,
    pub force: Option<String>,
    pub seed: Option<u64>,
    pub run: Option<String>,
    pub actor: Option<String>,
    pub state: Option<String>,
    pub vars: Value,
    pub turn: u32,
    pub last_rule: Option<String>,
    pub account: Option<String>,
    pub language: Option<String>,
    pub route: Option<String>,
    pub client: Option<String>,
}

pub struct Context {
    root: Value,
    remaining: usize,
    bytes: usize,
}
impl Context {
    /// Only explicitly selected service bindings and simulation hints enter the matcher.
    pub fn service(vars: &Value, hints: &Hints) -> Self {
        let mut root =
            json!({"vars":vars,"attempt":hints.attempt,"turn":hints.turn,"time_ms":hints.time_ms});
        for (key, value) in [
            ("actor", &hints.actor),
            ("run", &hints.run),
            ("last_rule", &hints.last_rule),
            ("route", &hints.route),
        ] {
            if let Some(s) = value {
                root[key] = json!(s)
            }
        }
        Self {
            root,
            remaining: 32768,
            bytes: 2 << 20,
        }
    }
    pub fn new(provider: &str, turn: &Turn, hints: &Hints) -> Self {
        let messages: Vec<_> = turn
            .messages
            .iter()
            .map(|item| {
                let mut attachments = 0;
                let mut text = vec![];
                for part in &item.parts {
                    match part {
                        Part::Text(s) => text.push(s.as_str()),
                        Part::Image => attachments += 1,
                        Part::Function => {}
                    }
                }
                json!({"role":item.role,"text":text.join("\n"),"attachments":attachments,
                "part_count":item.parts.len(),"result":item.result.is_some()})
            })
            .collect();
        let mut root = json!({"provider":provider,"model":turn.model,"messages":messages,
            "message_count":turn.messages.len(),"stream":turn.stream,
            "tools":{"names":turn.tools,"schemas":turn.tool_schemas},
            "max_output":turn.max_output,"native":turn.native});
        root["attempt"] = hints.attempt.max(1).into();
        root["load"] = hints.load.into();
        root["time_ms"] = hints.time_ms.into();
        if let Some(n) = hints.event {
            root["event"] = n.into()
        }
        if let Some(r) = &hints.region {
            root["region"] = r.clone().into()
        }
        root["vars"] = hints.vars.clone();
        root["turn"] = hints.turn.into();
        if let Some(text) = turn.last_user_text() {
            root["last_user"] = json!({"text":text})
        }
        if let Some(status) = turn.result_status() {
            root["result"] = json!({"status":status});
            if let Some(m) = turn.messages.last()
                && let [Part::Text(t)] = m.parts.as_slice()
            {
                root["result"]["text"] = t.clone().into();
            }
        }
        if let Some(temp) = turn.temperature {
            root["temperature"] = temp.into()
        }
        for (k, v) in [
            ("account", &hints.account),
            ("state", &hints.state),
            ("last_rule", &hints.last_rule),
            ("actor", &hints.actor),
            ("run", &hints.run),
            ("language", &hints.language),
            ("route", &hints.route),
        ] {
            if let Some(s) = v {
                root[k] = s.clone().into()
            }
        }
        if let Some(c) = &hints.client {
            root["headers"] = json!({"x-mock-client":c})
        }
        Self {
            root,
            remaining: 32768,
            bytes: 2 << 20,
        }
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct Detail {
    pub field: String,
    pub operator: String,
    pub found: usize,
    pub kind: &'static str,
    pub matched: bool,
}

#[derive(Default, Clone)]
pub struct Bindings(BTreeMap<String, Value>);
impl std::fmt::Debug for Bindings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}
impl Bindings {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }
    pub fn names(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
}

#[derive(Debug)]
enum Segment {
    Key(String),
    Index(usize),
    All,
}

pub(crate) fn sensitive(s: &str) -> bool {
    let name = s.to_ascii_lowercase().replace(['-', '_'], "");
    [
        "authorization",
        "password",
        "cookie",
        "apikey",
        "secret",
        "signature",
        "credential",
        "encryptedcontent",
        "bearer",
        "token",
        "sessionkey",
        "privatekey",
        "accesskey",
    ]
    .iter()
    .any(|k| name.contains(k))
        && !matches!(
            name.as_str(),
            "maxtokens" | "maxcompletiontokens" | "maxoutputtokens"
        )
        || matches!(name.as_str(), "key" | "auth" | "data" | "base64")
}

fn path(s: &str) -> Result<Vec<Segment>> {
    let s = s.strip_prefix("$.").unwrap_or(s);
    if s.len() > 256 || s.is_empty() {
        return Err(BAD);
    }
    let mut segments = vec![];
    for part in s.split('.') {
        let mut fields = part.split('[');
        let name = fields.next().ok_or(BAD)?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(BAD);
        }
        if sensitive(name) {
            return Err(Diagnostic("sensitive_selector"));
        }
        segments.push(Segment::Key(name.to_owned()));
        for index in fields {
            let n = index.strip_suffix(']').ok_or(BAD)?;
            segments.push(if n == "*" {
                Segment::All
            } else {
                Segment::Index(n.parse().map_err(|_| BAD)?)
            })
        }
    }
    if segments.len() > 16 {
        return Err(BAD);
    }
    match s.split(['.', '[']).next().unwrap_or("") {
        "attempt" | "load" | "event" | "region" | "time_ms" | "provider" | "model" | "messages"
        | "message_count" | "stream" | "tools" | "max_output" | "state" | "turn" | "vars"
        | "last_rule" | "actor" | "run" | "last_user" | "result" | "temperature" | "account"
        | "language" | "route" => {}
        "headers" if s == "headers.x-mock-client" => {}
        "native" if segments.len() >= 2 && !s.starts_with("native.headers") => {}
        _ => return Err(Diagnostic("unsupported_selector")),
    }
    Ok(segments)
}

pub struct Term {
    name: String,
    segments: Vec<Segment>,
    op: String,
    value: Value,
    capture: Option<String>,
    fold: bool,
    nfc: bool,
    regex: Option<Regex>,
    quantifier: String,
}

pub enum Guard {
    Term(Box<Term>),
    All(Vec<Guard>),
    Any(Vec<Guard>),
    Not(Box<Guard>),
}

fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or(BAD)
}
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_u64() || n.is_i64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
fn transform(s: &str, nfc: bool, fold: bool) -> String {
    let s = if nfc { s.nfc().collect() } else { s.to_owned() };
    if fold { s.to_lowercase() } else { s }
}

impl Guard {
    pub fn terms(&self) -> usize {
        match self {
            Self::Term(_) => 1,
            Self::Not(child) => child.terms(),
            Self::All(children) | Self::Any(children) => children.iter().map(Self::terms).sum(),
        }
    }
    pub fn compile(v: &Value) -> Result<Self> {
        Self::node(v, 0, &mut BTreeSet::new(), &mut 128, false, false)
    }
    pub fn service(v: &Value) -> Result<(Self, BTreeSet<String>)> {
        let mut names = BTreeSet::new();
        let guard = Self::node(v, 0, &mut names, &mut 128, false, true)?;
        Ok((guard, names))
    }
    fn node(
        v: &Value,
        depth: u8,
        names: &mut BTreeSet<String>,
        remaining: &mut usize,
        negative: bool,
        service: bool,
    ) -> Result<Self> {
        if depth > 8 || *remaining == 0 {
            return Err(Diagnostic("guard_limit"));
        }
        *remaining -= 1;
        let m = v.as_object().ok_or(BAD)?;
        if m.len() == 1 {
            if let Some(child) = v.get("not") {
                return Ok(Self::Not(Box::new(Self::node(
                    child,
                    depth + 1,
                    names,
                    remaining,
                    true,
                    service,
                )?)));
            }
            for mode in ["all", "any"] {
                if let Some(items) = v.get(mode) {
                    let list = items
                        .as_array()
                        .filter(|items| (1..=32).contains(&items.len()))
                        .ok_or(BAD)?;
                    let children = list
                        .iter()
                        .map(|child| {
                            Self::node(child, depth + 1, names, remaining, negative, service)
                        })
                        .collect::<Result<Vec<_>>>()?;
                    return Ok(if mode == "all" {
                        Self::All(children)
                    } else {
                        Self::Any(children)
                    });
                }
            }
        }
        let name = string(&v["field"])?.to_owned();
        let segments = path(&name)?;
        let mut predicates = m.iter().filter(|(k, _)| {
            !matches!(
                k.as_str(),
                "field" | "capture" | "case" | "normalize" | "select"
            )
        });
        let (op, value) = predicates.next().ok_or(BAD)?;
        if predicates.next().is_some() || value.to_string().len() > 4096 {
            return Err(BAD);
        }
        let fold = match v.get("case").map(string).transpose()? {
            None | Some("exact") => false,
            Some("lower") => true,
            _ => return Err(BAD),
        };
        let nfc = match v.get("normalize").map(string).transpose()? {
            None | Some("none") => false,
            Some("nfc") => true,
            _ => return Err(BAD),
        };
        let capture = v
            .get("capture")
            .map(|x| string(x).map(str::to_owned))
            .transpose()?;
        if let Some(key) = &capture
            && (negative
                || names.len() >= 16
                || !names.insert(key.clone())
                || key.is_empty()
                || key.len() > 48
                || sensitive(key)
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        {
            return Err(Diagnostic("invalid_capture"));
        }
        let select = v.get("select").map(string).transpose()?.unwrap_or("one");
        if !matches!(select, "one" | "any" | "all" | "count") {
            return Err(BAD);
        }
        let raw = name.strip_prefix("$.").unwrap_or(&name);
        if service
            && !matches!(
                raw.split('.').next(),
                Some(
                    "vars"
                        | "turn"
                        | "actor"
                        | "attempt"
                        | "time_ms"
                        | "route"
                        | "run"
                        | "last_rule"
                )
            )
        {
            return Err(BAD);
        }
        let literal = (service && raw.starts_with("vars."))
            || raw == "last_user.text"
            || raw.ends_with(".text")
            || raw.starts_with("native.metadata.")
            || raw.ends_with(".content")
            || raw == "native.input";
        if (fold || nfc) && !literal {
            return Err(BAD);
        }
        if capture.is_some()
            && (raw.starts_with("native.metadata")
                || raw.starts_with("headers.")
                || raw.starts_with("tools.schemas"))
        {
            return Err(Diagnostic("protected_capture"));
        }
        let mut regex = None;
        match op.as_str() {
            "eq" | "ne" => {}
            "present" if value.is_boolean() && capture.is_none() => {}
            "gt" | "lt" | "gte" | "lte" if value.is_number() => {}
            "between"
                if value.as_array().is_some_and(|v| {
                    v.len() == 2 && v.iter().all(Value::is_number) && v[0].as_f64() <= v[1].as_f64()
                }) => {}
            "type"
                if matches!(
                    value.as_str(),
                    Some("null" | "boolean" | "integer" | "number" | "array" | "object" | "string")
                ) => {}
            "in" if value.as_array().is_some_and(|a| !a.is_empty()) => {}
            "includes" => {}
            "contains" | "starts_with" | "ends_with" if literal && !string(value)?.is_empty() => {}
            "regex" if literal => {
                let pattern = string(value)?;
                if pattern.is_empty() || pattern.len() > 256 {
                    return Err(Diagnostic("regex_limit"));
                }
                let re = RegexBuilder::new(pattern)
                    .case_insensitive(fold)
                    .size_limit(32768)
                    .nest_limit(12)
                    .build()
                    .map_err(|_| Diagnostic("invalid_regex"))?;
                if re.is_match("") {
                    return Err(Diagnostic("empty_regex"));
                }
                regex = Some(re);
            }
            _ => return Err(BAD),
        }
        Ok(Self::Term(Box::new(Term {
            name,
            segments,
            op: op.clone(),
            value: value.clone(),
            capture,
            fold,
            nfc,
            regex,
            quantifier: select.into(),
        })))
    }
    pub fn evaluate(
        &self,
        context: &mut Context,
        out: &mut Bindings,
        details: &mut Vec<Detail>,
    ) -> Result<bool> {
        match self {
            Self::Term(t) => t.evaluate(context, out, details),
            Self::Not(child) => Ok(!child.evaluate(context, &mut out.clone(), details)?),
            Self::Any(children) => {
                for child in children {
                    let mut branch = out.clone();
                    if child.evaluate(context, &mut branch, details)? {
                        *out = branch;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Self::All(children) => {
                for child in children {
                    if !child.evaluate(context, out, details)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
        }
    }
}

impl Term {
    fn compare(&self, v: &Value) -> bool {
        let op = self.op.as_str();
        let eq = |a: &Value, b: &Value| match (a.as_str(), b.as_str()) {
            (Some(a), Some(b)) => {
                transform(a, self.nfc, self.fold) == transform(b, self.nfc, self.fold)
            }
            _ => a == b,
        };
        match op {
            "eq" => eq(v, &self.value),
            "ne" => !eq(v, &self.value),
            "in" => self.value.as_array().unwrap().iter().any(|x| eq(v, x)),
            "includes" => v
                .as_array()
                .is_some_and(|a| a.iter().any(|x| eq(x, &self.value))),
            "type" => self.value == kind(v) || (v.is_number() && self.value == "number"),
            "between" => v.as_f64().is_some_and(|n| {
                self.value[0].as_f64().unwrap() <= n && n <= self.value[1].as_f64().unwrap()
            }),
            "gt" | "gte" | "lt" | "lte" => v.as_f64().is_some_and(|n| {
                let rhs = self.value.as_f64().unwrap();
                match op {
                    "gt" => n > rhs,
                    "gte" => n >= rhs,
                    "lt" => n < rhs,
                    _ => n <= rhs,
                }
            }),
            "regex" => v.as_str().is_some_and(|s| {
                self.regex
                    .as_ref()
                    .unwrap()
                    .is_match(&transform(s, self.nfc, false))
            }),
            "contains" | "starts_with" | "ends_with" => v.as_str().is_some_and(|s| {
                let s = transform(s, self.nfc, self.fold);
                let needle = transform(self.value.as_str().unwrap(), self.nfc, self.fold);
                match op {
                    "contains" => s.contains(&needle),
                    "starts_with" => s.starts_with(&needle),
                    _ => s.ends_with(&needle),
                }
            }),
            _ => false,
        }
    }

    fn evaluate(
        &self,
        c: &mut Context,
        out: &mut Bindings,
        details: &mut Vec<Detail>,
    ) -> Result<bool> {
        let mut selected = vec![&c.root];
        for step in &self.segments {
            let mut next = vec![];
            for v in selected {
                c.remaining = c.remaining.checked_sub(1).ok_or(LIMIT)?;
                match step {
                    Segment::Key(k) => next.extend(v.get(k)),
                    Segment::Index(i) => next.extend(v.get(*i)),
                    Segment::All => {
                        if let Some(a) = v.as_array() {
                            if a.len() + next.len() > 256 {
                                return Err(Diagnostic("selection_limit"));
                            }
                            next.extend(a)
                        }
                    }
                }
            }
            selected = next;
        }
        let count = selected.len();
        let number = Value::from(count);
        if self.quantifier == "count" {
            selected = vec![&number]
        }
        if self.quantifier == "one" && count > 1 {
            return Err(Diagnostic("ambiguous_selection"));
        }
        let mut chosen = None;
        let matched = if self.op == "present" {
            self.value == (count > 0)
        } else if selected.is_empty() {
            false
        } else {
            let mut hits = 0;
            for &v in &selected {
                let len = match v {
                    Value::String(s) => s.len(),
                    Value::Object(_) | Value::Array(_) => v.to_string().len(),
                    _ => 16,
                };
                let factor = if self.op == "in" {
                    self.value.as_array().map_or(1, Vec::len)
                } else {
                    1
                };
                c.bytes = c
                    .bytes
                    .checked_sub(len.max(1).saturating_mul(factor))
                    .ok_or(LIMIT)?;
                if self.regex.is_some() && len > 16384 {
                    return Err(Diagnostic("regex_limit"));
                }
                if self.compare(v) {
                    hits += 1;
                    if chosen.is_none() {
                        chosen = Some(v)
                    }
                }
            }
            if self.quantifier == "all" {
                hits == selected.len()
            } else {
                hits > 0
            }
        };
        if let (true, Some(key), Some(value)) = (matched, &self.capture, chosen) {
            if value.is_object() || value.is_array() || value.to_string().len() > 2048 {
                return Err(Diagnostic("capture_limit"));
            }
            if let Some(s) = value.as_str()
                && ["mock-owner-", "mock-test-", "Bearer ", "sk-"]
                    .iter()
                    .any(|prefix| s.contains(prefix))
            {
                return Err(Diagnostic("protected_capture"));
            }
            out.0.insert(key.clone(), value.clone());
            if out.0.values().map(|v| v.to_string().len()).sum::<usize>() > 8192 {
                return Err(Diagnostic("capture_limit"));
            }
        }
        details.push(Detail {
            field: self.name.clone(),
            operator: self.op.clone(),
            found: count,
            kind: selected.first().map_or("absent", |v| kind(v)),
            matched,
        });
        Ok(matched)
    }
}

impl Context {
    /// A bounded path probe for owner-supplied samples. Never inspect stored
    /// request bodies or accept selectors outside the production grammar.
    pub fn preview(&self, field: &str) -> Result<Value> {
        let mut rows = vec![&self.root];
        for segment in path(field)? {
            let mut next = vec![];
            for row in rows {
                match &segment {
                    Segment::Key(k) => next.extend(row.get(k)),
                    Segment::Index(i) => next.extend(row.get(*i)),
                    Segment::All => {
                        if let Some(a) = row.as_array() {
                            next.extend(a)
                        }
                    }
                }
                if next.len() > 256 {
                    return Err(Diagnostic("selection_limit"));
                }
            }
            rows = next;
        }
        Ok(
            json!({"count":rows.len(),"values":rows.iter().take(16).map(|v|{
            if v.is_object()||v.is_array(){return json!({"entries":v.as_object().map(|m|m.len()).or_else(||v.as_array().map(|l|l.len()))})}
            if let Some(t)=v.as_str()&&(t.len()>512||t.contains("mock-owner-")||t.contains("mock-test-")||t.contains("mock-viewer-")||t.contains("mock-decision-")){return json!({"omitted":true})}
            (*v).clone()
        }).collect::<Vec<_>>()}),
        )
    }
}
