use super::{
    Duration, Error, INVALID, Instant, NOT_FOUND, Reply, Request, Result, UNSUPPORTED, Value, json,
    new_id,
};
use crate::server::native::{Commit, Events, plain};
use hyper::{body::Bytes, http::request::Parts};
use mock_core::rules::Finish;

fn steps(input: &Value) -> Result<Vec<Value>> {
    let entries = match input {
        Value::String(text) => vec![json!({"type":"text","text":text})],
        Value::Array(items) if !items.is_empty() => items.clone(),
        Value::Object(_) => vec![input.clone()],
        _ => return Err(INVALID),
    };
    let mut out = vec![];
    for item in entries {
        match item["type"].as_str() {
            Some("text") if item["text"].is_string() => {
                out.push(json!({"role":"user","content":item["text"]}))
            }
            Some(kind @ ("user_input" | "model_output" | "system_input")) => {
                let role = match kind {
                    "model_output" => "assistant",
                    "system_input" => "system",
                    _ => "user",
                };
                let parts = item["content"]
                    .as_array()
                    .ok_or(INVALID)?
                    .iter()
                    .map(|v| {
                        if v["type"] != "text" {
                            return Err(UNSUPPORTED);
                        }
                        Ok(json!({"type":"text","text":v["text"].as_str().ok_or(INVALID)?}))
                    })
                    .collect::<Result<Vec<_>>>()?;
                out.push(json!({"role":role,"content":parts}))
            }
            Some("function_result")=>{
                out.push(json!({"role":"tool","tool_call_id":item["call_id"],"name":item["name"],"is_error":item["is_error"]==true,"content":item["result"].to_string()}))
            }
            Some("thought") if item["signature"].is_string() => {}
            _ => return Err(UNSUPPORTED),
        }
    }
    Ok(out)
}

fn event(events: &mut Events, kind: &str, mut value: Value) {
    value["event_type"] = kind.into();
    use mock_core::schedule::Kind;
    let label = match kind {
        "interaction.created" => Kind::Start,
        "step.delta" => Kind::Text,
        "interaction.completed" => Kind::End,
        "step.start" if value["step"]["type"] == "thought" => Kind::Thought,
        "step.start" if value["step"]["type"] == "function_call" => Kind::Arguments,
        _ => Kind::Other,
    };
    events.named(
        label,
        Bytes::from(format!("event: {kind}\ndata: {value}\n\n")),
    )
}

