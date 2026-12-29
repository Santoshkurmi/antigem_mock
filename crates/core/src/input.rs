//! Normalize without discarding provider-specific input. Only profile-approved
//! values can reach the retained inspector. A Turn is request-local.
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Strict,
    Explore,
}

#[derive(Clone, Copy, Default)]
pub struct Profile {
    pub images: bool,
    pub tools: bool,
    pub reasoning: bool,
    pub stream: bool,
    pub max_output: u32,
    pub temperature_milli: Option<u16>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub path: String,
}
type Check<T> = std::result::Result<T, Issue>;
fn issue(code: &'static str, path: impl Into<String>) -> Issue {
    Issue {
        code,
        path: path.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    Developer,
    User,
    Assistant,
    Tool,
}

#[derive(Clone)]
pub enum Part {
    Text(String),
    Image,
    Function,
}

#[derive(Clone)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
    pub result: Option<String>,
    pub result_name: Option<String>,
    pub failed: bool,
}

#[derive(Clone)]
pub struct Turn {
    pub native: Value,
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<String>,
    pub tool_schemas: std::collections::BTreeMap<String, Value>,
    pub prior: Option<String>,
    pub stream: bool,
    pub temperature: Option<f64>,
    pub max_output: u32,
    pub warnings: Vec<Issue>,
    pub extensions: usize,
}

fn unsupported(mode: Mode, warnings: &mut Vec<Issue>, path: impl Into<String>) -> Check<()> {
    let error = issue("unsupported_feature", path);
    if mode == Mode::Strict {
        return Err(error);
    }
    if warnings.len() < 16 {
        warnings.push(error)
    }
    Ok(())
}

fn content(
    value: &Value,
    base: &str,
    parts: &mut Vec<Part>,
    allow_image: bool,
    mode: Mode,
    warnings: &mut Vec<Issue>,
) -> Check<()> {
    if let Some(text) = value.as_str() {
        parts.push(Part::Text(text.to_owned()));
        return Ok(());
    }
    let items = value
        .as_array()
        .ok_or_else(|| issue("invalid_content", base))?;
    if items.len() > 64 {
        return Err(issue("parts_limit", base));
    }
    for (index, item) in items.iter().enumerate() {
        let path = format!("{base}/{index}");
        match item["type"].as_str() {
            Some("text") => {
                let text = item["text"]
                    .as_str()
                    .ok_or_else(|| issue("invalid_text", format!("{path}/text")))?;
                parts.push(Part::Text(text.to_owned()));
            }
            Some("image_url") => {
                if item["image_url"]["url"].as_str().is_none_or(str::is_empty) {
                    return Err(issue("invalid_image", format!("{path}/image_url")));
                }
                if !allow_image {
                    unsupported(mode, warnings, path)?
                }
                parts.push(Part::Image)
            }
            _ => return Err(issue("invalid_part", format!("{path}/type"))),
        }
    }
    Ok(())
}

fn function_name(entry: &Value, path: &str) -> Check<String> {
    if entry["type"] != "function" {
        return Err(issue("invalid_tool_type", format!("{path}/type")));
    }
    entry["function"]["name"]
        .as_str()
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 64
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        })
        .map(str::to_owned)
        .ok_or_else(|| issue("invalid_tool_name", format!("{path}/function/name")))
}

