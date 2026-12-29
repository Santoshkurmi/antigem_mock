//! Responses and the common Open Responses profile. Opt-in, bounded storage.
use super::{
    State,
    auth::{Grant, Provider, random_id},
    native::{self, Commit, Error, Events, INVALID, Request, Result, UNSUPPORTED},
    routes::{Reply, json_reply},
};
use hyper::http::request::Parts;
use mock_core::rules::Finish;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const NOT_FOUND: Error = Error(404, "response_not_found");
const CAPACITY: usize = 16 << 20;
struct Saved {
    session: Option<super::sessions::Link>,
    id: String,
    owner: u64,
    expires: Instant,
    input: Vec<u8>,
    response: Vec<u8>,
    bytes: usize,
}
pub(super) struct Archive {
    ttl: Duration,
    records: VecDeque<Saved>,
}
impl Archive {
    pub fn new(ttl: u32) -> Self {
        Self {
            ttl: Duration::from_secs(ttl.into()),
            records: VecDeque::new(),
        }
    }
    pub fn revoke(&mut self, id: u64) {
        self.records.retain(|r| r.owner != id)
    }
    pub fn remove_expired(&mut self) {
        let now = Instant::now();
        self.records.retain(|r| r.expires > now);
    }
    fn index(&mut self, id: &str, key: u64) -> Result<usize> {
        self.remove_expired();
        if !id.starts_with("resp_")
            || id.len() != 53
            || !id[5..].bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(INVALID);
        }
        self.records
            .iter()
            .position(|r| r.id == id && r.owner == key)
            .ok_or(NOT_FOUND)
    }
    pub(super) fn snapshot(&mut self, key: u64, id: &str) -> Option<Value> {
        let i = self.index(id, key).ok()?;
        let r = &self.records[i];
        let input: Value = serde_json::from_slice(&r.input).ok()?;
        let response: Value = serde_json::from_slice(&r.response).ok()?;
        Some(json!({"input":input,"response":response}))
    }
    pub(super) fn restore(&mut self, key: u64, id: &str, data: &Value) -> bool {
        if data["response"]["id"] != id || !data["input"].is_array() {
            return false;
        }
        let input = data["input"].to_string().into_bytes();
        let response = data["response"].to_string().into_bytes();
        let bytes = input.len() + response.len();
        if bytes > CAPACITY {
            return false;
        }
        self.save(Saved {
            owner: key,
            id: id.into(),
            session: None,
            expires: Instant::now() + self.ttl,
            input,
            response,
            bytes,
        });
        self.index(id, key).is_ok()
    }
    fn save(&mut self, mut record: Saved) {
        self.remove_expired();
        let mut used: usize = self.records.iter().map(|r| r.bytes).sum();
        while self.records.len() >= 128 || used + record.bytes > CAPACITY {
            if let Some(old) = self.records.pop_front() {
                used -= old.bytes
            } else {
                return;
            }
        }
        record.expires = record.expires.min(Instant::now() + self.ttl);
        self.records.push_back(record)
    }
}

pub(super) fn handle(parts: &Parts, bytes: &[u8], grant: &Grant, state: &State) -> Reply {
    let path = parts.uri.path();
    let open = path.starts_with("/openresponses/");
    let base = if open {
        "/openresponses/v1/responses"
    } else {
        "/openai/v1/responses"
    };
    let req = Request {
        state,
        grant,
        provider: Provider::Openai,
        route: base,
        body: bytes,
    };
    let result = if parts.uri.query().is_some() {
        Err(UNSUPPORTED)
    } else if parts.method == "POST" && path == base {
        create(&req, open)
    } else if !open && let Some(suffix) = path.strip_prefix(base).and_then(|p| p.strip_prefix('/'))
    {
        stored(&req, parts.method.as_str(), suffix)
    } else {
        Err(UNSUPPORTED)
    };
    result.unwrap_or_else(|error| error.reply(Provider::Openai))
}

