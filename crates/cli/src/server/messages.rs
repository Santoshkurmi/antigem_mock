use super::{
    State,
    auth::{Grant, Provider, random_id},
    native::{Error, Events, INVALID, Request, Result, UNSUPPORTED, plain},
    routes::{Reply, json_reply},
    scenario,
};
use hyper::http::request::Parts;
use mock_core::{
    dialects::{Block, BlockFault, Messages, Stop},
    input::Turn,
    rules::{Finish, ResponsePlan},
};
use serde_json::{Value, json};

const P: Provider = Provider::Anthropic;

pub fn handle(head: &Parts, body: &[u8], key: &Grant, state: &State) -> Reply {
    let gateway = head.uri.path().starts_with("/anthropic-gateway/");
    let count = head.uri.path().ends_with("/count_tokens");
    let route = if gateway {
        "/anthropic-gateway/v1/messages"
    } else {
        "/anthropic/v1/messages"
    };
    let req = Request {
        state,
        grant: key,
        provider: P,
        body,
        route,
    };
    serve(&req, head, gateway, count).unwrap_or_else(|e| e.reply(P))
}

fn text(value: &Value) -> Result<String> {
    if let Some(s) = value.as_str() {
        return Ok(s.into());
    }
    let parts = value.as_array().filter(|a| !a.is_empty()).ok_or(INVALID)?;
    parts
        .iter()
        .map(|part| {
            if part["type"] != "text" {
                return Err(UNSUPPORTED);
            }
            part["text"].as_str().ok_or(INVALID)
        })
        .collect::<Result<Vec<_>>>()
        .map(|words| words.join("\n"))
}

fn messages(body: &Value) -> Result<Vec<Value>> {
    let mut result = vec![];
    if let Some(system) = body.get("system") {
        result.push(json!({"role":"system","content":text(system)?}))
    }
    let mut client = std::collections::BTreeSet::new();
    let mut server = std::collections::BTreeSet::new();
    let list = body["messages"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or(INVALID)?;
    for message in list {
        let role = message["role"].as_str().ok_or(INVALID)?;
        if !matches!(role, "user" | "assistant") {
            return Err(INVALID);
        }
        let content = &message["content"];
        if content.is_string() {
            result.push(json!({"role":role,"content":content}));
            continue;
        }
        let mut current = vec![];
        for part in content
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 128)
            .ok_or(INVALID)?
        {
            if part["type"] == "text" {
                current.push(json!({"type":"text","text":part["text"].as_str().ok_or(INVALID)?}));
                continue;
            }
            if !current.is_empty() {
                result.push(json!({"role":role,"content":current}));
                current.clear();
            }
            match (role, part["type"].as_str()) {
                ("assistant", Some("thinking" | "redacted_thinking")) => continue,
                ("assistant", Some("tool_use" | "server_tool_use")) => {
                    let id = part["id"].as_str().ok_or(INVALID)?;
                    let ids = if part["type"] == "tool_use" {
                        &mut client
                    } else {
                        &mut server
                    };
                    if id.is_empty() || !ids.insert(id) || !part["input"].is_object() {
                        return Err(INVALID);
                    }
                    result.push(
                        json!({"role":"assistant","tool_calls":[{"type":"function","id":id,
                        "function":{"name":part["name"],"arguments":part["input"].to_string()}}]}),
                    )
                }
                ("user", Some("tool_result")) => {
                    let id = part["tool_use_id"].as_str().ok_or(INVALID)?;
                    if !client.remove(id) {
                        return Err(Error(400, "unknown_tool_result"));
                    }
                    let output = part
                        .get("content")
                        .map(text)
                        .transpose()?
                        .unwrap_or_default();
                    result.push(json!({"role":"tool","tool_call_id":id,"content":output,"is_error":part["is_error"]==true}))
                }
                ("assistant", Some("web_search_tool_result")) => {
                    let id = part["tool_use_id"].as_str().ok_or(INVALID)?;
                    if !server.remove(id) {
                        return Err(Error(400, "unknown_server_tool"));
                    }
                    result.push(json!({"role":"assistant","content":""}))
                }
                _ => return Err(UNSUPPORTED),
            }
        }
        if !current.is_empty() {
            result.push(json!({"role":role,"content":current}))
        }
    }
    Ok(result)
}

