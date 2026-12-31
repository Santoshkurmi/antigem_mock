//! One validation contract for wire traffic, stored examples and operator previews.
use super::*;
use mock_core::validation::{Issue, Schema};
mod openapi;
pub(super) use openapi::{export, import};
const INVALID_SPEC: Diagnostic = Diagnostic("invalid_service_contract");
const VERSION: &str = "antigem.contract/v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    path: String,
    op: String,
    right: Option<String>,
    values: Option<Vec<Value>>,
    when: Option<Guard>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Guard {
    path: String,
    equals: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    schema: String,
    #[serde(default)]
    inputs: BTreeMap<String, Value>,
    output: Option<Value>,
    #[serde(default)]
    checks: Vec<Check>,
    #[serde(default)]
    defaults: bool,
    #[serde(default)]
    coerce: BTreeMap<String, String>,
    #[serde(default)]
    negative: bool,
    #[serde(default)]
    fail_fast: bool,
    #[serde(default)]
    statuses: BTreeMap<String, u16>,
    #[serde(default)]
    messages: BTreeMap<String, BTreeMap<String, String>>,
}

pub(super) struct Program {
    input: BTreeMap<String, Schema>,
    output: Option<Schema>,
    options: Definition,
}

pub(super) fn pointer(s: &str) -> bool {
    s.starts_with('/')
        && matches!(
            s.split('/').nth(1),
            Some(
                "body"
                    | "claim"
                    | "path"
                    | "query"
                    | "header"
                    | "cookie"
                    | "form"
                    | "event"
                    | "files"
                    | "part"
            )
        )
        && s.len() <= 196
        && s[1..].split('/').count() <= 16
        && s[1..].split('/').all(safe)
}

pub(super) struct Rejection {
    pub status: u16,
    pub error: Value,
}
impl Rejection {
    pub fn decision(self, r: &Route) -> Decision<'_> {
        Decision {
            route: r,
            status: self.status,
            negative: false,
            invalid: true,
            validation: Some(self.error.clone()),
            mime: "application/json",
            payload: self.error.to_string().into_bytes(),
            conditional: false,
            head_length: None,
            batch: None,
            action: None,
            origins: BTreeMap::new(),
            fields: BTreeMap::new(),
        }
    }
}

fn apply_defaults(value: &mut Value, schema: &Value, room: &mut usize) -> Result<()> {
    if let Some(map) = value.as_object_mut()
        && let Some(properties) = schema["properties"].as_object()
    {
        for (name, sub) in properties {
            if !map.contains_key(name)
                && let Some(default) = sub.get("default")
            {
                *room = room.checked_sub(default.to_string().len()).ok_or(LIMIT)?;
                map.insert(name.clone(), default.clone());
            }
            if let Some(child) = map.get_mut(name) {
                apply_defaults(child, sub, room)?
            }
        }
    } else if let Some(list) = value.as_array_mut()
        && let Some(items) = schema.get("items")
    {
        for v in list {
            apply_defaults(v, items, room)?
        }
    }
    Ok(())
}

