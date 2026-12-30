//! JSON-RPC binding of the A2A 0.3.0 repair skill.
use super::*;
pub(super) fn card(base: &str) -> Value {
    json!({"protocolVersion":"0.3.0","name":"Repair review","description":"Review a synthetic patch",
        "url":format!("{base}/a2a"),"preferredTransport":"JSONRPC","version":"1.0.0",
        "capabilities":{"streaming":true,"pushNotifications":false},
        "securitySchemes":{"test":{"type":"http","scheme":"bearer"}},"security":[{"test":[]}],
        "defaultInputModes":["text/plain"],"defaultOutputModes":["text/plain"],
        "skills":[{"id":"repair","name":"Repair","description":"Review a virtual repair","tags":["review"],"examples":["repair"]}]})
}
fn status(r: &Run, p: Phase) -> Value {
    let mut s = json!({"state":p});
    if p == Phase::InputRequired {
        s["message"] = json!({"kind":"message","role":"agent","messageId":format!("ask-{}",r.id),"taskId":r.id,
            "contextId":r.parent,"parts":[{"kind":"text","text":"Approve the patch? Reply approve or decline."}]})
    }
    s
}
fn artifact(r: &Run) -> Value {
    json!({"artifactId":r.tool,"name":"sum.ts","parts":[{"kind":"text","text":ARTIFACT}]})
}
fn task(r: &Run, p: Phase) -> Value {
    let mut t = json!({"kind":"task","id":r.id,"contextId":r.parent,"status":status(r,p),"metadata":r.links()});
    if p == Phase::Completed {
        t["artifacts"] = json!([artifact(r)])
    }
    t
}
fn envelope(id: &Value, v: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":v})
}
fn events(r: &Run, id: &Value) -> Vec<Value> {
    let mut out = vec![envelope(id, task(r, Phase::Submitted))];
    for &p in &r.events[1..] {
        if p == Phase::Completed {
            out.push(envelope(id,json!({"kind":"artifact-update","taskId":r.id,"contextId":r.parent,"artifact":artifact(r),"lastChunk":true})));
        }
        out.push(envelope(
            id,
            json!({"kind":"status-update","taskId":r.id,"contextId":r.parent,"status":status(r,p),
            "final":p==r.phase,"metadata":r.links()}),
        ))
    }
    out
}
fn send(lab: &mut Lab, key: u64, now: u64, p: &Value) -> Result<Run> {
    only(p, &["message"])?;
    let m = &p["message"];
    only(
        m,
        &["kind", "messageId", "role", "parts", "contextId", "taskId"],
    )?;
    if m["kind"] != "message"
        || m["role"] != "user"
        || m["parts"].as_array().is_none_or(|a| a.len() != 1)
    {
        return Err(BAD);
    }
    let part = &m["parts"][0];
    if matches!(part["kind"].as_str(), Some("data" | "file")) {
        return Err(Diagnostic("unsupported_content"));
    }
    only(part, &["kind", "text"])?;
    if part["kind"] != "text" {
        return Err(BAD);
    }
    let id = identifier(&m["messageId"])?;
    let target = m.get("taskId").map(identifier).transpose()?;
    if let Some(t) = target {
        let r = lab.lookup(key, t, Peer::A2a, now)?;
        if m["contextId"] != r.parent {
            return Err(CONFLICT);
        }
    } else if m.get("contextId").is_some() {
        return Err(BAD);
    }
    lab.submit(
        key,
        Peer::A2a,
        now,
        id,
        target,
        part["text"].as_str().ok_or(BAD)?,
    )
}

fn rpc(lab: &mut Lab, key: u64, now: u64, v: &Value, cursor: usize) -> Result<Reply> {
    only(v, &["jsonrpc", "id", "method", "params"])?;
    let id = &v["id"];
    let p = &v["params"];
    let method = v["method"].as_str().ok_or(BAD)?;
    if cursor != 0 && method != "tasks/resubscribe" {
        return Err(BAD);
    }
    let r = match method {
        "message/send" | "message/stream" => send(lab, key, now, p)?,
        "tasks/get" | "tasks/cancel" | "tasks/resubscribe" => {
            only(p, &["id"])?;
            let target = identifier(&p["id"])?;
            if method == "tasks/cancel" {
                lab.cancel(key, Peer::A2a, target, now)?
            } else {
                lab.lookup(key, target, Peer::A2a, now)?.clone()
            }
        }
        "tasks/pushNotificationConfig/set"
        | "tasks/pushNotificationConfig/get"
        | "tasks/pushNotificationConfig/list"
        | "tasks/pushNotificationConfig/delete" => return Err(Diagnostic("push_not_supported")),
        _ => return Err(UNSUPPORTED),
    };
    if matches!(method, "message/stream" | "tasks/resubscribe") {
        sse(events(&r, id), cursor)
    } else {
        Ok(json_reply(200, envelope(id, task(&r, r.phase))))
    }
}

pub(super) fn handle(lab: &mut Lab, key: u64, now: u64, v: Value, cursor: usize) -> Reply {
    let id = &v["id"];
    if v["jsonrpc"] != "2.0" || !(id.is_i64() || identifier(id).is_ok()) {
        return json_reply(
            200,
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid request"}}),
        );
    }
    rpc(lab, key, now, &v, cursor).unwrap_or_else(|e| {
        let code = match e {
            STALE => -32001,
            CLOSED if v["method"] == "tasks/cancel" => -32002,
            CLOSED => -32004,
            Diagnostic("push_not_supported") => -32003,
            Diagnostic("unsupported_content") => -32005,
            UNSUPPORTED => -32601,
            CONFLICT => -32010,
            LIMIT => -32000,
            _ => -32602,
        };
        json_reply(
            200,
            json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":e.0}}),
        )
    })
}
