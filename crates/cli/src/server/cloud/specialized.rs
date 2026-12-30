use super::*;
use sha2::{Digest, Sha256};

fn prompt(v: &Value) -> Result<&str> {
    let m = &v["messages"];
    if m.as_array().is_none_or(|a| a.len() != 1) || m[0]["role"] != "user" {
        return Err(BAD);
    }
    string(&m[0]["content"])
}
fn completion(q: &Request<'_>, model: &str, text: &str) -> Result<Reply> {
    let id = format!("chatcmpl-cloud-{}", q.seq);
    if streaming(&q.body)? {
        let mut events = vec![];
        for (delta, reason) in [
            (json!({"role":"assistant","content":""}), Value::Null),
            (json!({"content":text}), Value::Null),
            (json!({}), json!("stop")),
        ] {
            events.push(
                json!({"id":id,"model":model,"created":0,"object":"chat.completion.chunk",
                "choices":[{"index":0,"delta":delta,"finish_reason":reason}]}),
            );
        }
        return Ok(sse(events, false, true));
    }
    Ok(json_reply(
        200,
        json!({"id":id,"object":"chat.completion","created":0,"model":model,
        "choices":[{"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}}),
    ))
}

fn azure(p: &Profile, q: &Request<'_>) -> Result<Reply> {
    let v = &q.body;
    let path = format!(
        "{}/openai/deployments/{}/chat/completions",
        p.tenant, p.deployment
    );
    if q.path == path {
        if !matches!(
            q.head.uri.query(),
            Some("api-version=2024-06-01" | "api-version=2024-10-21")
        ) {
            return Err(BAD);
        }
        fields(v, &["messages", "stream"])?;
    } else if q.path == format!("{}/openai/v1/chat/completions", p.tenant) {
        if q.head.uri.query().is_some() {
            return Err(BAD);
        }
        fields(v, &["messages", "stream", "model"])?;
        if v["model"] != p.deployment {
            return Err(HIDDEN);
        }
    } else {
        return Err(HIDDEN);
    }
    prompt(v)?;
    completion(q, &p.deployment, TEXT)
}
fn vertex(p: &Profile, q: &Request<'_>) -> Result<Reply> {
    let root = format!(
        "v1/projects/{}/locations/{}/publishers/google/models/fixture:",
        p.tenant, p.location
    );
    let v = &q.body;
    fields(v, &["contents", "generationConfig"])?;
    if v["contents"][0]["role"] != "user" {
        return Err(BAD);
    }
    string(&v["contents"][0]["parts"][0]["text"])?;
    if let Some(c) = v.get("generationConfig") {
        fields(c, &["maxOutputTokens"])?;
        if c["maxOutputTokens"]
            .as_u64()
            .is_none_or(|n| !(1..=2048).contains(&n))
        {
            return Err(BAD);
        }
    }
    let row = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":TEXT}]},"finishReason":"STOP"}],
        "usageMetadata":{"promptTokenCount":3,"candidatesTokenCount":2,"totalTokenCount":5},"modelVersion":"fixture"});
    match (q.path.strip_prefix(&root), q.head.uri.query()) {
        (Some("generateContent"), None) => Ok(json_reply(200, row)),
        (Some("streamGenerateContent"), Some("alt=sse")) => Ok(sse(vec![row], false, false)),
        _ => Err(HIDDEN),
    }
}
fn workers(t: &mut Tenant, q: &Request<'_>) -> Result<Reply> {
    let root = format!("client/v4/accounts/{}/ai/", t.profile.tenant);
    let v = &q.body;
    let model = "@cf/mock/fixture";
    match q.path.strip_prefix(&root) {
        Some("run/@cf/mock/fixture") => {
            if one(q.head, "cf-aig-gateway-id")?.is_some() {
                return Err(BAD);
            }
            fields(v, &["prompt"])?;
            string(&v["prompt"])?;
            Ok(json_reply(
                200,
                json!({"success":true,"errors":[],"messages":[],"result":{"response":TEXT}}),
            ))
        }
        Some("v1/chat/completions") => {
            if one(q.head, "cf-aig-gateway-id")? != Some(t.profile.gateway.as_str()) {
                return Err(DENIED);
            }
            fields(v, &["messages", "model", "stream"])?;
            if v["model"] != model {
                return Err(HIDDEN);
            }
            prompt(v)?;
            let mut response = completion(q, model, TEXT)?;
            let fingerprint = Sha256::digest(v.to_string()).into();
            let cache = if t.cache.contains(&fingerprint) {
                "HIT"
            } else {
                if t.cache.len() >= 64 {
                    t.cache.clear()
                }
                t.cache.insert(fingerprint);
                "MISS"
            };
            response
                .headers_mut()
                .insert("cf-aig-cache-status", cache.parse().unwrap());
            Ok(response)
        }
        _ => Err(HIDDEN),
    }
}
fn cohere(q: &Request<'_>) -> Result<Reply> {
    if q.path != "v2/chat" {
        return Err(HIDDEN);
    }
    let v = &q.body;
    fields(
        v,
        &[
            "model",
            "messages",
            "documents",
            "stream",
            "citation_options",
        ],
    )?;
    if v["model"] != "command-fixture" {
        return Err(HIDDEN);
    }
    let cite = prompt(v)? == "cite";
    if v.get("citation_options")
        .is_some_and(|x| x != &json!({"mode":"accurate"}))
    {
        return Err(BAD);
    }
    let id = format!("co-{}", q.seq);
    let mut citations = vec![];
    if cite {
        let docs = &v["documents"];
        if docs.as_array().is_none_or(|a| a.len() != 1)
            || docs[0]["id"] != "note"
            || docs[0]["data"]["text"] != TEXT
        {
            return Err(Diagnostic("missing_citation_source"));
        }
        citations.push(
            json!({"start":0,"end":TEXT.len(),"text":TEXT,"type":"TEXT_CONTENT",
            "sources":[{"type":"document","id":"note","document":{"text":TEXT}}]}),
        )
    }
    let usage = json!({"tokens":{"input_tokens":3,"output_tokens":2},"billed_units":{"input_tokens":3,"output_tokens":2}});
    if !streaming(v)? {
        return Ok(json_reply(
            200,
            json!({"id":id,"finish_reason":"COMPLETE","usage":usage,
            "message":{"role":"assistant","content":[{"type":"text","text":TEXT}],"citations":citations}}),
        ));
    }
    let mut rows = vec![
        json!({"type":"message-start","id":id,"delta":{"message":{"role":"assistant"}}}),
        json!({"type":"content-start","index":0,"delta":{"message":{"content":{"type":"text","text":""}}}}),
        json!({"type":"content-delta","index":0,"delta":{"message":{"content":{"text":TEXT}}}}),
        json!({"type":"content-end","index":0}),
    ];
    for citation in citations {
        rows.push(
            json!({"type":"citation-start","index":0,"delta":{"message":{"citations":citation}}}),
        );
        rows.push(json!({"type":"citation-end","index":0}));
    }
    rows.push(json!({"type":"message-end","delta":{"finish_reason":"COMPLETE","usage":usage}}));
    Ok(sse(rows, true, false))
}
fn fim(q: &Request<'_>) -> Result<Reply> {
    if q.path != "v1/fim/completions" {
        return Err(HIDDEN);
    }
    let v = &q.body;
    fields(v, &["model", "prompt", "suffix", "stream", "random_seed"])?;
    if v["model"] != "codestral-fixture" {
        return Err(HIDDEN);
    }
    if v.get("random_seed")
        .is_some_and(|x| x.as_u64().is_none_or(|n| n > u32::MAX as u64))
    {
        return Err(BAD);
    }
    if v["prompt"] != "return a " || v["suffix"] != " b;" {
        return Err(Diagnostic("fim_miss"));
    }
    completion(q, "codestral-fixture", "+")
}
pub(super) fn serve(t: &mut Tenant, service: Service, q: Request<'_>) -> Result<Reply> {
    match service {
        Service::Workers => workers(t, &q),
        Service::Vertex => vertex(&t.profile, &q),
        Service::Azure => azure(&t.profile, &q),
        Service::Cohere => cohere(&q),
        Service::Mistral => fim(&q),
        Service::Bedrock => Err(UNAVAILABLE),
    }
}