pub(super) fn serve(req: &Request, head: &Parts) -> Result<Reply> {
    let started = Instant::now();
    let deadline = head
        .headers
        .get("x-mock-deadline-ms")
        .map(|v| {
            v.to_str()
                .ok()
                .and_then(|n| n.parse::<u64>().ok())
                .filter(|n| *n <= 60000)
                .ok_or(INVALID)
        })
        .transpose()?
        .unwrap_or(30000);
    let deadline = started + Duration::from_millis(deadline);
    let input = req.parse()?;
    for key in input.as_object().ok_or(INVALID)?.keys() {
        if !matches!(
            key.as_str(),
            "model"
                | "input"
                | "stream"
                | "system_instruction"
                | "generation_config"
                | "store"
                | "previous_interaction_id"
                | "response_format"
                | "tools"
        ) {
            return Err(UNSUPPORTED);
        }
    }
    let store = input
        .get("store")
        .map(|v| v.as_bool().ok_or(INVALID))
        .transpose()?
        .unwrap_or(false);
    if store && req.state.google.lock().unwrap().ttl.is_zero() {
        return Err(UNSUPPORTED);
    }
    let prior = input
        .get("previous_interaction_id")
        .filter(|v| !v.is_null())
        .map(|p| p.as_str().ok_or(INVALID))
        .transpose()?
        .map(str::to_string);
    let mut history = vec![];
    if let Some(id) = prior.as_deref() {
        let saved = req.state.google.lock().unwrap().get(
            &format!("interactions/{id}"),
            req.grant.id,
            false,
        )?;
        if saved["public"]["model"] != input["model"] {
            return Err(NOT_FOUND);
        }
        if !saved["session"].is_null() {
            req.grant
                .lease
                .inherit(serde_json::from_value(saved["session"].clone()).map_err(|_| INVALID)?)
        }
        history = saved["context"].as_array().ok_or(INVALID)?.clone();
    }
    history.extend(steps(&input["input"])?);
    if history.len() > 512
        || serde_json::to_vec(&history).map_err(|_| INVALID)?.len() > mock_core::MAX_INPUT
    {
        return Err(Error(413, "context_limit"));
    }
    let mut projected = history.clone();
    if let Some(system) = input.get("system_instruction") {
        projected.insert(
            0,
            json!({"role":"system","content":system.as_str().ok_or(INVALID)?}),
        )
    }
    let cfg = &input["generation_config"];
    let mut request = json!({"model":input["model"],"messages":projected,"stream":input["stream"]});
    for (from, to) in [
        ("max_output_tokens", "max_tokens"),
        ("temperature", "temperature"),
    ] {
        if let Some(v) = cfg.get(from) {
            request[to] = v.clone()
        }
    }
    if let Some(tools) = input.get("tools") {
        let mut list = vec![];
        for tool in tools.as_array().ok_or(INVALID)? {
            if tool["type"] != "function" {
                return Err(UNSUPPORTED);
            }
            list.push(json!({"type":"function","function":tool}))
        }
        request["tools"] = list.into()
    }
    let mut turn = req.normalize(input, request)?;
    turn.prior = prior.clone();
    if Instant::now() >= deadline {
        return Err(Error(504, "deadline_exceeded"));
    }
    if let Some(items) = turn.native["input"].as_array() {
        req.check_echoes(
            &turn.model,
            items
                .iter()
                .enumerate()
                .filter(|(_, p)| p["type"] == "thought")
                .map(|(i, p)| (i, p, "signature"))
                .collect(),
            true,
        )?;
    } else if turn.native["input"]["type"] == "thought" {
        req.check_echoes(
            &turn.model,
            vec![(0, &turn.native["input"], "signature")],
            true,
        )?;
    }
    let mut result = match req.plan(&turn, "gemini") {
        Ok(a) => a,
        Err(r) => return Ok(*r),
    };
    use mock_core::dialects::Visibility;
    if result.generator.is_some() {
        return Err(UNSUPPORTED);
    }
    let cfg = &turn.native["generation_config"]["thinking_config"];
    let spec =
        crate::server::reasoning::configure(req, &turn, &mut result, cfg, &cfg["thinking_budget"])?;
    let mut options = result.wire.gemini.take().unwrap_or_default();
    if matches!(
        result.wire.output.mode,
        mock_core::dialects::OutputMode::Refusal | mock_core::dialects::OutputMode::Filtered
    ) {
        options.blocked = true;
    }
    let mut steps = vec![];
    let id = new_id("int_")?;
    let status = if options.blocked {
        "failed"
    } else if options.function.is_some() || !result.calls.is_empty() {
        "requires_action"
    } else {
        match result.finish {
            Finish::Length => "incomplete",
            Finish::Stop => "completed",
            Finish::Interrupted => "interrupted",
            Finish::Failed => "failed",
        }
    };
    if status != "failed" {
        let summary = match &spec {
            Some(s) if s.visibility == Visibility::Omitted => None,
            Some(s) if s.visibility == Visibility::Redacted => return Err(UNSUPPORTED),
            Some(s) => Some(&s.summary),
            None => options.summary.as_ref(),
        };
        if let Some(summary) = summary {
            let mut step = json!({"type":"thought","summary":[{"type":"text","text":summary}]});
            req.protect(&turn, &mut result, &mut step, 0, "signature")?;
            steps.push(step)
        }
        for c in &result.calls {
            steps.push(
                json!({"type":"function_call","name":c.name,"arguments":c.arguments,"id":c.id}),
            )
        }
        if let Some(tool) = options.function {
            if !turn.tools.contains(&tool.name) {
                return Err(Error(400, "tool_not_offered"));
            }
            let call_id = new_id("call_")?;
            req.pending(
                &turn,
                &mut result.observation,
                vec![(call_id.clone(), tool.name.clone())],
            );
            steps.push(
                json!({"type":"function_call","name":tool.name,"arguments":tool.args,"id":call_id}),
            )
        } else if !result.parts.is_empty() && result.calls.is_empty() {
            let text = result.parts.concat();
            steps.push(json!({"type":"model_output","content":[{"type":"text","text":text}]}));
            history.push(json!({"role":"assistant","content":text}));
        }
    }
    let input_tokens = options
        .input_tokens
        .or(result.usage.map(|u| u.input))
        .unwrap_or_default();
    let output_tokens = result.usage.map(|u| u.output).unwrap_or_default();
    let mut public = json!({"id":id,"model":turn.model,"previous_interaction_id":prior,"status":status,"steps":steps,
        "created":"1970-01-01T00:00:00Z","updated":"1970-01-01T00:00:00Z",
        "usage":{"total_input_tokens":input_tokens,"total_output_tokens":output_tokens,"total_tokens":u64::from(input_tokens)+u64::from(output_tokens)}});
    if let Some(s) = spec {
        public["usage"]["total_thought_tokens"] = s.tokens.into();
        public["usage"]["total_tokens"] =
            (u64::from(input_tokens) + u64::from(output_tokens) + u64::from(s.tokens)).into();
    }
    if status == "failed" {
        public["errors"] = json!([{"code":"blocked","message":"synthetic failure"}])
    }
    let commit: Option<Commit> =
        if store && matches!(status, "completed" | "requires_action" | "incomplete") {
            let memory = req.state.google.clone();
            let keys = req.state.keys.clone();
            let entry = memory.lock().unwrap().prepare(
                req.grant,
                format!("interactions/{id}"),
                json!({"public":public,"context":history,"session":req.grant.lease.link()}),
                None,
            )?;
            Some(Box::new(move || {
                if keys.lock().unwrap().is_live(entry.key) {
                    memory.lock().unwrap().insert(entry)
                }
            }))
        } else {
            None
        };
    if Instant::now() >= deadline {
        return Err(Error(504, "deadline_exceeded"));
    }
    if !turn.stream {
        return Ok(plain(result.observation, public, status, commit));
    }
    let mut events = Events::new();
    events.deadline(deadline);
    event(
        &mut events,
        "interaction.created",
        json!({"interaction":{"id":id,"status":"in_progress","model":turn.model}}),
    );
    for (i, step) in steps.iter().enumerate() {
        let mut start = step.clone();
        if step["type"] == "model_output" {
            start["content"] = json!([])
        }
        event(&mut events, "step.start", json!({"index":i,"step":start}));
        if step["type"] == "model_output" {
            for t in &result.parts {
                event(
                    &mut events,
                    "step.delta",
                    json!({"index":i,"delta":{"type":"text","text":t}}),
                )
            }
        }
        if status != "interrupted" {
            event(&mut events, "step.stop", json!({"index":i}))
        }
    }
    if status != "interrupted" {
        event(
            &mut events,
            "interaction.completed",
            json!({"interaction":public}),
        )
    }
    Ok(events.reply(result.observation, status, "text/event-stream", commit))
}