fn messages(
    native: &Value,
    profile: Profile,
    mode: Mode,
    warnings: &mut Vec<Issue>,
) -> Check<Vec<Message>> {
    let items = native["messages"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 1024)
        .ok_or_else(|| issue("invalid_messages", "/messages"))?;
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let path = format!("/messages/{index}");
        let role = match item["role"].as_str() {
            Some("user") => Role::User,
            Some("assistant") => Role::Assistant,
            Some("developer") => Role::Developer,
            Some("system") => Role::System,
            Some("tool") => Role::Tool,
            _ => return Err(issue("invalid_role", format!("{path}/role"))),
        };
        let mut parts = vec![];
        if role == Role::Tool && item["content"].is_array() {
            for p in item["content"]
                .as_array()
                .ok_or_else(|| issue("invalid_result", &path))?
            {
                match p["type"].as_str() {
                    Some("text" | "input_text") if p["text"].is_string() => {
                        parts.push(Part::Text(p["text"].as_str().unwrap().to_owned()))
                    }
                    Some("file" | "input_file" | "input_image")
                        if p["file_id"].is_string() || p["file"]["file_id"].is_string() =>
                    {
                        parts.push(Part::Image)
                    }
                    _ => return Err(issue("invalid_result", &path)),
                }
            }
        } else if !item["content"].is_null() {
            content(
                &item["content"],
                &format!("{path}/content"),
                &mut parts,
                profile.images && role == Role::User,
                mode,
                warnings,
            )?;
        }
        if let Some(calls) = item.get("tool_calls") {
            let call_path = format!("{path}/tool_calls");
            let calls = calls
                .as_array()
                .filter(|list| role == Role::Assistant && !list.is_empty() && list.len() <= 128)
                .ok_or_else(|| issue("invalid_calls", &call_path))?;
            if !profile.tools {
                unsupported(mode, warnings, &call_path)?
            }
            for (i, call) in calls.iter().enumerate() {
                function_name(call, &format!("{call_path}/{i}"))?;
                if call["id"].as_str().is_none_or(str::is_empty)
                    || !call["function"]["arguments"].is_string()
                {
                    return Err(issue("invalid_call", format!("{call_path}/{i}")));
                }
                parts.push(Part::Function)
            }
        }
        if parts.is_empty() && item["content"].is_null() {
            return Err(issue("missing_content", format!("{path}/content")));
        }
        let result = if role == Role::Tool {
            if !profile.tools {
                unsupported(mode, warnings, &path)?
            }
            Some(
                item["tool_call_id"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| issue("missing_call_id", format!("{path}/tool_call_id")))?
                    .to_owned(),
            )
        } else {
            None
        };
        out.push(Message {
            role,
            parts,
            result,
            result_name: item.get("name").and_then(Value::as_str).map(str::to_owned),
            failed: item["is_error"] == true,
        })
    }
    Ok(out)
}

