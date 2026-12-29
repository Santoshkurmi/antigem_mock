//! Pure data handlers. Substitution uses bounded, typed JSON nodes. Text
//! containing an expression is never interpreted on a second pass.
use super::*;
use crate::schema::Schema;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Client,
    Peer,
    Hosted,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Read,
    Write,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub at_ms: u64,
    pub text: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handler {
    pub output: Value,
    #[serde(default)]
    pub delay_ms: u64,
    #[serde(default)]
    pub progress: Vec<Progress>,
    #[serde(default)]
    pub fail_on: Vec<u32>,
    #[serde(default)]
    pub lose_ack_on: Vec<u32>,
    #[serde(default)]
    pub table: BTreeMap<String, Value>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub description: String,
    pub revision: u64,
    pub owner: Owner,
    pub class: Class,
    pub enabled: bool,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub actors: Vec<String>,
    #[serde(default)]
    pub runs: Vec<String>,
    #[serde(default)]
    pub keys: Vec<u64>,
    #[serde(default)]
    pub approval: bool,
    pub arguments: Value,
    pub result: Value,
    pub example: Value,
    pub expected: Value,
    pub handler: Option<Handler>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub schema: String,
    pub revision: u64,
    pub tools: Vec<Definition>,
}

pub(super) fn safe(v: &Value) -> bool {
    match v {
        Value::String(s) => !crate::pack::sensitive(s),
        Value::Object(obj) => obj
            .iter()
            .all(|(k, v)| !crate::matching::sensitive(k) && !crate::pack::sensitive(k) && safe(v)),
        Value::Array(a) => a.iter().all(safe),
        _ => true,
    }
}
fn render(
    expr: &Value,
    args: &Value,
    table: &BTreeMap<String, Value>,
    budget: &mut usize,
) -> Result<Value> {
    *budget = budget.checked_sub(1).ok_or(LIMIT)?;
    if let Some(d) = expr.as_object() {
        if d.keys().any(|s| s.starts_with('$')) {
            if d.len() != 1 {
                return Err(BAD);
            }
            let (op, value) = d.iter().next().ok_or(BAD)?;
            match op.as_str() {
                "$arg" | "$lookup" => {
                    let key = value.as_str().filter(|v| valid(v)).ok_or(BAD)?;
                    let mut v = args.get(key).ok_or(Diagnostic("unknown_argument"))?;
                    if op == "$lookup" {
                        let k = match v {
                            Value::String(s) => s.clone(),
                            Value::Number(_) => v.to_string(),
                            _ => return Err(BAD),
                        };
                        v = table.get(&k).ok_or(Diagnostic("tool_lookup_miss"))?;
                    }
                    *budget = budget.checked_sub(v.to_string().len()).ok_or(LIMIT)?;
                    return Ok(v.clone());
                }
                "$join" => {
                    let mut s = String::new();
                    for v in value.as_array().ok_or(BAD)? {
                        let part = render(v, args, table, budget)?;
                        match part {
                            Value::String(t) => s.push_str(&t),
                            Value::Number(_) | Value::Bool(_) => s.push_str(&part.to_string()),
                            _ => return Err(BAD),
                        }
                        if s.len() > 8192 {
                            return Err(LIMIT);
                        }
                    }
                    return Ok(s.into());
                }
                _ => return Err(BAD),
            }
        }
        let mut out = serde_json::Map::new();
        for (k, v) in d {
            out.insert(k.clone(), render(v, args, table, budget)?);
        }
        return Ok(Value::Object(out));
    }
    if let Some(a) = expr.as_array() {
        return Ok(Value::Array(
            a.iter()
                .map(|v| render(v, args, table, budget))
                .collect::<Result<_>>()?,
        ));
    }
    Ok(expr.clone())
}
impl Definition {
    pub fn offered(&self, scope: &Scope) -> bool {
        self.enabled
            && (self.keys.is_empty() || self.keys.contains(&scope.key_id))
            && (self.actors.is_empty() || self.actors.contains(&scope.actor))
            && (self.runs.is_empty() || self.runs.contains(&scope.run))
    }
    pub fn needs_approval(&self) -> bool {
        self.class == Class::Write || self.approval
    }
    pub fn public(&self) -> Value {
        json!({"name":self.name,"aliases":self.aliases,"description":self.description,"owner":self.owner,"class":self.class,
            "revision":self.revision,"arguments":self.arguments,"result":self.result,"approval":self.needs_approval(),"example":self.example})
    }
    pub fn matches(&self, n: &str) -> bool {
        n == self.name || self.aliases.iter().any(|v| v == n)
    }
    pub fn prepare(&self, args: &Value) -> Result<Option<Value>> {
        if args.to_string().len() > 8192
            || !args.is_object()
            || !safe(args)
            || !Schema::compile(&self.arguments)?.matches(args)
        {
            return Err(Diagnostic("tool_argument_schema"));
        }
        let Some(h) = &self.handler else {
            return Ok(None);
        };
        let output = render(&h.output, args, &h.table, &mut 16384)?;
        if output.to_string().len() > 8192
            || !safe(&output)
            || !Schema::compile(&self.result)?.matches(&output)
        {
            return Err(Diagnostic("tool_result_schema"));
        }
        Ok(Some(output))
    }
}
impl Inventory {
    pub fn validate(&self) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|_| BAD)?;
        if self.schema != "antigem.toolbox/v1"
            || self.revision == 0
            || self.revision > 1_000_000
            || self.tools.len() > 64
            || bytes.len() > 262144
            || !safe(&json!(self))
        {
            return Err(BAD);
        }
        let mut names = BTreeSet::new();
        for d in &self.tools {
            if d.description.len() > 512
                || d.description.is_empty()
                || d.revision == 0
                || d.revision > 1_000_000
                || d.aliases.len() > 8
                || d.keys.len() > 128
                || d.actors.len() > 64
                || d.runs.len() > 64
                || d.keys.contains(&0)
                || d.actors.iter().chain(&d.runs).any(|v| !valid(v))
                || std::iter::once(&d.name)
                    .chain(&d.aliases)
                    .any(|n| !valid(n) || !names.insert(n.to_ascii_lowercase()))
                || (d.owner == Owner::Client) != d.handler.is_none()
                || d.arguments["type"] != "object"
                || !Schema::compile(&d.result)?.matches(&d.expected)
                || d.expected.to_string().len() > 8192
            {
                return Err(BAD);
            }
            if let Some(h) = &d.handler
                && (h.delay_ms > 300000
                    || h.progress.len() > 24
                    || h.progress.windows(2).any(|a| a[0].at_ms > a[1].at_ms)
                    || h.progress
                        .iter()
                        .any(|v| v.at_ms > h.delay_ms || v.text.len() > 256)
                    || h.fail_on.len() > 64
                    || h.lose_ack_on.len() > 64
                    || h.fail_on.contains(&0)
                    || h.lose_ack_on.contains(&0)
                    || h.table.len() > 256)
            {
                return Err(BAD);
            }
            if d.prepare(&d.example)?.is_some_and(|v| v != d.expected) {
                return Err(Diagnostic("example_receipt_mismatch"));
            }
        }
        Ok(())
    }
    pub fn get(&self, scope: &Scope, name: &str) -> Result<&Definition> {
        self.tools
            .iter()
            .find(|v| v.offered(scope) && v.matches(name))
            .ok_or(Diagnostic("tool_not_offered"))
    }
}