fn turn(req: &Request, count: bool) -> Result<Turn> {
    let body = req.parse()?;
    for field in body.as_object().ok_or(INVALID)?.keys() {
        if !matches!(
            field.as_str(),
            "model"
                | "max_tokens"
                | "messages"
                | "system"
                | "metadata"
                | "temperature"
                | "tools"
                | "stream"
                | "stop_sequences"
                | "output_config"
                | "tool_choice"
                | "thinking"
                | "cache_control"
        ) {
            return Err(UNSUPPORTED);
        }
    }
    if !count && !body["max_tokens"].is_u64() {
        return Err(Error(400, "max_tokens_required"));
    }
    if count && body["stream"] == true {
        return Err(INVALID);
    }
    let mut projection = json!({"model":body["model"],"messages":messages(&body)?});
    for name in ["temperature", "max_tokens", "metadata", "stream"] {
        if let Some(value) = body.get(name) {
            projection[name] = value.clone()
        }
    }
    if body["temperature"].as_f64().is_some_and(|v| v > 1.0) {
        return Err(INVALID);
    }
    if let Some(tools) = body.get("tools") {
        let mut offers = vec![];
        for t in tools.as_array().ok_or(INVALID)? {
            if t["type"]
                .as_str()
                .is_some_and(|v| matches!(v, "web_search_20250305" | "web_search_20260209"))
                && t["name"] == "web_search"
            {
                continue;
            }
            if !t["input_schema"].is_object() {
                return Err(INVALID);
            }
            offers.push(json!({"type":"function","function":{"name":t["name"],"parameters":t["input_schema"]}}))
        }
        projection["tools"] = offers.into()
    }
    req.normalize(body, projection)
}

