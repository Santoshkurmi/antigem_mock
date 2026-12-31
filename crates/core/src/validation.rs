//! Closed service validation profile. New features do not change the model
//! output schema language. Instances and diagnostics have separate budgets.
use crate::{Diagnostic, Result, pack::sensitive};
use regex_lite::{Regex, RegexBuilder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
const BAD: Diagnostic = Diagnostic("unsupported_contract");
const LIMIT: Diagnostic = Diagnostic("contract_limit");

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub path: String,
    pub code: &'static str,
}

pub struct Schema {
    source: Value,
    patterns: BTreeMap<String, Regex>,
}
struct Build {
    nodes: usize,
    bytes: usize,
    patterns: BTreeMap<String, Regex>,
}

fn types(v: &Value) -> Result<Vec<&str>> {
    let values = match v {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) if a.len() <= 7 && !a.is_empty() => a
            .iter()
            .map(|t| t.as_str().ok_or(BAD))
            .collect::<Result<_>>()?,
        _ => return Err(BAD),
    };
    if values.iter().any(|s| {
        !matches!(
            *s,
            "object" | "array" | "integer" | "number" | "string" | "boolean" | "null"
        )
    }) || values.iter().collect::<BTreeSet<_>>().len() != values.len()
    {
        return Err(BAD);
    }
    Ok(values)
}
fn field(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 96
        && !name.contains(['~', '/'])
        && !name.chars().any(char::is_control)
        && !matches!(name, "__proto__" | "prototype" | "constructor")
        && !sensitive(name)
}

impl Build {
    fn node(&mut self, raw: &Value, root: &Value, depth: usize) -> Result<Value> {
        if depth > 14 {
            return Err(LIMIT);
        }
        self.nodes = self.nodes.checked_sub(1).ok_or(LIMIT)?;
        let obj = raw.as_object().ok_or(BAD)?;
        if let Some(reference) = obj.get("$ref") {
            if obj
                .keys()
                .any(|k| k != "$ref" && !(depth == 0 && k == "$defs"))
            {
                return Err(BAD);
            }
            let id = reference
                .as_str()
                .and_then(|s| s.strip_prefix("#/$defs/"))
                .filter(|s| field(s))
                .ok_or(BAD)?;
            return self.node(root["$defs"].get(id).ok_or(BAD)?, root, depth + 1);
        }
        let mut out = json!({});
        for (k, v) in obj {
            self.bytes = self.bytes.checked_sub(k.len() + 2).ok_or(LIMIT)?;
            match k.as_str() {
                "$defs" if depth == 0 => continue,
                "properties" => {
                    let mut fields = json!({});
                    for (name, definition) in v.as_object().ok_or(BAD)? {
                        if !field(name) {
                            return Err(BAD);
                        }
                        self.bytes = self.bytes.checked_sub(name.len()).ok_or(LIMIT)?;
                        fields[name] = self.node(definition, root, depth + 1)?;
                    }
                    out[k] = fields;
                    continue;
                }
                "items" => {
                    out[k] = self.node(v, root, depth + 1)?;
                    continue;
                }
                "anyOf" | "oneOf" | "allOf" => {
                    let alternatives = v
                        .as_array()
                        .filter(|x| (1..=8).contains(&x.len()))
                        .ok_or(BAD)?;
                    out[k] = Value::Array(
                        alternatives
                            .iter()
                            .map(|a| self.node(a, root, depth + 1))
                            .collect::<Result<_>>()?,
                    );
                    continue;
                }
                "type" => {
                    types(v)?;
                }
                "required" => {
                    let mut seen = BTreeSet::new();
                    for name in v.as_array().ok_or(BAD)? {
                        let n = name.as_str().filter(|s| field(s)).ok_or(BAD)?;
                        if !seen.insert(n) {
                            return Err(BAD);
                        }
                    }
                }
                "pattern" => {
                    let pattern = v
                        .as_str()
                        .filter(|s| !s.is_empty() && s.len() <= 256)
                        .ok_or(BAD)?;
                    if !self.patterns.contains_key(pattern) {
                        if self.patterns.len() >= 16 {
                            return Err(LIMIT);
                        }
                        let re = RegexBuilder::new(pattern)
                            .size_limit(8192)
                            .nest_limit(10)
                            .build()
                            .map_err(|_| BAD)?;
                        self.patterns.insert(pattern.into(), re);
                    }
                }
                "format" if matches!(v.as_str(), Some("email" | "date" | "uuid")) => (),
                "minLength" | "maxLength" | "minItems" | "maxItems" | "minProperties"
                | "maxProperties"
                    if v.as_u64().is_some_and(|n| n <= 65536) => {}
                "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum"
                    if v.is_number() => {}
                "additionalProperties" | "uniqueItems" if v.is_boolean() => (),
                "enum" if v.as_array().is_some_and(|a| !a.is_empty() && a.len() <= 64) => (),
                "const" | "default" => (),
                "title" | "description" if v.is_string() => (),
                _ => return Err(BAD),
            }
            self.bytes = self.bytes.checked_sub(v.to_string().len()).ok_or(LIMIT)?;
            out[k] = v.clone();
        }
        Ok(out)
    }
}