impl Turn {
    pub fn chat(native: Value, profile: Profile, mode: Mode) -> Check<Self> {
        let object = native
            .as_object()
            .ok_or_else(|| issue("expected_object", ""))?;
        let model = native["model"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or_else(|| issue("invalid_model", "/model"))?
            .to_owned();
        let mut warnings = vec![];
        let messages = messages(&native, profile, mode, &mut warnings)?;
        let stream = match native.get("stream") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            _ => return Err(issue("invalid_stream", "/stream")),
        };
        if stream && !profile.stream {
            unsupported(mode, &mut warnings, "/stream")?
        }
        if let Some(options) = native.get("stream_options").filter(|v| !v.is_null())
            && (!stream
                || !options.is_object()
                || options
                    .get("include_usage")
                    .is_some_and(|v| !v.is_boolean()))
        {
            return Err(issue("invalid_stream_options", "/stream_options"));
        }
        let temperature = match native.get("temperature") {
            None => profile.temperature_milli.map(|n| f64::from(n) / 1000.0),
            Some(Value::Null) => None,
            Some(v) => Some(
                v.as_f64()
                    .filter(|t| (0.0..=2.0).contains(t))
                    .ok_or_else(|| issue("invalid_temperature", "/temperature"))?,
            ),
        };
        let mut cap = None;
        for field in ["max_tokens", "max_completion_tokens"] {
            if let Some(v) = native.get(field).filter(|x| !x.is_null()) {
                let n = v
                    .as_u64()
                    .filter(|v| *v > 0 && *v <= u64::from(profile.max_output))
                    .ok_or_else(|| issue("invalid_limit", format!("/{field}")))?;
                if cap.replace(n as u32).is_some() {
                    return Err(issue("conflicting_limits", format!("/{field}")));
                }
            }
        }
        let mut tools = vec![];
        let mut tool_schemas = std::collections::BTreeMap::new();
        if let Some(t) = native.get("tools").filter(|v| !v.is_null()) {
            let mut names = BTreeSet::new();
            let list = t
                .as_array()
                .filter(|v| v.len() <= 128)
                .ok_or_else(|| issue("invalid_tools", "/tools"))?;
            if !list.is_empty() && !profile.tools {
                unsupported(mode, &mut warnings, "/tools")?
            }
            for (i, entry) in list.iter().enumerate() {
                let name = function_name(entry, &format!("/tools/{i}"))?;
                if !names.insert(name.clone()) {
                    return Err(issue("duplicate_tool", format!("/tools/{i}")));
                }
                if entry["function"]
                    .get("parameters")
                    .is_some_and(|v| !v.is_object())
                {
                    return Err(issue(
                        "invalid_tool_schema",
                        format!("/tools/{i}/function/parameters"),
                    ));
                }
                tool_schemas.insert(
                    name.clone(),
                    entry["function"]
                        .get("parameters")
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                );
                tools.push(name)
            }
        }
        let prior = match native.get("previous_response_id") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let name = v
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| issue("invalid_prior", "/previous_response_id"))?;
                unsupported(mode, &mut warnings, "/previous_response_id")?;
                Some(name.to_owned())
            }
        };
        if let Some(v) = native.get("reasoning_effort").filter(|v| !v.is_null()) {
            if !matches!(
                v.as_str(),
                Some("none" | "minimal" | "low" | "medium" | "high" | "xhigh")
            ) {
                return Err(issue("invalid_effort", "/reasoning_effort"));
            }
            if !profile.reasoning {
                unsupported(mode, &mut warnings, "/reasoning_effort")?
            }
        }
        if native
            .get("metadata")
            .is_some_and(|v| !v.is_null() && !v.is_object())
        {
            return Err(issue("invalid_metadata", "/metadata"));
        }
        let extensions = object
            .keys()
            .filter(|k| {
                !matches!(
                    k.as_str(),
                    "model"
                        | "messages"
                        | "stream"
                        | "stream_options"
                        | "temperature"
                        | "max_tokens"
                        | "max_completion_tokens"
                        | "tools"
                        | "metadata"
                        | "response_format"
                        | "logprobs"
                        | "n"
                        | "tool_choice"
                        | "parallel_tool_calls"
                        | "previous_response_id"
                        | "reasoning_effort"
                )
            })
            .count();
        if extensions > 0 {
            unsupported(mode, &mut warnings, "")?
        }
        Ok(Self {
            native,
            model,
            messages,
            tools,
            tool_schemas,
            prior,
            stream,
            temperature,
            max_output: cap.unwrap_or(profile.max_output),
            warnings,
            extensions,
        })
    }
    pub fn result_status(&self) -> Option<&'static str> {
        let mut found = false;
        for msg in self
            .messages
            .iter()
            .rev()
            .take_while(|m| m.role == Role::Tool)
        {
            found = true;
            if msg.failed {
                return Some("error");
            }
        }
        found.then_some("ok")
    }
    pub fn last_user_text(&self) -> Option<String> {
        self.messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .map(|m| {
                m.parts
                    .iter()
                    .filter_map(|p| match p {
                        Part::Text(v) => Some(v.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
    }
    /// A positive allowlist. Never copy arbitrary map keys or user strings here.
    pub fn metadata(&self) -> Value {
        let source = |key: &str| match self.native.get(key) {
            None => "default",
            Some(Value::Null) => "null",
            Some(Value::String(v)) if v.is_empty() => "empty",
            Some(Value::Array(v)) if v.is_empty() => "empty",
            Some(Value::Object(v)) if v.is_empty() => "empty",
            _ => "explicit",
        };
        let messages=self.messages.iter().take(32).map(|m|{
            let mut bytes=0;
            let mut images=0;
            let mut calls=0;
            for p in &m.parts{
                match p{Part::Text(t)=>bytes+=t.len(),Part::Image=>images+=1,Part::Function=>calls+=1}
            }
            json!({"role":m.role,"text_bytes":bytes,"images":images,"calls":calls,"part_count":m.parts.len(),"tool_result":m.result.is_some()})
        }).collect::<Vec<_>>();
        json!({"messages":messages,"message_count":self.messages.len(),"tools":self.tools.len(),
            "stream":self.stream,"extensions":self.extensions,"prior":self.prior.is_some(),
            "temperature":self.temperature,"max_output":self.max_output,"warnings":self.warnings,
            "source":{"stream":source("stream"),"temperature":source("temperature"),"metadata":source("metadata"),
            "max_tokens":source("max_tokens"),"max_completion_tokens":source("max_completion_tokens"),
            "tools":source("tools"),"previous_response_id":source("previous_response_id")}})
    }
}