fn serve(req: &Request, head: &Parts, gateway: bool, count: bool) -> Result<Reply> {
    if head.headers.contains_key("anthropic-beta") || head.uri.query().is_some() {
        return Err(Error(400, "unsupported_beta"));
    }
    let mut versions = head.headers.get_all("anthropic-version").iter();
    let version = versions
        .next()
        .map(|h| h.to_str().map_err(|_| INVALID))
        .transpose()?;
    if gateway && !head.headers.contains_key("authorization") {
        return Err(Error(401, "gateway_bearer_required"));
    }
    if versions.next().is_some()
        || !(matches!(version, Some("2026-10-21" | "2023-06-01")) || gateway && version.is_none())
    {
        return Err(Error(400, "unsupported_version"));
    }
    let turn = turn(req, count)?;
    let mut echoes = vec![];
    for message in turn.native["messages"].as_array().ok_or(INVALID)? {
        if let Some(parts) = message["content"].as_array() {
            for (slot, block) in parts.iter().enumerate() {
                match block["type"].as_str() {
                    Some("thinking") => echoes.push((slot, block, "signature")),
                    Some("redacted_thinking") => echoes.push((slot, block, "data")),
                    _ => {}
                }
            }
        }
    }
    req.check_echoes(&turn.model, echoes, !count)?;
    if count {
        let preview = scenario::choose_for("anthropic", &turn, req.grant, req.state, false);
        let fixed = preview.and_then(|d| {
            d.wire.anthropic.and_then(|a| a.input_tokens).or({
                if let Some(ResponsePlan::Message { usage: Some(u), .. }) = d.plan {
                    Some(u.input)
                } else {
                    None
                }
            })
        });
        return Ok(json_reply(
            200,
            json!({"input_tokens":fixed.unwrap_or(req.body.len().div_ceil(4) as u32)}),
        ));
    }
    let mut result = match req.plan(&turn, "anthropic") {
        Ok(a) => a,
        Err(reply) => return Ok(*reply),
    };
    if let Some(program) = result.generator.take() {
        return Ok(super::large::serve(
            req.state,
            req.grant,
            program,
            &turn,
            result.observation,
            super::large::Format::Messages,
        ));
    }
    let thinking = &turn.native["thinking"];
    if !thinking.is_null()
        && !matches!(
            thinking["type"].as_str(),
            Some("enabled" | "disabled" | "adaptive")
        )
    {
        return Err(INVALID);
    }
    let spec = super::reasoning::configure(
        req,
        &turn,
        &mut result,
        thinking,
        &thinking["budget_tokens"],
    )?;
    let options = result.wire.anthropic.take().unwrap_or_default();
    let mut blocks = vec![];
    if !result.parts.is_empty() {
        blocks.push(json!({"type":"text","text":result.parts.concat()}))
    }
    use mock_core::dialects::Visibility;
    let only = spec
        .as_ref()
        .is_some_and(|v| v.visibility == Visibility::Only);

    let mut client = false;
    for block in options.additional_blocks.iter().filter(|_| !only) {
        match block {
            Block::ToolUse { name, .. } => {
                if !turn.tools.contains(name) {
                    return Err(Error(400, "tool_not_offered"));
                }
                client = true;
            }
            Block::ServerToolUse { .. }
                if !turn.native["tools"].as_array().is_some_and(|tools| {
                    tools.iter().any(|v| {
                        v["type"].as_str().is_some_and(|s| {
                            matches!(s, "web_search_20250305" | "web_search_20260209")
                        }) && v["name"] == "web_search"
                    })
                }) =>
            {
                return Err(Error(400, "hosted_tool_not_offered"));
            }
            _ => {}
        }
        blocks.push(json!(block))
    }
    let mut legacy = vec![];
    for block in &options.additional_blocks {
        if let Block::ToolUse { id, name, .. } = block {
            legacy.push((id.clone(), name.clone()))
        }
    }
    if !legacy.is_empty() && !only {
        req.pending(&turn, &mut result.observation, legacy);
    }
    for call in &result.calls {
        if !only {
            client = true;
            blocks.push(
                json!({"type":"tool_use","id":call.id,"name":call.name,"input":call.arguments}),
            )
        }
    }
    if let Some(s) = &spec
        && s.visibility != Visibility::Omitted
    {
        if s.position > blocks.len() {
            return Err(INVALID);
        }
        let masked = s.visibility == Visibility::Redacted;
        let mut block = if masked {
            json!({"type":"redacted_thinking"})
        } else {
            json!({"type":"thinking","thinking":s.summary})
        };
        req.protect(
            &turn,
            &mut result,
            &mut block,
            s.position,
            if masked { "data" } else { "signature" },
        )?;
        blocks.insert(s.position, block);
    }
    let stop = if matches!(
        result.wire.output.mode,
        mock_core::dialects::OutputMode::Refusal | mock_core::dialects::OutputMode::Filtered
    ) {
        blocks.clear();
        result.observation.calls_pending.clear();
        Stop::Refusal
    } else if only {
        Stop::MaxTokens
    } else {
        options.stop_reason.unwrap_or(if client {
            Stop::ToolUse
        } else if matches!(result.finish, Finish::Length) {
            Stop::MaxTokens
        } else {
            Stop::EndTurn
        })
    };
    let input = options
        .input_tokens
        .or(result.usage.map(|u| u.input))
        .unwrap_or(req.body.len().div_ceil(4) as u32);
    let output = result.usage.map(|u| u.output).unwrap_or(
        result
            .parts
            .iter()
            .map(String::len)
            .sum::<usize>()
            .div_ceil(4) as u32,
    );
    let mut usage = json!({"input_tokens":input,"output_tokens":output,
        "cache_read_input_tokens":options.cache_read,"cache_creation_input_tokens":options.cache_write});
    if let Some(s) = spec {
        usage["output_tokens_details"] = json!({"thinking_tokens":s.tokens})
    }
    let id = random_id("msg_").map_err(|_| Error(503, "entropy_unavailable"))?;
    let mut message = json!({"id":id,"model":turn.model,"role":"assistant","type":"message",
        "content":blocks,"stop_reason":stop,"stop_sequence":options.stop_sequence,"usage":usage});
    let overload =
        matches!(result.finish, Finish::Failed) || options.fault == Some(BlockFault::Overload);
    if !turn.stream {
        if overload {
            return Err(Error(529, "overloaded_error"));
        }
        return Ok(plain(result.observation, message, "completed", None));
    }
    let mut events = Events::new();
    message["content"] = json!([]);
    message["usage"]["output_tokens"] = 0.into();
    if !message["usage"]["output_tokens_details"].is_null() {
        message["usage"]["output_tokens_details"]["thinking_tokens"] = 0.into();
    }
    message["stop_reason"] = Value::Null;
    message["stop_sequence"] = Value::Null;
    if options.fault == Some(BlockFault::WrongOrder) {
        events.sse("content_block_stop", json!({"index":0}), false)
    }
    events.sse("message_start", json!({"message":message}), false);
    if options.ping {
        events.sse("ping", json!({}), false)
    }
    if options.fault == Some(BlockFault::FutureEvent) {
        events.sse("future_event", json!({}), false)
    }
    let mut outcome = "completed";
    for (i, block) in blocks.into_iter().enumerate() {
        let cut = matches!(result.finish, Finish::Interrupted) && i == 0;
        let exact = result
            .calls
            .iter()
            .find(|c| block["id"] == c.id)
            .map(|c| c.fragments.as_slice());
        if emit(&mut events, block, i, &result.parts, &options, cut, exact) {
            outcome = "interrupted";
            break;
        }
        if overload {
            events.sse(
                "error",
                json!({"error":{"type":"overloaded_error","message":"synthetic overload"}}),
                false,
            );
            outcome = "failed";
            break;
        }
    }
    if outcome == "completed" {
        events.sse("message_delta",json!({"delta":{"stop_reason":stop,"stop_sequence":options.stop_sequence},"usage":usage}),false);
        events.sse("message_stop", json!({}), false);
    }
    if matches!(
        options.fault,
        Some(BlockFault::DuplicateIndex | BlockFault::WrongOrder)
    ) {
        outcome = "faulted"
    }
    Ok(events.reply(result.observation, outcome, "text/event-stream", None))
}

