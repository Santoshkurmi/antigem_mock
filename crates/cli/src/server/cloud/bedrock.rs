//! AWS event-stream prelude and message checksums, with string headers.
//! The signing scope is an explicit test marker, never AWS credentials.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};

pub(crate) fn crc(data: &[u8]) -> u32 {
    let mut result = u32::MAX;
    for &b in data {
        result ^= u32::from(b);
        for _ in 0..8 {
            result = if result & 1 == 1 {
                result >> 1 ^ 0xedb88320
            } else {
                result >> 1
            };
        }
    }
    !result
}
pub(crate) fn frame(kind: &str, payload: &Value) -> Vec<u8> {
    let mut headers = vec![];
    for (key, value) in [
        (":message-type", "event"),
        (":event-type", kind),
        (":content-type", "application/json"),
    ] {
        headers.push(key.len() as u8);
        headers.extend(key.as_bytes());
        headers.push(7);
        headers.extend((value.len() as u16).to_be_bytes());
        headers.extend(value.as_bytes());
    }
    let bytes = payload.to_string();
    let mut data = Vec::new();
    data.extend(((16 + headers.len() + bytes.len()) as u32).to_be_bytes());
    data.extend((headers.len() as u32).to_be_bytes());
    data.extend(crc(&data).to_be_bytes());
    data.extend(headers);
    data.extend(bytes.as_bytes());
    data.extend(crc(&data).to_be_bytes());
    data
}
fn events(rows: Vec<(&str, Value)>, corrupt: bool) -> Reply {
    let mut data: Vec<_> = rows
        .into_iter()
        .flat_map(|(kind, v)| frame(kind, &v))
        .collect();
    if corrupt && let Some(b) = data.last_mut() {
        *b ^= 1
    }
    let mut reply = bytes("application/vnd.amazon.eventstream", data);
    reply.headers_mut().insert(
        "x-amzn-bedrock-content-type",
        "application/json".parse().unwrap(),
    );
    reply
}
pub(super) struct Job {
    arn: String,
    fingerprint: [u8; 32],
    start: u64,
    fail: bool,
}
fn job(t: &mut Tenant, q: &Request<'_>, path: &str) -> Result<Reply> {
    if path == "async-invoke" && q.head.method == "POST" {
        let v = &q.body;
        fields(
            v,
            &[
                "clientRequestToken",
                "modelId",
                "modelInput",
                "outputDataConfig",
            ],
        )?;
        let token = string(&v["clientRequestToken"])?;
        if !safe(token)
            || v["modelId"] != "amazon.mock-video"
            || !v["modelInput"].is_object()
            || v["outputDataConfig"]
                != json!({"s3OutputDataConfig":{"s3Uri":"s3://mock-only/result"}})
        {
            return Err(BAD);
        }
        fields(&v["modelInput"], &["prompt"])?;
        let prompt = string(&v["modelInput"]["prompt"])?;
        let fingerprint = Sha256::digest(v.to_string()).into();
        if let Some(old) = t.jobs.get(token) {
            if old.fingerprint != fingerprint {
                return Err(STALE);
            }
            return Ok(json_reply(200, json!({"invocationArn":old.arn})));
        }
        if t.jobs.len() >= 32 {
            return Err(LIMIT);
        }
        let arn = format!(
            "arn:aws:bedrock:{}:{}:async-invoke/{:012}",
            t.profile.region, t.profile.tenant, q.seq
        );
        t.jobs.insert(
            token.to_owned(),
            Job {
                arn: arn.clone(),
                fingerprint,
                start: q.now,
                fail: prompt == "fail",
            },
        );
        return Ok(json_reply(200, json!({"invocationArn":arn})));
    }
    if q.head.method != "GET" {
        return Err(HIDDEN);
    }
    let arn = path.strip_prefix("async-invoke/").ok_or(HIDDEN)?;
    let j = t
        .jobs
        .values()
        .find(|j| j.arn == arn || j.arn.replace(':', "%3A").replace('/', "%2F") == arn)
        .ok_or(HIDDEN)?;
    let status = if q.now < j.start + 100 {
        "InProgress"
    } else if j.fail {
        "Failed"
    } else {
        "Completed"
    };
    let mut out = json!({"invocationArn":j.arn,"modelArn":"amazon.mock-video","status":status,
        "submitTime":j.start as f64/1000.0,"outputDataConfig":{"s3OutputDataConfig":{"s3Uri":"s3://mock-only/result"}}});
    if status == "Failed" {
        out["failureMessage"] = "Synthetic render failure".into()
    }
    Ok(json_reply(200, out))
}
fn converse(
    t: &mut Tenant,
    q: &Request<'_>,
    model: &str,
    stream: bool,
    corrupt: bool,
) -> Result<Reply> {
    let v = &q.body;
    fields(
        v,
        &[
            "messages",
            "toolConfig",
            "guardrailConfig",
            "serviceTier",
            "inferenceConfig",
        ],
    )?;
    if v.get("serviceTier")
        .is_some_and(|s| s != &json!({"type":t.profile.tier}))
    {
        return Err(DENIED);
    }
    if let Some(c) = v.get("inferenceConfig") {
        fields(c, &["maxTokens"])?;
        if !c["maxTokens"]
            .as_u64()
            .is_some_and(|x| (1..=2048).contains(&x))
        {
            return Err(BAD);
        }
    }
    if let Some(guard) = v.get("guardrailConfig")
        && guard != &json!({"guardrailIdentifier":"fixture","guardrailVersion":"1"})
    {
        return Ok(json_reply(
            400,
            json!({"__type":"ValidationException","message":"Unknown guardrail"}),
        ));
    }
    let history = v["messages"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 16)
        .ok_or(BAD)?;
    let last = history.last().ok_or(BAD)?;
    if last["role"] != "user" || last["content"].as_array().is_none_or(|a| a.len() != 1) {
        return Err(BAD);
    }
    let item = &last["content"][0];
    fields(item, &["text", "toolResult"])?;
    let mut reply = TEXT;
    let mut stop = "end_turn";
    let mut tool = None;
    let mut consumed = None;
    if let Some(result) = item.get("toolResult") {
        if item.get("text").is_some() {
            return Err(BAD);
        }
        fields(result, &["toolUseId", "content", "status"])?;
        let id = string(&result["toolUseId"])?;
        if t.calls.get(id).is_none_or(|m| m != model) {
            return Err(STALE);
        }
        if result["content"].as_array().is_none_or(|a| a.len() != 1)
            || result["status"] != "success"
        {
            return Err(BAD);
        }
        string(&result["content"][0]["text"])?;
        consumed = Some(id);
        reply = "Result recorded";
    } else {
        match string(&item["text"])? {
            "blocked" if v.get("guardrailConfig").is_some() => {
                stop = "guardrail_intervened";
                reply = "Blocked by fixture"
            }
            "use tool" => {
                if t.calls.len() >= 32 {
                    return Err(LIMIT);
                }
                let spec = &v["toolConfig"]["tools"][0]["toolSpec"];
                if spec["name"] != "read_note" || spec["inputSchema"]["json"]["type"] != "object" {
                    return Err(BAD);
                }
                tool = Some(format!("note-{}", q.seq));
                stop = "tool_use";
            }
            _ => {}
        }
    }
    if !corrupt {
        if let Some(id) = &tool {
            t.calls.insert(id.clone(), model.to_string());
        }
        if let Some(id) = consumed {
            t.calls.remove(id);
        }
    }
    let usage = json!({"inputTokens":3,"outputTokens":2,"totalTokens":5});
    let content = match &tool {
        Some(id) => json!({"toolUse":{"toolUseId":id,"name":"read_note","input":{"id":12}}}),
        None => json!({"text":reply}),
    };
    if !stream {
        return Ok(json_reply(
            200,
            json!({"output":{"message":{"role":"assistant","content":[content]}},
        "stopReason":stop,"usage":usage,"metrics":{"latencyMs":1},"serviceTier":{"type":t.profile.tier}}),
        ));
    }
    let mut rows = vec![("messageStart", json!({"role":"assistant"}))];
    if let Some(id) = tool {
        rows.push((
            "contentBlockStart",
            json!({"contentBlockIndex":0,"start":{"toolUse":{"toolUseId":id,"name":"read_note"}}}),
        ));
        for part in ["{\"id\":", "12}"] {
            rows.push((
                "contentBlockDelta",
                json!({"contentBlockIndex":0,"delta":{"toolUse":{"input":part}}}),
            ))
        }
    } else {
        rows.push((
            "contentBlockDelta",
            json!({"contentBlockIndex":0,"delta":content}),
        ))
    }
    rows.push(("contentBlockStop", json!({"contentBlockIndex":0})));
    rows.push(("messageStop", json!({"stopReason":stop})));
    rows.push(("metadata", json!({"usage":usage,"metrics":{"latencyMs":1}})));
    Ok(events(rows, corrupt))
}
fn invoke(q: &Request<'_>, model: &str, stream: bool, corrupt: bool) -> Result<Reply> {
    let v = &q.body;
    let (plain, chunks) = match model {
        "amazon.titan-text-lite-v1" => {
            fields(v, &["inputText"])?;
            string(&v["inputText"])?;
            let result = json!({"outputText":TEXT,"tokenCount":2,"completionReason":"FINISH"});
            (
                json!({"inputTextTokenCount":3,"results":[result]}),
                vec![
                    json!({"index":0,"inputTextTokenCount":3,"totalOutputTextTokenCount":2,"outputText":TEXT,"completionReason":"FINISH"}),
                ],
            )
        }
        "anthropic.fixture-v1" => {
            fields(v, &["anthropic_version", "messages", "max_tokens"])?;
            if v["anthropic_version"] != "bedrock-2023-05-31"
                || v["messages"][0]["role"] != "user"
                || !v["max_tokens"]
                    .as_u64()
                    .is_some_and(|n| (1..=2048).contains(&n))
            {
                return Err(BAD);
            }
            string(&v["messages"][0]["content"])?;
            let start = json!({"id":format!("msg-{}",q.seq),"model":model,"type":"message","role":"assistant","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":3,"output_tokens":0}});
            let mut msg = start.clone();
            msg["content"] = json!([{"type":"text","text":TEXT}]);
            msg["stop_reason"] = "end_turn".into();
            msg["usage"]["output_tokens"] = 2.into();
            (
                msg,
                vec![
                    json!({"type":"message_start","message":start}),
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                    json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":TEXT}}),
                    json!({"type":"content_block_stop","index":0}),
                    json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":2}}),
                    json!({"type":"message_stop"}),
                ],
            )
        }
        _ => return Err(HIDDEN),
    };
    if !stream {
        return Ok(json_reply(200, plain));
    }
    Ok(events(
        chunks
            .into_iter()
            .map(|v| ("chunk", json!({"bytes":STANDARD.encode(v.to_string())})))
            .collect(),
        corrupt,
    ))
}
pub(super) fn serve(t: &mut Tenant, q: Request<'_>) -> Result<Reply> {
    let (region, path) = q.path.split_once('/').ok_or(HIDDEN)?;
    let scope = format!("{}/{region}/bedrock/aws4_request", t.profile.tenant);
    if region != t.profile.region || one(q.head, "x-mock-signing-scope")? != Some(scope.as_str()) {
        return Err(DENIED);
    }
    if path.starts_with("async-invoke") {
        return job(t, &q, path);
    }
    if q.head.method != "POST" {
        return Err(HIDDEN);
    }
    let (model, op) = path
        .strip_prefix("model/")
        .and_then(|p| p.split_once('/'))
        .ok_or(HIDDEN)?;
    let stream = matches!(op, "converse-stream" | "invoke-with-response-stream");
    let corrupt = match one(q.head, "x-mock-frame")? {
        Some("corrupt") if stream => true,
        None => false,
        _ => return Err(BAD),
    };
    match op {
        "converse" | "converse-stream"
            if matches!(model, "amazon.nova-lite-v1:0" | "anthropic.fixture-v1") =>
        {
            converse(t, &q, model, stream, corrupt)
        }
        "invoke" | "invoke-with-response-stream" => invoke(&q, model, stream, corrupt),
        _ => Err(HIDDEN),
    }
}