impl Program {
    pub fn compile(source: &Value) -> Result<Self> {
        let options: Definition =
            serde_json::from_value(source.clone()).map_err(|_| INVALID_SPEC)?;
        if options.schema != VERSION
            || options.checks.len() > 32
            || options.coerce.len() > 32
            || options.negative && options.output.is_none()
            || options.messages.len() > 8
            || options
                .statuses
                .iter()
                .any(|(code, v)| !safe(code) || !(400..=499).contains(v))
        {
            return Err(INVALID_SPEC);
        }
        for (locale, items) in &options.messages {
            if !safe(locale)
                || items.len() > 32
                || items.iter().any(|(c, text)| {
                    !safe(c)
                        || text.len() > 256
                        || text.chars().any(char::is_control)
                        || mock_core::pack::sensitive(text)
                })
            {
                return Err(INVALID_SPEC);
            }
        }
        let mut input = BTreeMap::new();
        for (name, schema) in &options.inputs {
            if !matches!(
                name.as_str(),
                "body"
                    | "path"
                    | "query"
                    | "header"
                    | "cookie"
                    | "form"
                    | "files"
                    | "part"
                    | "claim"
                    | "event"
            ) {
                return Err(INVALID_SPEC);
            }
            input.insert(name.clone(), Schema::compile(schema)?);
        }
        for (p, ty) in &options.coerce {
            if !pointer(p)
                || !p.starts_with("/body/")
                || !matches!(ty.as_str(), "integer" | "boolean")
            {
                return Err(INVALID_SPEC);
            }
        }
        for check in &options.checks {
            if !pointer(&check.path) || check.when.as_ref().is_some_and(|g| !pointer(&g.path)) {
                return Err(INVALID_SPEC);
            }
            let ok = match check.op.as_str() {
                "eq" | "ne" | "lt" | "lte" => {
                    check.right.as_deref().is_some_and(pointer) && check.values.is_none()
                }
                "in" => {
                    check.right.is_none()
                        && check
                            .values
                            .as_ref()
                            .is_some_and(|a| (1..=128).contains(&a.len()))
                }
                "required" | "unique" => check.right.is_none() && check.values.is_none(),
                _ => false,
            };
            if !ok {
                return Err(INVALID_SPEC);
            }
        }
        let output = options.output.as_ref().map(Schema::compile).transpose()?;
        Ok(Self {
            input,
            output,
            options,
        })
    }

    fn reject(&self, issues: Vec<Issue>, stage: &str, language: &str) -> Option<Rejection> {
        let first = issues.first()?;
        let status = if stage == "output" {
            500
        } else {
            self.options
                .statuses
                .get(first.code)
                .copied()
                .unwrap_or(422)
        };
        let messages = self
            .options
            .messages
            .get(language)
            .or_else(|| self.options.messages.get("default"));
        let problems = issues
            .into_iter()
            .map(|issue| {
                let mut row = json!({"path":issue.path,"code":issue.code});
                if let Some(m) = messages.and_then(|set| set.get(issue.code)) {
                    row["message"] = json!(m)
                }
                row
            })
            .collect::<Vec<_>>();
        Some(Rejection {
            status,
            error: json!({"error":{"code":"validation_failed","stage":stage,"issues":problems}}),
        })
    }

    pub fn input(&self, context: &mut Value, language: &str) -> Result<Option<Rejection>> {
        let limit = if self.options.fail_fast { 1 } else { 32 };
        let mut issues = vec![];
        if self.options.defaults
            && let Some(schema) = self.input.get("body")
            && let Some(body) = context.get_mut("body")
        {
            apply_defaults(body, schema.expanded(), &mut 65536)?;
        }
        for (path, kind) in &self.options.coerce {
            if let Some(v) = context.pointer_mut(path)
                && let Some(text) = v.as_str()
            {
                match kind.as_str() {
                    "integer" => {
                        if let Some(n) = http::integer(text) {
                            *v = json!(n)
                        }
                    }
                    "boolean" => {
                        if matches!(text, "true" | "false") {
                            *v = json!(text == "true")
                        }
                    }
                    _ => (),
                }
            }
        }
        for (field, schema) in &self.input {
            if issues.len() >= limit {
                break;
            }
            let path = format!("/{field}");
            if let Some(v) = context.get(field) {
                issues.extend(schema.validate(v, &path, limit - issues.len())?);
            } else {
                issues.push(Issue {
                    path,
                    code: "required",
                })
            }
        }
        for check in &self.options.checks {
            if issues.len() >= limit {
                break;
            }
            if check
                .when
                .as_ref()
                .is_some_and(|g| context.pointer(&g.path) != Some(&g.equals))
            {
                continue;
            }
            let v = context.pointer(&check.path);
            let right = check.right.as_ref().and_then(|p| context.pointer(p));
            let (ok, code) = match check.op.as_str() {
                "eq" => (v.is_some() && v == right, "eq"),
                "ne" => (v.is_some() && right.is_some() && v != right, "ne"),
                "lt" | "lte" => {
                    let pass = v
                        .and_then(Value::as_f64)
                        .zip(right.and_then(Value::as_f64))
                        .is_some_and(|(x, y)| x < y || (x == y && check.op == "lte"));
                    (pass, if check.op == "lt" { "lt" } else { "lte" })
                }
                "required" => (v.is_some_and(|v| !v.is_null()), "required"),
                "in" => (
                    v.is_some_and(|a| check.values.as_ref().is_some_and(|list| list.contains(a))),
                    "in",
                ),
                "unique" => (
                    v.and_then(Value::as_array).is_some_and(|values| {
                        let mut seen = BTreeSet::new();
                        values.iter().all(|item| seen.insert(item.to_string()))
                    }),
                    "unique",
                ),
                _ => return Err(INVALID_SPEC),
            };
            if !ok {
                issues.push(Issue {
                    path: check.path.clone(),
                    code,
                })
            }
        }
        Ok(self.reject(issues, "input", language))
    }
    pub fn output(&self, data: &Value, language: &str) -> Result<Option<Rejection>> {
        let Some(schema) = &self.output else {
            return Ok(None);
        };
        Ok(self.reject(
            schema.validate(data, "/output", if self.options.fail_fast { 1 } else { 32 })?,
            "output",
            language,
        ))
    }
    pub fn checks_output(&self) -> bool {
        self.output.is_some()
    }
    pub fn intentional(&self) -> bool {
        self.options.negative
    }
}

