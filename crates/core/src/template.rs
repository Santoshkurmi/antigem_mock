//! A closed expression tree. Evaluation never treats captured or generated
//! strings as code. All references target immutable, declared inputs.
use crate::{Diagnostic, Result, matching::Bindings, schema::Schema};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const BAD: Diagnostic = Diagnostic("invalid_template");
const LIMIT: Diagnostic = Diagnostic("template_limit");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    #[serde(rename = "type")]
    kind: String,
    default: Value,
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub enabled: bool,
    pub seed: u64,
    pub clock_ms: u64,
    parameters: BTreeMap<String, Parameter>,
    values: BTreeMap<String, Value>,
    fixtures: BTreeMap<String, Value>,
    snippets: BTreeMap<String, Value>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            enabled: true,
            seed: 1,
            clock_ms: 0,
            parameters: BTreeMap::new(),
            values: BTreeMap::new(),
            fixtures: BTreeMap::new(),
            snippets: BTreeMap::new(),
        }
    }
}

fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !crate::matching::sensitive(s)
}
fn lookup(path: &str) -> Result<Vec<&str>> {
    let parts: Vec<_> = path.split('.').collect();
    if !(2..=8).contains(&parts.len())
        || !matches!(
            parts[0],
            "capture" | "params" | "fixtures" | "local" | "arg"
        )
        || !parts[1..].iter().all(|s| safe(s))
    {
        return Err(Diagnostic("forbidden_source"));
    }
    Ok(parts)
}
fn references<'a>(source: &'a str, mut add: impl FnMut(&'a str, bool) -> Result<()>) -> Result<()> {
    let mut rest = source;
    while let Some((plain, tail)) = rest.split_once("${") {
        add(plain, false)?;
        let (key, after) = tail.split_once('}').ok_or(BAD)?;
        lookup(key)?;
        add(key, true)?;
        rest = after;
    }
    add(rest, false)
}

impl Library {
    pub fn validate(&self) -> Result<()> {
        if self.parameters.len() + self.snippets.len() + self.fixtures.len() > 256 {
            return Err(LIMIT);
        }
        for (name, param) in &self.parameters {
            if !safe(name) {
                return Err(BAD);
            }
            let s = Schema::compile(&json!({"type":param.kind}))?;
            if !s.matches(&param.default) || self.values.get(name).is_some_and(|v| !s.matches(v)) {
                return Err(Diagnostic("parameter_type"));
            }
        }
        if self.values.keys().any(|k| !self.parameters.contains_key(k))
            || self.fixtures.keys().any(|k| !safe(k))
        {
            return Err(BAD);
        }
        for (name, body) in &self.snippets {
            if !safe(name) {
                return Err(BAD);
            }
            self.check(body, &mut vec![name.clone()], &mut 2048, 0)?;
        }
        Ok(())
    }
    pub fn check_expr(&self, v: &Value) -> Result<()> {
        self.check(v, &mut vec![], &mut 2048, 0)
    }
    fn check(&self, v: &Value, stack: &mut Vec<String>, n: &mut usize, depth: usize) -> Result<()> {
        *n = n.checked_sub(1).ok_or(LIMIT)?;
        if depth > 16 {
            return Err(LIMIT);
        }
        let d = depth + 1;
        if let Some(list) = v.as_array() {
            for part in list {
                self.check(part, stack, n, d)?
            }
            return Ok(());
        }
        let Some(m) = v.as_object() else {
            return Ok(());
        };
        let Some((op, data)) = m.iter().find(|(k, _)| k.starts_with('$')) else {
            for val in m.values() {
                self.check(val, stack, n, d)?
            }
            return Ok(());
        };
        let name = || data.as_str().ok_or(BAD);
        match (op.as_str(), m.len()) {
            ("$literal", 1) => {}
            ("$get", 1 | 2) if m.len() == 1 || m.contains_key("default") => {
                lookup(name()?)?;
                if let Some(fallback) = m.get("default") {
                    self.check(fallback, stack, n, d)?
                }
            }
            ("$text", 1) => references(name()?, |_, _| Ok(()))?,
            ("$clock", 1) if data == "ms" => {}
            ("$id", 1) if safe(name()?) => {}
            ("$fake", 1) if matches!(name()?, "name" | "city" | "email" | "word") => {}
            ("$pick", 1) | ("$join", 1) => self.check(data, stack, n, d)?,
            ("$sample", 1) => {
                Schema::compile(data)?;
            }
            ("$call", 1 | 2) if m.len() == 1 || m.contains_key("with") => {
                let id = name()?;
                if stack.iter().any(|s| s == id) {
                    return Err(Diagnostic("recursive_template"));
                }
                if let Some(args) = m.get("with") {
                    self.check(args, stack, n, d)?;
                }
                stack.push(id.to_owned());
                self.check(
                    self.snippets.get(id).ok_or(Diagnostic("unknown_snippet"))?,
                    stack,
                    n,
                    d,
                )?;
                stack.pop();
            }
            ("$each", 1) => {
                let local = data["as"].as_str().filter(|s| safe(s)).ok_or(BAD)?;
                if data.as_object().is_none_or(|o| o.len() != 3)
                    || stack.iter().any(|s| s == local)
                    || self.parameters.contains_key(local)
                    || self.fixtures.contains_key(local)
                {
                    return Err(Diagnostic("shadowed_binding"));
                }
                self.check(data.get("from").ok_or(BAD)?, stack, n, d)?;
                stack.push(local.to_owned());
                self.check(data.get("do").ok_or(BAD)?, stack, n, d)?;
                stack.pop();
            }
            _ => return Err(BAD),
        }
        Ok(())
    }
    pub fn render(&self, expr: &Value, captures: &Bindings, slot: usize) -> Result<String> {
        if !self.enabled {
            return Err(Diagnostic("templates_disabled"));
        }
        self.check_expr(expr)?;
        let mut ctx = Run {
            lib: self,
            captures,
            locals: BTreeMap::new(),
            budget: 256 * 1024,
            steps: 8192,
            random: self.seed.wrapping_add(slot as u64),
            serial: 0,
        };
        let v = ctx.eval(expr, &Value::Null)?;
        let out = match v {
            Value::String(s) => s,
            _ => v.to_string(),
        };
        if out.len() > 65536 {
            return Err(LIMIT);
        }
        Ok(out)
    }
}

