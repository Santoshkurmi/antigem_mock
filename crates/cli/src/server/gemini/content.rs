use super::{
    Duration, Error, INVALID, NOT_FOUND, Reply, Request, Result, UNSUPPORTED, Value, json,
    json_reply, new_id,
};
use crate::server::{
    native::{Events, plain},
    scenario,
};
use hyper::body::Bytes;
use mock_core::rules::{Finish, ResponsePlan};

fn project(contents: &Value) -> Result<Vec<Value>> {
    let mut messages = vec![];
    for entry in contents
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or(INVALID)?
    {
        let role = match entry.get("role").map(Value::as_str) {
            None | Some(Some("user")) => "user",
            Some(Some("model")) => "assistant",
            _ => return Err(INVALID),
        };
        let mut parts = vec![];
        for p in entry["parts"]
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 64)
            .ok_or(INVALID)?
        {
            if ["text", "functionCall", "functionResponse"]
                .iter()
                .filter(|k| p.get(**k).is_some())
                .count()
                != 1
            {
                return Err(UNSUPPORTED);
            }
            if p.get("thoughtSignature").is_some_and(|s| !s.is_string()) {
                return Err(INVALID);
            }
            if let Some(t) = p["text"].as_str() {
                if p["thought"] != true {
                    parts.push(json!({"type":"text","text":t}))
                }
            } else if role == "assistant"
                && p["functionCall"]["name"].is_string()
                && p["functionCall"]["args"].is_object()
            {
                if !parts.is_empty() {
                    messages.push(json!({"role":role,"content":parts}));
                    parts.clear();
                }
                let call = &p["functionCall"];
                messages.push(json!({"role":"assistant","tool_calls":[{"id":call["id"].as_str().unwrap_or("mock_call"),
                    "type":"function","function":{"name":call["name"],"arguments":call["args"].to_string()}}]}));
            } else if role == "user"
                && p["functionResponse"]["name"].is_string()
                && p["functionResponse"]["response"].is_object()
            {
                if !parts.is_empty() {
                    messages.push(json!({"role":role,"content":parts}));
                    parts.clear();
                }
                let data = &p["functionResponse"];
                messages.push(json!({"role":"tool","tool_call_id":data["id"].as_str().unwrap_or("mock_call"),"name":data["name"],"is_error":data["response"].get("error").is_some(),"content":data["response"].to_string()}));
            } else {
                return Err(INVALID);
            }
        }
        if !parts.is_empty() {
            messages.push(json!({"role":role,"content":parts}))
        }
    }
    Ok(messages)
}

pub(super) fn cache(req: &Request) -> Result<Reply> {
    let input = req.parse()?;
    let model = input["model"]
        .as_str()
        .and_then(|s| s.strip_prefix("models/"))
        .ok_or(INVALID)?;
    let contents = input["contents"].clone();
    req.normalize(
        input.clone(),
        json!({"model":model,"messages":project(&contents)?}),
    )?;
    let ttl = if let Some(t) = input.get("ttl") {
        let secs = t
            .as_str()
            .and_then(|s| s.strip_suffix('s'))
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|n| *n > 0 && *n <= 86400)
            .ok_or(INVALID)?;
        Some(Duration::from_secs(secs.into()))
    } else {
        None
    };
    let id = new_id("cachedContents/")?;
    let public = json!({"name":id,"model":input["model"],"usageMetadata":{"totalTokenCount":req.body.len().div_ceil(4)}});
    let mut memory = req.state.google.lock().unwrap();
    let entry = memory.prepare(
        req.grant,
        id,
        json!({"public":public,"contents":contents}),
        ttl,
    )?;
    memory.insert(entry);
    Ok(json_reply(200, public))
}

