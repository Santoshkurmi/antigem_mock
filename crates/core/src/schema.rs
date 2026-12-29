//! A small, explicit argument-schema subset. Unsupported assertions fail closed.
use serde_json::Value;

pub fn matches(s: &Value, value: &Value) -> bool {
    let Some(map) = s.as_object() else {
        return false;
    };
    if map.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type"
                | "enum"
                | "properties"
                | "required"
                | "items"
                | "description"
                | "title"
                | "additionalProperties"
        )
    }) {
        return false;
    }
    if let Some(items) = s.get("enum")
        && items.as_array().is_none_or(|a| !a.contains(value))
    {
        return false;
    }
    if let Some(t) = s.get("type") {
        let correct = match t.as_str() {
            Some("object" | "OBJECT") => value.is_object(),
            Some("array" | "ARRAY") => value.is_array(),
            Some("integer" | "INTEGER") => value.is_i64() || value.is_u64(),
            Some("number" | "NUMBER") => value.is_number(),
            Some("boolean" | "BOOLEAN") => value.is_boolean(),
            Some("string" | "STRING") => value.is_string(),
            Some("null" | "NULL") => value.is_null(),
            _ => false,
        };
        if !correct {
            return false;
        }
    }
    if let Some(o) = value.as_object() {
        if let Some(required) = s.get("required")
            && required.as_array().is_none_or(|a| {
                a.iter()
                    .any(|k| k.as_str().is_none_or(|n| !o.contains_key(n)))
            })
        {
            return false;
        }
        for (key, v) in o {
            if let Some(sub) = s["properties"].get(key) {
                if !matches(sub, v) {
                    return false;
                }
            } else if s.get("additionalProperties").is_some_and(|x| x != true) {
                return false;
            }
        }
    }
    if let Some(a) = value.as_array()
        && let Some(items) = s.get("items")
    {
        return a.iter().all(|v| matches(items, v));
    }
    true
}