struct Run<'a> {
    lib: &'a Library,
    captures: &'a Bindings,
    locals: BTreeMap<String, Value>,
    budget: usize,
    steps: usize,
    random: u64,
    serial: u64,
}
impl Run<'_> {
    fn draw(&mut self, n: usize) -> Result<usize> {
        if n == 0 {
            return Err(Diagnostic("empty_dataset"));
        }
        self.random = self
            .random
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        Ok(((self.random >> 32) % (n as u64)) as usize)
    }
    fn read(&self, path: &str, args: &Value) -> Result<Option<Value>> {
        let parts = lookup(path)?;
        let key = parts[1];
        let mut value = match parts[0] {
            "capture" => self.captures.get(key),
            "params" => self
                .lib
                .values
                .get(key)
                .or_else(|| self.lib.parameters.get(key).map(|p| &p.default)),
            "fixtures" => self.lib.fixtures.get(key),
            "local" => self.locals.get(key),
            "arg" => args.get(key),
            _ => return Err(BAD),
        };
        for k in &parts[2..] {
            value = value.and_then(|v| v.get(*k))
        }
        Ok(value.cloned())
    }
    fn eval(&mut self, v: &Value, args: &Value) -> Result<Value> {
        self.steps = self.steps.checked_sub(1).ok_or(LIMIT)?;
        let result = self.inner(v, args)?;
        self.budget = self
            .budget
            .checked_sub(result.to_string().len())
            .ok_or(LIMIT)?;
        Ok(result)
    }
    fn inner(&mut self, v: &Value, args: &Value) -> Result<Value> {
        if let Some(list) = v.as_array() {
            let mut result = vec![];
            for child in list {
                result.push(self.eval(child, args)?)
            }
            return Ok(result.into());
        }
        let Some(map) = v.as_object() else {
            return Ok(v.clone());
        };
        let Some((op, data)) = map.iter().find(|(name, _)| name.starts_with('$')) else {
            let mut result = Map::new();
            for (k, x) in map {
                result.insert(k.clone(), self.eval(x, args)?);
            }
            return Ok(result.into());
        };
        let name = data.as_str().unwrap_or("");
        match op.as_str() {
            "$literal" => Ok(data.clone()),
            "$get" => match self.read(name, args)? {
                Some(value) => Ok(value),
                None => self.eval(v.get("default").ok_or(Diagnostic("missing_binding"))?, args),
            },
            "$text" => {
                let mut out = String::new();
                references(name, |key, var| {
                    if var {
                        let value = self.read(key, args)?.ok_or(Diagnostic("missing_binding"))?;
                        match value {
                            Value::String(s) => out.push_str(&s),
                            Value::Object(_) | Value::Array(_) => {
                                return Err(Diagnostic("scalar_required"));
                            }
                            _ => out.push_str(&value.to_string()),
                        }
                    } else {
                        out.push_str(key)
                    }
                    if out.len() > 65536 {
                        return Err(LIMIT);
                    }
                    Ok(())
                })?;
                Ok(out.into())
            }
            "$each" => {
                let binding = data["as"].as_str().ok_or(BAD)?;
                if self.locals.contains_key(binding) {
                    return Err(Diagnostic("shadowed_binding"));
                }
                let Value::Array(list) = self.eval(&data["from"], args)? else {
                    return Err(Diagnostic("list_required"));
                };
                if list.len() > 1024 {
                    return Err(LIMIT);
                }
                let mut results = vec![];
                for child in list {
                    self.locals.insert(binding.to_owned(), child);
                    results.push(self.eval(&data["do"], args)?);
                    self.locals.remove(binding);
                }
                Ok(results.into())
            }
            "$call" => {
                let vars = self.eval(&v["with"], args)?;
                if !vars.is_object() && !vars.is_null() {
                    return Err(BAD);
                }
                self.eval(&self.lib.snippets[name], &vars)
            }
            "$pick" => {
                let list = self.eval(data, args)?;
                let list = list.as_array().ok_or(BAD)?;
                Ok(list[self.draw(list.len())?].clone())
            }
            "$join" => {
                let list = self.eval(data, args)?;
                let mut result = String::new();
                for v in list.as_array().ok_or(BAD)? {
                    result.push_str(v.as_str().ok_or(BAD)?)
                }
                Ok(result.into())
            }
            "$clock" => Ok(self.lib.clock_ms.into()),
            "$id" => {
                self.serial += 1;
                Ok(format!("{name}-{:016x}-{}", self.random, self.serial).into())
            }
            "$fake" => {
                let labels = match name {
                    "name" => ["Asha", "Jun", "Amal", "Noa"],
                    "city" => ["Kathmandu", "Tokyo", "Lima", "Oslo"],
                    "email" => [
                        "a@example.invalid",
                        "b@example.invalid",
                        "c@example.invalid",
                        "d@example.invalid",
                    ],
                    _ => ["river", "tree", "cloud", "lake"],
                };
                Ok(labels[self.draw(labels.len())?].into())
            }
            "$sample" => Schema::compile(data)?.example(),
            _ => Err(BAD),
        }
    }
}
