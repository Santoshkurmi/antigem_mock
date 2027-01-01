use super::*;
use std::fmt::Write;

fn ts(s: &Value) -> String {
    if let Some(values) = s["enum"].as_array()
        && !values.is_empty()
    {
        return values
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(v) = s.get("const") {
        return v.to_string();
    }
    if let Some(kinds) = s["type"].as_array()
        && !kinds.is_empty()
    {
        return kinds
            .iter()
            .map(|v| {
                let mut schema = s.clone();
                schema["type"] = v.clone();
                ts(&schema)
            })
            .collect::<Vec<_>>()
            .join(" | ");
    }
    match s["type"].as_str() {
        Some("array") => format!("ReadonlyArray<{}>", ts(&s["items"])),
        Some("object") => {
            let mut body = String::from("{ ");
            for (k, v) in props(&s["properties"]) {
                let optional = if s["required"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == k))
                {
                    ""
                } else {
                    "?"
                };
                write!(body, "readonly {}{optional}: {}, ", json!(k), ts(v)).unwrap();
            }
            if body == "{ " {
                return "Record<string, unknown>".into();
            }
            body.push('}');
            body
        }
        Some("boolean") => "boolean".into(),
        Some("integer" | "number") => "number".into(),
        Some("string") => "string".into(),
        Some("null") => "null".into(),
        _ => "unknown".into(),
    }
}
fn props(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flatten()
}

pub(super) fn emit(public: &Value) -> String {
    let mut text = String::from(
        "// Generated shapes. Runtime constraints are in the contract.\nexport interface Operations {\n",
    );
    for (k, v) in props(&public["operations"]) {
        let input = if v["input"].is_null() {
            "undefined".to_owned()
        } else {
            ts(&v["input"])
        };
        let mut params = String::new();
        for p in v["parameters"].as_array().into_iter().flatten() {
            let key = format!(
                "{}.{}",
                p["in"].as_str().unwrap(),
                p["name"].as_str().unwrap()
            );
            let optional = if p["required"] == true { "" } else { "?" };
            write!(params, "{}{}: {}, ", json!(key), optional, ts(&p["schema"])).unwrap();
        }
        writeln!(text,"  {}: {{ method: {}, path: {}, parameters: {{ {params} }}, input: {input}, output: {}, status: {} }}",json!(k),v["method"],v["path"],ts(&v["output"]),v["status"]).unwrap();
    }
    text.push_str("}\nexport type Operation = keyof Operations\nexport type RequestFor<K extends Operation> = Pick<Operations[K], 'parameters' | 'input'>\nexport type ResultFor<K extends Operation> = Pick<Operations[K], 'status' | 'output'>\n");
    text
}