fn stored(req: &Request, method: &str, suffix: &str) -> Result<Reply> {
    let mut archive = req.state.responses.lock().unwrap();
    let mut split = suffix.split('/');
    let id = split.next().unwrap_or("");
    let op = split.next();
    if split.next().is_some()
        || !matches!(
            (method, op),
            ("GET", None | Some("input_items")) | ("DELETE", None)
        )
    {
        return Err(UNSUPPORTED);
    }
    let index = archive.index(id, req.grant.id)?;
    let data = match (method, op) {
        ("DELETE", _) => {
            archive.records.remove(index);
            json!({"id":id,"object":"response.deleted","deleted":true})
        }
        (_, Some(_)) => {
            json!({"object":"list","data":serde_json::from_slice::<Value>(&archive.records[index].input).map_err(|_|INVALID)?,"has_more":false})
        }
        _ => serde_json::from_slice(&archive.records[index].response).map_err(|_| INVALID)?,
    };
    Ok(json_reply(200, data))
}

fn item(message: &Value) -> Result<Value> {
    if message.get("type").is_some_and(|v| v != "message") {
        return Err(UNSUPPORTED);
    }
    let role = message["role"].as_str().ok_or(INVALID)?;
    if !matches!(role, "user" | "developer" | "system" | "assistant") {
        return Err(INVALID);
    }
    let kind = if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    };
    let content = match &message["content"] {
        Value::String(text) => vec![json!({"type":kind,"text":text})],
        Value::Array(parts) if !parts.is_empty() && parts.len() <= 64 => {
            for p in parts {
                if p["type"] != kind || !p["text"].is_string() {
                    return Err(UNSUPPORTED);
                }
            }
            parts.clone()
        }
        _ => return Err(INVALID),
    };
    Ok(json!({"type":"message","role":role,"content":content}))
}

fn assemble(req: &Request, body: &Value) -> Result<Vec<Value>> {
    let mut history = vec![];
    if let Some(prior) = body.get("previous_response_id").filter(|v| !v.is_null()) {
        let id = prior.as_str().ok_or(INVALID)?;
        let mut storage = req.state.responses.lock().unwrap();
        let i = storage.index(id, req.grant.id)?;
        let record = &storage.records[i];
        let response: Value = serde_json::from_slice(&record.response).map_err(|_| INVALID)?;
        if response["model"] != body["model"] {
            return Err(NOT_FOUND);
        }
        if let Some(link) = &record.session {
            req.grant.lease.inherit(link.clone());
        }
        history = serde_json::from_slice(&record.input).map_err(|_| INVALID)?;
        if let Some(items) = response["output"].as_array() {
            history.extend(items.iter().cloned())
        }
    }
    match &body["input"] {
        Value::String(text) => history.push(item(&json!({"role":"user","content":text}))?),
        Value::Array(items) if !items.is_empty() => {
            let mut echoes = vec![];
            for (i, m) in items.iter().enumerate() {
                if m["type"] == "reasoning" {
                    echoes.push((i, m, "encrypted_content"));
                    continue;
                }
                if matches!(
                    m["type"].as_str(),
                    Some("function_call" | "function_call_output")
                ) {
                    if !m["call_id"].is_string() {
                        return Err(INVALID);
                    }
                    history.push(m.clone())
                } else {
                    history.push(item(m)?)
                }
            }
            req.check_echoes(body["model"].as_str().ok_or(INVALID)?, echoes, true)?;
        }
        _ => return Err(INVALID),
    }
    if history.len() > 512
        || serde_json::to_vec(&history).map_err(|_| INVALID)?.len() > mock_core::MAX_INPUT
    {
        return Err(Error(413, "context_limit"));
    }
    Ok(history)
}

