use super::*;
use crate::{Format, decode};

const MASK: &str = "[REVIEW]";
pub fn sensitive(text: &str) -> bool {
    let s = text.to_ascii_lowercase();
    let value = s.trim_start();
    [
        "mock-owner-",
        "mock-test-",
        "bw9jay10zxn0lwfw",
        "mock-viewer-",
        "mock-mcp-",
        "mock-decision-",
        "bearer ",
        "authorization:",
        "private_marker",
        "secret_sentinel",
        "private key",
        "api_key",
        "api-key:",
        "password=",
        "x-goog-api-key",
        "access_token",
        "refresh_token",
        "file://",
        "https://",
        "http://",
        "/home/",
        "/users/",
        "../",
        "..\\",
        "[review]",
        "data:application/",
        "${",
        "<script",
        "\0",
    ]
    .iter()
    .any(|k| s.contains(k))
        || s.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .any(|w| {
                w.starts_with("sk-")
                    || w.starts_with("ghp_")
                    || w.starts_with("akia")
                    || w.starts_with("aiza")
                    || w.len() > 96
            })
        || value.starts_with("#!")
        || value.starts_with('/')
        || s.as_bytes().get(1) == Some(&b':')
        || s.split_whitespace()
            .any(|w| w.contains('@') && w.contains('.'))
}
fn clean(value: &str, path: &str, issues: &mut Vec<String>) -> String {
    if sensitive(value) {
        issues.push(path.to_string());
        return MASK.into();
    }
    value.into()
}

