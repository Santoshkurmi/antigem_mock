//! Local, finite schema subset used for tool arguments and structured replies.
use crate::{Diagnostic, Result};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

const BAD: Diagnostic = Diagnostic("unsupported_schema");
const LIMIT: Diagnostic = Diagnostic("schema_limit");
const IMPOSSIBLE: Diagnostic = Diagnostic("no_example");
const BYTES: usize = 65536;

pub struct Schema(Value);

impl Schema {
    pub fn compile(s: &Value) -> Result<Self> {
        let mut b = Budget {
            visits: 512,
            bytes: BYTES,
        };
        if let Some(defs) = s.get("$defs") {
            for value in defs.as_object().ok_or(BAD)?.values() {
                resolve(value, s, 1, &mut b)?;
            }
        }
        Ok(Self(resolve(s, s, 0, &mut b)?))
    }
    pub fn matches(&self, v: &Value) -> bool {
        test(&self.0, v)
    }
    pub fn example(&self) -> Result<Value> {
        let mut budget = Budget {
            visits: 2048,
            bytes: BYTES,
        };
        let v = sample(&self.0, &mut budget)?;
        if self.matches(&v) && v.to_string().len() <= BYTES {
            Ok(v)
        } else {
            Err(IMPOSSIBLE)
        }
    }
}

pub fn matches(s: &Value, value: &Value) -> bool {
    Schema::compile(s).is_ok_and(|s| s.matches(value))
}

struct Budget {
    visits: usize,
    bytes: usize,
}
impl Budget {
    fn take(&mut self, n: usize) -> Result<()> {
        self.bytes = self.bytes.checked_sub(n).ok_or(LIMIT)?;
        Ok(())
    }
    fn visit(&mut self) -> Result<()> {
        self.visits = self.visits.checked_sub(1).ok_or(LIMIT)?;
        self.take(1)
    }
}

fn resolve(node: &Value, root: &Value, depth: usize, b: &mut Budget) -> Result<Value> {
    if depth > 16 {
        return Err(LIMIT);
    }
    b.visit()?;
    let obj = node.as_object().ok_or(BAD)?;
    if let Some(r) = obj.get("$ref") {
        if obj.keys().any(|k| k != "$ref" && k != "$defs") {
            return Err(BAD);
        }
        let name = r
            .as_str()
            .and_then(|s| s.strip_prefix("#/$defs/"))
            .filter(|s| !s.is_empty() && !s.contains(['/', '~']))
            .ok_or(BAD)?;
        return resolve(root["$defs"].get(name).ok_or(BAD)?, root, depth + 1, b);
    }
    let mut out = Map::new();
    for (key, value) in obj {
        match key.as_str() {
            "$defs" if depth == 0 => continue,
            "description" | "title" if value.is_string() => continue,
            "properties" => {
                let mut props = Map::new();
                for (name, sub) in value.as_object().ok_or(BAD)? {
                    b.take(name.len())?;
                    props.insert(name.clone(), resolve(sub, root, depth + 1, b)?);
                }
                out.insert(key.clone(), Value::Object(props));
                continue;
            }
            "items" => {
                out.insert(key.clone(), resolve(value, root, depth + 1, b)?);
                continue;
            }
            "type" => {
                let literal = value.as_str().ok_or(BAD)?;
                let t = literal.to_ascii_lowercase();
                if !matches!(
                    t.as_str(),
                    "object" | "array" | "integer" | "number" | "string" | "null" | "boolean"
                ) || (literal != t && literal != t.to_ascii_uppercase())
                {
                    return Err(BAD);
                }
                out.insert(key.clone(), t.into());
                continue;
            }
            "required" => {
                let names = value.as_array().ok_or(BAD)?;
                let mut unique = BTreeSet::new();
                if names
                    .iter()
                    .any(|n| n.as_str().is_none_or(|s| !unique.insert(s)))
                {
                    return Err(BAD);
                }
            }
            "minimum" | "maximum" if value.is_number() => {}
            "minLength" | "maxLength" if value.as_u64().is_some_and(|n| n <= 65536) => {}
            "minItems" | "maxItems" if value.as_u64().is_some_and(|n| n <= 1024) => {}
            "additionalProperties" if value.is_boolean() => {}
            "enum" if value.as_array().is_some_and(|v| !v.is_empty()) => {}
            "const" => {}
            _ => return Err(BAD),
        }
        b.take(value.to_string().len())?;
        out.insert(key.clone(), value.clone());
    }
    Ok(out.into())
}