pub(super) fn serve(req: &Request, model: &str, op: &str, sse: bool, beta: bool) -> Result<Reply> {
    let (stream, count) = match op {
        "generateContent" if !sse => (false, false),
        "countTokens" if !sse => (false, true),
        "streamGenerateContent" if sse || beta => (true, false),
        _ => return Err(UNSUPPORTED),
    };
    let input = req.parse()?;
    let cfg = &input["generationConfig"];
    if cfg.as_object().is_some_and(|o| {
        o.keys().any(|k| {
            !matches!(
                k.as_str(),
                "temperature"
                    | "candidateCount"
                    | "maxOutputTokens"
                    | "thinkingConfig"
                    | "responseMimeType"
                    | "responseJsonSchema"
                    | "responseSchema"
            )
        })
    }) {
        return Err(UNSUPPORTED);
    }
    if !cfg.is_null() && !cfg.is_object() {
        return Err(INVALID);
    }
    for field in input.as_object().ok_or(INVALID)?.keys() {
        if !matches!(
            field.as_str(),
            "contents"
                | "systemInstruction"
                | "generationConfig"
                | "toolConfig"
                | "tools"
                | "cachedContent"
                | "safetySettings"
        ) {
            return Err(UNSUPPORTED);
        }
    }
    let mut messages = vec![];
    if let Some(s) = input.get("systemInstruction") {
        let parts = s["parts"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .map(|p| Ok(json!({"type":"text","text":p["text"].as_str().ok_or(INVALID)?})))
            .collect::<Result<Vec<_>>>()?;
        messages.push(json!({"role":"system","content":parts}))
    }
    let has_cache = input.get("cachedContent").is_some();
    if has_cache {
        if !beta {
            return Err(UNSUPPORTED);
        }
        let id = input["cachedContent"]
            .as_str()
            .filter(|s| s.starts_with("cachedContents/"))
            .ok_or(INVALID)?;
        let old = req
            .state
            .google
            .lock()
            .unwrap()
            .get(id, req.grant.id, false)?;
        if old["public"]["model"] != format!("models/{model}") {
            return Err(NOT_FOUND);
        }
        messages.extend(project(&old["contents"])?)
    }
    messages.extend(project(&input["contents"])?);
    let mut request = json!({"model":model,"stream":stream,"messages":messages});
    if let Some(n) = cfg.get("maxOutputTokens") {
        request["max_tokens"] = n.clone()
    }
    if let Some(t) = cfg.get("temperature") {
        request["temperature"] = t.clone()
    }
    let n = cfg
        .get("candidateCount")
        .map(|v| v.as_u64().filter(|i| (1..=8).contains(i)).ok_or(INVALID))
        .transpose()?
        .unwrap_or(1) as usize;
    if let Some(tools) = input.get("tools") {
        let mut list = vec![];
        for tool in tools.as_array().ok_or(INVALID)? {
            for d in tool["functionDeclarations"].as_array().ok_or(UNSUPPORTED)? {
                list.push(json!({"type":"function","function":{"name":d["name"],"parameters":d.get("parameters").cloned().unwrap_or_else(||json!({}))}}))
            }
        }
        request["tools"] = list.into()
    }
    let turn = req.normalize(input, request)?;
    let mut echoes = vec![];
    for content in turn.native["contents"].as_array().ok_or(INVALID)? {
        for (slot, part) in content["parts"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .enumerate()
        {
            if part.get("thoughtSignature").is_some()
                || part["thought"] == true
                || part["functionCall"].is_object()
            {
                if content["role"] != "model" {
                    return Err(INVALID);
                }
                echoes.push((slot, part, "thoughtSignature"));
            }
        }
    }
    req.check_echoes(&turn.model, echoes, !count)?;
    let approx = req.body.len().div_ceil(4) as u32;
    if count {
        let choice = scenario::choose_for("gemini", &turn, req.grant, req.state, false);
        let tokens = choice
            .and_then(|d| {
                d.wire.gemini.and_then(|g| g.input_tokens).or(match d.plan {
                    Some(ResponsePlan::Message { usage: Some(u), .. }) => Some(u.input),
                    _ => None,
                })
            })
            .unwrap_or(approx);
        return Ok(json_reply(200, json!({"totalTokens":tokens})));
    }
    let mut answer = match req.plan(&turn, "gemini") {
        Ok(a) => a,
        Err(reply) => return Ok(*reply),
    };
    if let Some(program) = answer.generator.take() {
        if n != 1 {
            return Err(UNSUPPORTED);
        }
        return Ok(crate::server::large::serve(
            req.state,
            req.grant,
            program,
            &turn,
            answer.observation,
            crate::server::large::Format::Gemini(sse),
        ));
    }
    let cfg = &turn.native["generationConfig"]["thinkingConfig"];
    let spec =
        crate::server::reasoning::configure(req, &turn, &mut answer, cfg, &cfg["thinkingBudget"])?;
    let mut opts = answer.wire.gemini.take().unwrap_or_default();
    if matches!(
        answer.wire.output.mode,
        mock_core::dialects::OutputMode::Refusal | mock_core::dialects::OutputMode::Filtered
    ) {
        opts.blocked = true;
    }
    let input = opts
        .input_tokens
        .or(answer.usage.map(|u| u.input))
        .unwrap_or(approx);
    let output = if opts.blocked {
        0
    } else {
        answer.usage.map(|u| u.output).unwrap_or_default()
    };
    let id = new_id("mock_")?;
    let mut usage = json!({"promptTokenCount":input,"candidatesTokenCount":output,
        "totalTokenCount":u64::from(input)+u64::from(output),
        "cachedContentTokenCount":if has_cache{opts.cache_tokens}else{0}});
    if let Some(s) = &spec {
        usage["thoughtsTokenCount"] = s.tokens.into();
        usage["totalTokenCount"] =
            (u64::from(input) + u64::from(output) + u64::from(s.tokens)).into();
    }
    let envelope = || json!({"modelVersion":model,"responseId":id});
    let mut final_record = envelope();
    final_record["usageMetadata"] = usage;
    let truncated = matches!(answer.finish, Finish::Interrupted);
    let mut records = vec![];
    let outcome = if opts.blocked {
        final_record["promptFeedback"] = json!({"blockReason":"SAFETY","safetyRatings":[{"category":"HARM_CATEGORY_DANGEROUS_CONTENT","probability":"HIGH","blocked":true}]});
        "blocked"
    } else {
        let reason = match answer.finish {
            Finish::Length => "MAX_TOKENS",
            Finish::Failed => "SAFETY",
            _ => "STOP",
        };
        let mut candidates = vec![];
        for index in 0..n {
            let mut parts = vec![];
            if !matches!(answer.finish, Finish::Failed) {
                use mock_core::dialects::Visibility;
                let summary = match &spec {
                    Some(s) if matches!(s.visibility, Visibility::Summary | Visibility::Only) => {
                        Some(&s.summary)
                    }
                    Some(s) if s.visibility == Visibility::Redacted => return Err(UNSUPPORTED),
                    Some(_) => None,
                    None => opts.summary.as_ref(),
                };
                if let Some(summary) = summary {
                    let mut block = json!({"thought":true,"text":summary});
                    req.protect(&turn, &mut answer, &mut block, 0, "thoughtSignature")?;
                    parts.push(block)
                }
                if index == 0 {
                    for part in &answer.parts {
                        if !part.is_empty() {
                            parts.push(json!({"text":part}))
                        }
                    }
                    for i in 0..answer.calls.len() {
                        let c = &answer.calls[i];
                        let mut block =
                            json!({"functionCall":{"name":c.name,"args":c.arguments,"id":c.id}});
                        req.protect(
                            &turn,
                            &mut answer,
                            &mut block,
                            parts.len(),
                            "thoughtSignature",
                        )?;
                        parts.push(block);
                    }
                    if let Some(f) = &opts.function {
                        req.pending(
                            &turn,
                            &mut answer.observation,
                            vec![("mock_call".into(), f.name.clone())],
                        );
                        if !turn.tools.contains(&f.name) {
                            return Err(Error(400, "tool_not_offered"));
                        }
                        let mut block = json!({"functionCall":{"name":f.name,"args":f.args}});
                        req.protect(
                            &turn,
                            &mut answer,
                            &mut block,
                            parts.len(),
                            "thoughtSignature",
                        )?;
                        parts.push(block);
                    }
                } else {
                    let text = opts
                        .alternatives
                        .get(index - 1)
                        .ok_or(Error(400, "candidate_not_configured"))?;
                    parts.push(json!({"text":text}));
                }
            }
            if stream {
                for p in &parts {
                    let mut partial = envelope();
                    partial["candidates"] =
                        json!([{"index":index,"content":{"role":"model","parts":[p]}}]);
                    records.push(partial)
                }
            }
            let mut candidate = json!({"index":index,"finishReason":reason});
            if !stream && !parts.is_empty() {
                candidate["content"] = json!({"role":"model","parts":parts})
            }
            candidates.push(candidate)
        }
        final_record["candidates"] = candidates.into();
        match answer.finish {
            Finish::Interrupted => "interrupted",
            Finish::Stop => "completed",
            _ => "incomplete",
        }
    };
    if !stream {
        return Ok(plain(answer.observation, final_record, outcome, None));
    }
    if !truncated {
        records.push(final_record)
    }
    let mut events = Events::new();
    if !sse {
        events.push(Bytes::from_static(b"["))
    }
    for (i, r) in records.into_iter().enumerate() {
        use mock_core::schedule::Kind;
        let part = &r["candidates"][0]["content"]["parts"][0];
        let label = if !r["usageMetadata"].is_null() {
            Kind::End
        } else if part["thought"] == true {
            Kind::Thought
        } else if part["functionCall"].is_object() {
            Kind::Arguments
        } else {
            Kind::Text
        };
        events.named(
            label,
            if sse {
                Bytes::from(format!("data: {r}\n\n"))
            } else {
                Bytes::from(format!("{}{r}", if i > 0 { "," } else { "" }))
            },
        )
    }
    if !sse && !truncated {
        events.push(Bytes::from_static(b"]"))
    }
    Ok(events.reply(
        answer.observation,
        outcome,
        if sse {
            "text/event-stream"
        } else {
            "application/json"
        },
        None,
    ))
}