/// Extract only ordinary user text, never tool results, metadata or headers.
pub fn prompt(req: &Value) -> Option<String> {
    if let Some(s) = req["input"].as_str() {
        return Some(s.into());
    }
    for key in ["messages", "contents", "input"] {
        let Some(list) = req[key].as_array() else {
            continue;
        };
        let last = list.last()?;
        if !matches!(last["role"].as_str(), None | Some("user")) {
            return None;
        }
        if let Some(text) = last["content"].as_str() {
            return Some(text.into());
        }
        let parts = last["parts"]
            .as_array()
            .or_else(|| last["content"].as_array())?;
        if !parts.iter().all(|v| v["text"].is_string()) {
            return None;
        }
        return Some(
            parts
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    None
}
fn content(value: &Value) -> Vec<String> {
    let mut out = vec![];
    for v in [
        &value["choices"][0]["message"]["content"],
        &value["choices"][0]["delta"]["content"],
        &value["text"],
        &value["delta"]["text"],
    ] {
        if let Some(text) = v.as_str() {
            out.push(text.to_owned())
        }
    }
    if value["type"] == "response.output_text.delta"
        && let Some(delta) = value["delta"].as_str()
    {
        out.push(delta.into())
    }
    for part in value["content"].as_array().into_iter().flatten().chain(
        value["candidates"][0]["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten(),
    ) {
        if part["thought"] != true
            && let Some(text) = part["text"].as_str()
        {
            out.push(text.into())
        }
    }
    for item in value["output"].as_array().into_iter().flatten() {
        if item["type"] == "message" {
            for part in item["content"].as_array().into_iter().flatten() {
                if let Some(text) = part["text"].as_str() {
                    out.push(text.into())
                }
            }
        }
    }
    out
}
pub fn wire(bytes: &[u8], status: u16) -> Result<Vec<String>> {
    if bytes.len() > 65536 {
        return Err(LIMIT);
    }
    if status >= 400 {
        return Ok(vec![]);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let mut parts = vec![];
    if text.starts_with(['{', '[']) {
        let value = decode(bytes, Format::Json)?;
        if let Some(records) = value.as_array() {
            for v in records {
                parts.extend(content(v))
            }
        } else {
            parts = content(&value)
        }
    } else {
        for line in text.lines().filter_map(|l| l.strip_prefix("data: ")) {
            if line != "[DONE]" {
                parts.extend(content(&decode(line.as_bytes(), Format::Json)?))
            }
        }
    }
    parts.retain(|t| !t.is_empty());
    if parts.is_empty() {
        return Err(Diagnostic("unsupported_record_content"));
    }
    Ok(parts)
}

pub fn review(raw: &Value) -> Result<Review> {
    let mut removed = vec![];
    let mut issues = vec![];
    let id = raw["id"].as_str().unwrap_or("recorded");
    let attribution = raw["attribution"].as_str().unwrap_or("unattributed");
    if !name(id) || !name(attribution) || sensitive(id) || sensitive(attribution) {
        return Err(BAD);
    }
    let items = match raw["schema"].as_str() {
        Some("antigem.recording/v0") => raw["requests"].as_array(),
        Some(RECORDING) => raw["turns"].as_array(),
        _ => return Err(Diagnostic("recording_version")),
    }
    .ok_or(BAD)?;
    if items.is_empty() || items.len() > 128 {
        return Err(LIMIT);
    }
    for key in raw.as_object().ok_or(BAD)?.keys() {
        if ![
            "id",
            "attribution",
            "schema",
            "turns",
            "artifacts",
            "requests",
        ]
        .contains(&key.as_str())
        {
            removed.push("/other".to_owned())
        }
    }
    let mut links = BTreeMap::new();
    let mut turns = vec![];
    for (i, row) in items.iter().enumerate() {
        let root = format!("/turns/{i}");
        if ["id", "provider", "prompt", "model"]
            .iter()
            .any(|k| row.get(k).is_some_and(|v| !v.is_string()))
            || row
                .get("previous")
                .is_some_and(|v| !v.is_null() && !v.is_string())
            || row.get("elapsed_ms").is_some_and(|v| !v.is_u64())
        {
            return Err(BAD);
        }
        for key in row.as_object().ok_or(BAD)?.keys() {
            let field = match key.as_str() {
                "headers" | "query" | "body" | "file" | "derived" | "metadata" | "cookie"
                | "authorization" | "credentials" | "url" => key.as_str(),
                "request" | "response" => "native_except_text",
                "id" | "previous" | "provider" | "model" | "prompt" | "parts" | "status"
                | "elapsed_ms" | "files" | "expected" => continue,
                _ => "other",
            };
            removed.push(format!("{root}/{field}"))
        }
        let previous = row["previous"]
            .as_str()
            .or_else(|| row["request"]["previous_response_id"].as_str())
            .map(|k| links.get(k).cloned().ok_or(Diagnostic("broken_id_link")))
            .transpose()?;
        let normalized = format!("turn_{}", i + 1);
        for key in [row["id"].as_str(), row["response"]["id"].as_str()]
            .into_iter()
            .flatten()
        {
            if key.is_empty()
                || key.len() > 128
                || links
                    .insert(key.to_string(), normalized.clone())
                    .is_some_and(|old| old != normalized)
            {
                return Err(Diagnostic("broken_id_link"));
            }
        }
        let prompt = row["prompt"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| prompt(&row["request"]))
            .ok_or(BAD)?;
        let prompt = clean(&prompt, &format!("{root}/prompt"), &mut issues);
        let model = row["model"]
            .as_str()
            .or_else(|| row["request"]["model"].as_str())
            .ok_or(BAD)?;
        if !name(&model.replace('.', "x")) || sensitive(model) {
            return Err(BAD);
        }
        let status = if let Some(raw) = row.get("status") {
            u16::try_from(raw.as_u64().ok_or(BAD)?).map_err(|_| BAD)?
        } else {
            200
        };
        let mut parts: Vec<String> = if let Some(v) = row.get("parts") {
            serde_json::from_value(v.clone()).map_err(|_| BAD)?
        } else if let Some(v) = row["response"].as_str() {
            vec![v.to_owned()]
        } else {
            content(&row["response"])
        };
        if status == 200 && parts.is_empty() {
            return Err(Diagnostic("unsupported_record_content"));
        }
        if status >= 400 && !parts.is_empty() {
            parts.clear();
            removed.push(format!("{root}/error_body"))
        }
        if sensitive(&parts.concat()) || parts.iter().any(|s| sensitive(s)) {
            issues.push(format!("{root}/parts"));
            parts = vec![MASK.into()]
        }
        let expected = if let Some(v) = row.get("expected") {
            let mut e: Expect = serde_json::from_value(v.clone()).map_err(|_| BAD)?;
            e.text = clean(&e.text, &format!("{root}/expected/text"), &mut issues);
            e
        } else {
            Expect {
                status,
                text: parts.concat(),
            }
        };
        let files = if let Some(v) = row.get("files") {
            serde_json::from_value::<Vec<String>>(v.clone()).map_err(|_| BAD)?
        } else {
            vec![]
        };
        for k in &files {
            validate_file(&Artifact {
                name: k.clone(),
                kind: "text".into(),
                content: String::new(),
            })?;
        }
        let provider = row["provider"].as_str().unwrap_or("openai");
        if !matches!(provider, "openai" | "anthropic" | "gemini") {
            return Err(BAD);
        }
        turns.push(Exchange {
            id: normalized,
            previous,
            provider: provider.into(),
            model: model.into(),
            prompt,
            parts,
            status,
            elapsed_ms: row["elapsed_ms"].as_u64().unwrap_or(0),
            expected,
            files,
        });
    }
    let mut artifacts: Vec<Artifact> =
        serde_json::from_value(raw.get("artifacts").cloned().unwrap_or_else(|| json!([])))
            .map_err(|_| BAD)?;
    for (i, f) in artifacts.iter_mut().enumerate() {
        match validate_file(f) {
            Err(UNSAFE) => {
                f.content = MASK.into();
                issues.push(format!("/artifacts/{i}/content"))
            }
            other => other?,
        }
    }
    let recording = Recording {
        schema: RECORDING.into(),
        id: id.into(),
        attribution: attribution.into(),
        turns,
        artifacts,
    };
    let exportable = issues.is_empty();
    if exportable {
        recording.clone().seal()?;
    }
    Ok(Review {
        recording,
        removed,
        unresolved: issues,
        exportable,
    })
}