fn matches_type(ty: &str, v: &Value) -> bool {
    match ty {
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "object" => v.is_object(),
        "array" => v.is_array(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        _ => false,
    }
}
fn format_ok(kind: &str, s: &str) -> bool {
    match kind {
        "email" => {
            s.len() <= 254
                && !s.chars().any(char::is_whitespace)
                && s.split_once('@').is_some_and(|(left, right)| {
                    !left.is_empty()
                        && !right.contains('@')
                        && right.contains('.')
                        && right.split('.').all(|l| !l.is_empty())
                })
        }
        "uuid" => {
            s.len() == 36
                && s.bytes().enumerate().all(|(i, c)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                })
        }
        "date"
            if s.len() == 10
                && s.bytes().enumerate().all(|(i, c)| {
                    if matches!(i, 4 | 7) {
                        c == b'-'
                    } else {
                        c.is_ascii_digit()
                    }
                }) =>
        {
            let y = s[..4].parse::<u32>().unwrap_or(0);
            let m = s[5..7].parse::<usize>().unwrap_or(0);
            let d = s[8..].parse::<u32>().unwrap_or(0);
            let leap = y.is_multiple_of(400) || (y.is_multiple_of(4) && !y.is_multiple_of(100));
            let days = [
                0,
                31,
                28 + u32::from(leap),
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            y > 0 && d > 0 && days.get(m).is_some_and(|&n| d <= n)
        }
        _ => false,
    }
}

impl Schema {
    pub fn compile(source: &Value) -> Result<Self> {
        let mut b = Build {
            nodes: 256,
            bytes: 65536,
            patterns: BTreeMap::new(),
        };
        if let Some(defs) = source.get("$defs") {
            for (name, node) in defs.as_object().ok_or(BAD)? {
                if !field(name) {
                    return Err(BAD);
                }
                b.node(node, source, 1)?;
            }
        }
        Ok(Self {
            source: b.node(source, source, 0)?,
            patterns: b.patterns,
        })
    }
    pub fn expanded(&self) -> &Value {
        &self.source
    }
    pub fn validate(&self, instance: &Value, path: &str, limit: usize) -> Result<Vec<Issue>> {
        if !(1..=64).contains(&limit) {
            return Err(LIMIT);
        }
        let mut work = Work {
            left: 16384,
            chars: 262144,
            issues: vec![],
            limit,
            patterns: &self.patterns,
        };
        work.visit(&self.source, instance, path)?;
        Ok(work.issues)
    }
}

struct Work<'a> {
    left: usize,
    chars: usize,
    issues: Vec<Issue>,
    limit: usize,
    patterns: &'a BTreeMap<String, Regex>,
}