pub(super) fn validate(
    contract: &Value,
    mut context: Value,
    output: Option<Value>,
    language: Option<String>,
) -> Result<Value> {
    let c = Program::compile(contract)?;
    let locale = language.as_deref().unwrap_or("default");
    let problem = c.input(&mut context, locale)?;
    if let Some(r) = problem {
        return Ok(json!({"valid":false,"status":r.status,"report":r.error}));
    }
    if let Some(v) = output
        && let Some(r) = c.output(&v, locale)?
    {
        return Ok(
            json!({"valid":false,"status":r.status,"report":r.error,"intentional":c.intentional()}),
        );
    }
    Ok(json!({"valid":true}))
}

pub(super) fn cases(schema: &Value, sample: Value) -> Result<Value> {
    let schema = Schema::compile(schema)?;
    if !schema.validate(&sample, "", 1)?.is_empty()
        || !sample.is_object()
        || sample.to_string().len() > 4096
    {
        return Err(INVALID_SPEC);
    }
    let mut samples = vec![json!({"id":"positive","value":sample,"valid":true})];
    if let Some(fields) = schema.expanded()["properties"].as_object() {
        for (name, definition) in fields {
            let mut variations = vec![("missing", None), ("null", Some(Value::Null))];
            for (keyword, step) in [("minimum", -1i64), ("maximum", 1)] {
                if let Some(n) = definition[keyword].as_i64() {
                    variations.push((keyword, Some(json!(n))));
                    if let Some(bad) = n.checked_add(step) {
                        variations
                            .push((if step < 0 { "below" } else { "above" }, Some(json!(bad))));
                    }
                }
            }
            for (tag, candidate) in variations {
                if samples.len() >= 48 {
                    break;
                }
                let mut value = sample.clone();
                let fields = value.as_object_mut().ok_or(INVALID_SPEC)?;
                if let Some(v) = candidate {
                    fields.insert(name.clone(), v);
                } else {
                    fields.remove(name);
                }
                if value == sample {
                    continue;
                }
                let issues = schema.validate(&value, "", 2)?;
                if issues.len() <= 1 {
                    samples.push(
                        json!({"id":format!("{name}-{tag}"),"value":value,"valid":issues.is_empty(),
                        "code":issues.first().map(|item|item.code)}),
                    );
                }
            }
        }
    }
    Ok(json!({"review_required":true,"cases":samples}))
}