fn range(s: &Value, n: f64, min: &str, max: &str) -> bool {
    s[min].as_f64().is_none_or(|x| n >= x) && s[max].as_f64().is_none_or(|x| n <= x)
}

fn test(s: &Value, v: &Value) -> bool {
    if s.get("const").is_some_and(|c| c != v)
        || s["enum"].as_array().is_some_and(|e| !e.contains(v))
    {
        return false;
    }
    let correct = match s["type"].as_str() {
        None => true,
        Some("object") => v.is_object(),
        Some("array") => v.is_array(),
        Some("integer") => v.is_i64() || v.is_u64(),
        Some("number") => v.is_number(),
        Some("boolean") => v.is_boolean(),
        Some("string") => v.is_string(),
        Some("null") => v.is_null(),
        _ => false,
    };
    if !correct {
        return false;
    }
    match v {
        Value::Object(o) => {
            if s["required"]
                .as_array()
                .is_some_and(|r| r.iter().any(|n| !o.contains_key(n.as_str().unwrap())))
            {
                return false;
            }
            o.iter().all(|(k, v)| {
                s["properties"]
                    .get(k)
                    .map_or_else(|| s["additionalProperties"] != false, |sub| test(sub, v))
            })
        }
        Value::Array(a) => {
            range(s, a.len() as f64, "minItems", "maxItems")
                && s.get("items").is_none_or(|i| a.iter().all(|v| test(i, v)))
        }
        Value::Number(n) => range(s, n.as_f64().unwrap(), "minimum", "maximum"),
        Value::String(t) => range(s, t.chars().count() as f64, "minLength", "maxLength"),
        _ => true,
    }
}

fn sample(s: &Value, b: &mut Budget) -> Result<Value> {
    b.visit()?;
    if let Some(value) = s.get("const").or_else(|| {
        s["enum"]
            .as_array()
            .and_then(|a| a.iter().find(|v| test(s, v)))
    }) {
        b.take(value.to_string().len())?;
        return Ok(value.clone());
    }
    match s["type"].as_str() {
        Some("object") | None
            if s["type"] == "object"
                || s.get("properties").is_some()
                || s.get("required").is_some() =>
        {
            let mut object = Map::new();
            for field in s["required"].as_array().into_iter().flatten() {
                let name = field.as_str().ok_or(BAD)?;
                b.take(name.len())?;
                let default = json!({});
                let spec = s["properties"].get(name).unwrap_or(&default);
                object.insert(name.into(), sample(spec, b)?);
            }
            Ok(object.into())
        }
        Some("array") => {
            let n = s["minItems"].as_u64().unwrap_or(0);
            let spec = &s["items"];
            let mut items = vec![];
            for _ in 0..n {
                items.push(sample(spec, b)?)
            }
            Ok(items.into())
        }
        Some("string") => {
            let n = s["minLength"]
                .as_u64()
                .unwrap_or(1)
                .min(s["maxLength"].as_u64().unwrap_or(65536)) as usize;
            b.take(n)?;
            Ok("x".repeat(n).into())
        }
        Some("integer") | Some("number") => {
            let n = s["minimum"]
                .as_f64()
                .unwrap_or(0.)
                .min(s["maximum"].as_f64().unwrap_or(f64::MAX));
            if s["type"] == "integer" {
                let n = if s.get("minimum").is_some() {
                    n.ceil()
                } else {
                    n.floor()
                };
                Ok((n as i64).into())
            } else {
                Ok(n.into())
            }
        }
        Some("boolean") => Ok(false.into()),
        _ => Ok(Value::Null),
    }
}