impl Work<'_> {
    fn error(&mut self, path: &str, code: &'static str) {
        if self.issues.len() < self.limit {
            self.issues.push(Issue {
                path: path.into(),
                code,
            })
        }
    }
    fn length(&mut self, s: &Value, n: usize, path: &str, low: &'static str, high: &'static str) {
        if s[low].as_u64().is_some_and(|v| (n as u64) < v) {
            self.error(path, low)
        }
        if s[high].as_u64().is_some_and(|v| (n as u64) > v) {
            self.error(path, high)
        }
    }
    fn visit(&mut self, s: &Value, v: &Value, path: &str) -> Result<()> {
        if self.issues.len() >= self.limit {
            return Ok(());
        }
        self.left = self.left.checked_sub(1).ok_or(LIMIT)?;
        if let Some(t) = s.get("type")
            && !types(t)?.into_iter().any(|ty| matches_type(ty, v))
        {
            self.error(path, "type");
            return Ok(());
        }
        if s.get("const").is_some_and(|x| x != v) {
            self.error(path, "const")
        }
        if s["enum"].as_array().is_some_and(|a| !a.contains(v)) {
            self.error(path, "enum")
        }
        for kind in ["allOf", "anyOf", "oneOf"] {
            if let Some(items) = s[kind].as_array() {
                if self.issues.len() == self.limit {
                    return Ok(());
                }
                let at = self.issues.len();
                let mut matched = 0;
                for branch in items {
                    self.visit(branch, v, path)?;
                    matched += usize::from(self.issues.len() == at);
                    self.issues.truncate(at);
                }
                if (kind == "anyOf" && matched == 0)
                    || (kind == "oneOf" && matched != 1)
                    || (kind == "allOf" && matched != items.len())
                {
                    self.error(path, kind)
                }
            }
        }
        if let Some(n) = v.as_f64() {
            for key in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"] {
                if s[key].as_f64().is_some_and(|c| match key {
                    "minimum" => n < c,
                    "maximum" => n > c,
                    "exclusiveMinimum" => n <= c,
                    _ => n >= c,
                }) {
                    self.error(path, key)
                }
            }
        }
        if let Some(text) = v.as_str() {
            self.chars = self.chars.checked_sub(text.len()).ok_or(LIMIT)?;
            self.length(s, text.chars().count(), path, "minLength", "maxLength");
            if s["format"].as_str().is_some_and(|f| !format_ok(f, text)) {
                self.error(path, "format")
            }
            if let Some(r) = s["pattern"].as_str()
                && !self.patterns[r].is_match(text)
            {
                self.error(path, "pattern")
            }
        }
        if let Some(a) = v.as_array() {
            self.length(s, a.len(), path, "minItems", "maxItems");
            if s["uniqueItems"] == true {
                let mut seen = BTreeSet::new();
                for item in a {
                    let key = item.to_string();
                    self.chars = self.chars.checked_sub(key.len()).ok_or(LIMIT)?;
                    if !seen.insert(key) {
                        self.error(path, "uniqueItems");
                        break;
                    }
                }
            }
            if let Some(items) = s.get("items") {
                for (i, item) in a.iter().enumerate() {
                    if self.issues.len() >= self.limit {
                        break;
                    }
                    self.visit(items, item, &format!("{path}/{i}"))?;
                }
            }
        }
        if let Some(obj) = v.as_object() {
            self.length(s, obj.len(), path, "minProperties", "maxProperties");
            if let Some(required) = s["required"].as_array() {
                for k in required {
                    let key = k.as_str().ok_or(BAD)?;
                    if !obj.contains_key(key) {
                        self.error(&format!("{path}/{key}"), "required")
                    }
                }
            }
            for (key, value) in obj {
                if self.issues.len() >= self.limit {
                    break;
                }
                if let Some(schema) = s["properties"].get(key) {
                    self.visit(schema, value, &format!("{path}/{key}"))?;
                } else if s["additionalProperties"] == false {
                    // Never echo an untrusted property name in an error.
                    self.error(path, "additionalProperties")
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structural_errors_are_ordered_and_masked() {
        let s=Schema::compile(&json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"},
            "ids":{"type":"array","minItems":2,"uniqueItems":true,"items":{"type":"integer","minimum":1}},
            "joined":{"type":["null","string"],"format":"date"}},"additionalProperties":false})).unwrap();
        let v = json!({"ids":[0,0],"joined":"2023-02-29","private_marker":1});
        let issues = s.validate(&v, "/body", 16).unwrap();
        assert_eq!(
            issues.iter().map(|e| e.code).collect::<Vec<_>>(),
            [
                "required",
                "uniqueItems",
                "minimum",
                "minimum",
                "format",
                "additionalProperties"
            ]
        );
        assert!(!format!("{issues:?}").contains("private_marker"));
        assert_eq!(s.validate(&v, "/body", 1).unwrap().len(), 1);
        assert!(
            s.validate(&json!({"ids":[1,2],"name":"a","joined":null}), "", 1)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn alternatives_and_references_are_closed() {
        let s=Schema::compile(&json!({"oneOf":[{"type":"string","pattern":"^[a-z]+$"},{"type":"integer","minimum":10}]})).unwrap();
        assert!(s.validate(&json!(10), "", 1).unwrap().is_empty());
        assert!(!s.validate(&json!("ABC"), "", 1).unwrap().is_empty());
        for spec in [
            json!({"$ref":"https://example.invalid"}),
            json!({"$defs":{"a":{"$ref":"#/$defs/a"}}}),
            json!({"pattern":"(?=unsafe)"}),
            json!({"unknown":true}),
        ] {
            assert!(Schema::compile(&spec).is_err())
        }
    }
}