/// Returns true only for an intentionally unterminated block.
fn emit(
    events: &mut Events,
    mut block: Value,
    i: usize,
    text: &[String],
    opts: &Messages,
    cut: bool,
    fragments: Option<&[String]>,
) -> bool {
    let mut deltas = vec![];
    let mut partial = false;
    if block["type"] == "thinking" {
        let thought = block["thinking"].take();
        let sig = block.as_object_mut().unwrap().remove("signature");
        block["thinking"] = "".into();
        block["signature"] = "".into();
        deltas.push(json!({"type":"thinking_delta","thinking":thought}));
        if !cut && let Some(signature) = sig {
            deltas.push(json!({"type":"signature_delta","signature":signature}));
        }
    } else if block["type"] == "text" {
        let value = block["text"].take();
        block["text"] = "".into();
        if i == 0 {
            for t in text {
                deltas.push(json!({"type":"text_delta","text":t}));
            }
        } else {
            deltas.push(json!({"type":"text_delta","text":value}))
        }
    } else if matches!(block["type"].as_str(), Some("tool_use" | "server_tool_use")) {
        let input = block["input"].take().to_string();
        block["input"] = json!({});
        partial = opts.fault == Some(BlockFault::PartialInput);
        if let Some(fragments) = fragments.filter(|_| !partial) {
            for f in fragments {
                deltas.push(json!({"type":"input_json_delta","partial_json":f}))
            }
        } else {
            deltas.push(json!({"type":"input_json_delta","partial_json":"{"}));
            if !partial {
                deltas.push(json!({"type":"input_json_delta","partial_json":&input[1..]}))
            }
        }
    }
    let start = json!({"index":i,"content_block":block});
    events.sse("content_block_start", start.clone(), false);
    if i == 0 && opts.fault == Some(BlockFault::DuplicateIndex) {
        events.sse("content_block_start", start, false)
    }
    for d in deltas {
        events.sse("content_block_delta", json!({"index":i,"delta":d}), false)
    }
    if cut || partial {
        return true;
    }
    events.sse("content_block_stop", json!({"index":i}), false);
    false
}