fn create(req: &Request, open: bool) -> Result<Reply> {
    let body = req.parse()?;
    let obj = body.as_object().ok_or(INVALID)?;
    for k in obj.keys() {
        if !matches!(
            k.as_str(),
            "input"
                | "stream"
                | "model"
                | "instructions"
                | "reasoning"
                | "previous_response_id"
                | "store"
                | "temperature"
                | "max_output_tokens"
                | "metadata"
                | "text"
                | "tool_choice"
                | "parallel_tool_calls"
                | "tools"
        ) && !(open && k.contains(':'))
        {
            return Err(UNSUPPORTED);
        }
    }
    let store = match body.get("store") {
        None => false,
        Some(v) => v.as_bool().ok_or(INVALID)?,
    };
    if (store || !body["previous_response_id"].is_null())
        && (open || req.state.responses.lock().unwrap().ttl.is_zero())
    {
        return Err(UNSUPPORTED);
    }
    let history = assemble(req, &body)?;
    let mut messages = vec![];
    if let Some(i) = obj.get("instructions").filter(|v| !v.is_null()) {
        messages.push(json!({"role":"developer","content":i.as_str().ok_or(INVALID)?}));
    }
    for m in &history {
        if m["type"] == "reasoning" {
            continue;
        }
        if m["type"] == "function_call" {
            messages.push(json!({"role":"assistant","tool_calls":[{"id":m["call_id"],"type":"function","function":{"name":m["name"],"arguments":m["arguments"]}}]}));
            continue;
        }
        if m["type"] == "function_call_output" {
            if !m["output"].is_string() && !m["output"].is_array() {
                return Err(INVALID);
            }
            messages.push(json!({"role":"tool","tool_call_id":m["call_id"],"content":m["output"],"is_error":m["status"]=="incomplete"}));
            continue;
        }
        if m["content"][0]["type"] == "refusal" {
            messages.push(json!({"role":"assistant","content":m["content"][0]["refusal"]}));
            continue;
        }
        let content = m["content"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .map(|p| json!({"type":"text","text":p["text"]}))
            .collect::<Vec<_>>();
        messages.push(json!({"role":m["role"],"content":content}));
    }
    let mut normalized = json!({"model":body["model"],"messages":messages});
    for (from, to) in [
        ("stream", "stream"),
        ("temperature", "temperature"),
        ("metadata", "metadata"),
        ("max_output_tokens", "max_completion_tokens"),
    ] {
        if let Some(v) = body.get(from) {
            normalized[to] = v.clone()
        }
    }
    if let Some(tools) = body.get("tools") {
        let mut list = vec![];
        for tool in tools.as_array().ok_or(INVALID)? {
            if tool["type"] != "function" {
                return Err(UNSUPPORTED);
            }
            list.push(json!({"type":"function","function":tool}))
        }
        normalized["tools"] = list.into()
    }
    let mut turn = req.normalize(body, normalized)?;
    turn.prior = turn.native["previous_response_id"]
        .as_str()
        .map(str::to_owned);
    turn.extensions = obj_count(&turn.native);
    let response_id = random_id("resp_").map_err(|_| Error(503, "entropy_unavailable"))?;
    let message_id = random_id("msg_").map_err(|_| Error(503, "entropy_unavailable"))?;
    let mut result = match req.plan(&turn, if open { "openresponses" } else { "openai" }) {
        Ok(a) => a,
        Err(reply) => return Ok(*reply),
    };
    if result.generator.is_some() {
        return Err(UNSUPPORTED);
    }
    use mock_core::dialects::Visibility;
    let cfg = &turn.native["reasoning"];
    let spec = super::reasoning::configure(req, &turn, &mut result, cfg, &Value::Null)?;
    let status = match result.finish {
        Finish::Stop => "completed",
        Finish::Length => "incomplete",
        Finish::Failed => "failed",
        Finish::Interrupted => "interrupted",
    };
    let text = result.parts.concat();
    let refusal = matches!(
        result.wire.output.mode,
        mock_core::dialects::OutputMode::Refusal | mock_core::dialects::OutputMode::Filtered
    );
    let part = if refusal {
        json!({"type":"refusal","refusal":text})
    } else {
        json!({"type":"output_text","text":text,"annotations":super::output::citation(&result.wire.output,&text),"logprobs":[]})
    };
    let item = json!({"id":message_id,"type":"message","role":"assistant",
        "status":if status=="completed"{"completed"}else{"incomplete"},"content":[part]});
    let mut reasoning = None;
    let mut show_message = status != "failed";
    if let Some(s) = &spec
        && s.visibility != Visibility::Omitted
        && status != "failed"
    {
        if s.position != 0 {
            return Err(UNSUPPORTED);
        }
        let summary = if s.visibility == Visibility::Redacted {
            vec![]
        } else {
            vec![json!({"type":"summary_text","text":s.summary})]
        };
        let mut value = json!({"type":"reasoning","id":random_id("rs_").map_err(|_|Error(503,"entropy_unavailable"))?,
            "summary":summary,"status":if s.visibility==Visibility::Only{"incomplete"}else{"completed"}});
        req.protect(&turn, &mut result, &mut value, 0, "encrypted_content")?;
        reasoning = Some(value);
        show_message = s.visibility != Visibility::Only;
    }
    let mut output: Vec<Value> = reasoning.iter().cloned().collect();
    let output_index = output.len();
    if show_message {
        output.push(item.clone())
    }
    let calls_offset = output.len();
    output.extend(result.calls.iter().map(super::tools::Call::response));
    let response = json!({"id":response_id,"object":"response","model":turn.model,
        "status":status,"created_at":0,"completed_at":if status=="completed"{Some(0)}else{None},
        "output":output,
        "instructions":turn.native["instructions"],"previous_response_id":turn.prior,
        "parallel_tool_calls":turn.native["parallel_tool_calls"].as_bool().unwrap_or(true),"tool_choice":turn.native.get("tool_choice").cloned().unwrap_or_else(||json!("auto")),"tools":turn.native.get("tools").cloned().unwrap_or_else(||json!([])),"store":store,
        "max_output_tokens":turn.native["max_output_tokens"],"temperature":turn.temperature,
        "metadata":turn.native.get("metadata").cloned().unwrap_or_else(||json!({})),
        "error":if status=="failed"{json!({"code":"server_error","message":"scripted_failure"})}else{Value::Null},
        "incomplete_details":if status=="incomplete"{json!({"reason":"max_output_tokens"})}else{Value::Null},
        "usage":result.usage.map(|u|json!({"input_tokens":u.input,"output_tokens":u.output,
            "total_tokens":super::output::total(&result.wire.output,u),"input_tokens_details":{"cached_tokens":result.wire.output.cached},
            "output_tokens_details":{"reasoning_tokens":spec.as_ref().map_or(0,|s|s.tokens)}}))});
    let commit: Option<Commit> = if store && matches!(result.finish, Finish::Stop | Finish::Length)
    {
        let storage = req.state.responses.clone();
        let keys = req.state.keys.clone();
        let stored = serde_json::to_vec(&response).map_err(|_| INVALID)?;
        let input = serde_json::to_vec(&history).map_err(|_| INVALID)?;
        let bytes = stored.len() + input.len();
        let record = Saved {
            session: req.grant.lease.link(),
            id: response_id,
            owner: req.grant.id,
            expires: req.grant.expires,
            input,
            response: stored,
            bytes,
        };
        Some(Box::new(move || {
            if keys.lock().unwrap().is_live(record.owner) {
                storage.lock().unwrap().save(record)
            }
        }))
    } else {
        None
    };
    if !turn.stream {
        return Ok(native::plain(result.observation, response, status, commit));
    }
    let mut events = Events::new();
    let mut pending = response.clone();
    pending["output"] = json!([]);
    pending["status"] = "in_progress".into();
    for field in ["usage", "completed_at", "error", "incomplete_details"] {
        pending[field] = Value::Null
    }
    for kind in ["response.created", "response.in_progress"] {
        events.sse(kind, json!({"response":pending}), true)
    }
    if let Some(r) = reasoning {
        let rid = &r["id"];
        events.sse("response.output_item.added",json!({"output_index":0,"item":{"type":"reasoning","id":rid,"summary":[],"status":"in_progress"}}),true);
        if let Some(part) = r["summary"].get(0) {
            events.sse("response.reasoning_summary_part.added",json!({"output_index":0,"item_id":rid,"summary_index":0,"part":{"type":"summary_text","text":""}}),true);
            events.sse(
                "response.reasoning_summary_text.delta",
                json!({"output_index":0,"item_id":rid,"summary_index":0,"delta":part["text"]}),
                true,
            );
            if status != "interrupted" {
                events.sse(
                    "response.reasoning_summary_text.done",
                    json!({"output_index":0,"item_id":rid,"summary_index":0,"text":part["text"]}),
                    true,
                );
                events.sse(
                    "response.reasoning_summary_part.done",
                    json!({"output_index":0,"item_id":rid,"summary_index":0,"part":part}),
                    true,
                )
            }
        }
        if status == "interrupted" {
            show_message = false
        } else {
            events.sse(
                "response.output_item.done",
                json!({"output_index":0,"item":r}),
                true,
            )
        }
    }
    if show_message {
        events.sse("response.output_item.added",json!({"output_index":output_index,"item":{
            "id":message_id,"type":"message","role":"assistant","status":"in_progress","content":[]}}),true);
        events.sse(
            "response.content_part.added",
            json!({"output_index":output_index,"content_index":0,"item_id":message_id,
            "part":if refusal{json!({"type":"refusal","refusal":""})}else{json!({"type":"output_text","text":"","annotations":[],"logprobs":[]})}}),
            true,
        );
        for delta in result.parts {
            if refusal {
                events.sse("response.refusal.delta",json!({"output_index":output_index,"content_index":0,"item_id":message_id,"delta":delta}),true);
                continue;
            }
            events.sse(
                "response.output_text.delta",
                json!({"output_index":output_index,"content_index":0,"item_id":message_id,
                "delta":delta,"logprobs":[]}),
                true,
            );
        }
        if status != "interrupted" {
            if refusal {
                events.sse("response.refusal.done",json!({"output_index":output_index,"content_index":0,"item_id":message_id,"refusal":text}),true);
            } else {
                events.sse("response.output_text.done",json!({"output_index":output_index,"content_index":0,"item_id":message_id,"text":text,"logprobs":[]}),true);
            }
            events.sse(
                "response.content_part.done",
                json!({"output_index":output_index,"content_index":0,"item_id":message_id,"part":part}),
                true,
            );
            events.sse(
                "response.output_item.done",
                json!({"output_index":output_index,"item":item}),
                true,
            );
        }
    }
    for (i, c) in result.calls.iter().enumerate() {
        let mut item = c.response();
        item["arguments"] = "".into();
        item["status"] = "in_progress".into();
        events.sse(
            "response.output_item.added",
            json!({"output_index":calls_offset+i,"item":item}),
            true,
        )
    }
    for frag in 0..result
        .calls
        .iter()
        .map(|c| c.fragments.len())
        .max()
        .unwrap_or(0)
    {
        for (i, c) in result.calls.iter().enumerate() {
            if let Some(delta) = c.fragments.get(frag) {
                events.sse(
                    "response.function_call_arguments.delta",
                    json!({"output_index":calls_offset+i,"item_id":c.item,"delta":delta}),
                    true,
                )
            }
        }
    }
    if status != "interrupted" {
        for (i, c) in result.calls.iter().enumerate() {
            events.sse("response.function_call_arguments.done",json!({"output_index":calls_offset+i,"item_id":c.item,"name":c.name,"arguments":c.fragments.concat()}),true);
            events.sse(
                "response.output_item.done",
                json!({"output_index":calls_offset+i,"item":c.response()}),
                true,
            )
        }
        events.sse(
            &format!("response.{status}"),
            json!({"response":response}),
            true,
        )
    }
    Ok(events.reply(result.observation, status, "text/event-stream", commit))
}

fn obj_count(value: &Value) -> usize {
    value
        .as_object()
        .map_or(0, |o| o.keys().filter(|k| k.contains(':')).count())
}
