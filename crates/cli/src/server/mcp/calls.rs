use super::*;
use mock_core::toolbox::Proposal;

fn text_result(text: &str, failed: bool) -> Value {
    json!({"content":[{"type":"text","text":text}],"isError":failed})
}
fn rpc_error(id: &Value, e: Diagnostic) -> Answer {
    match e.0 {
        "tool_limit" => problem(id, -32000, "Tool capacity reached"),
        "tool_not_offered" | "tools_not_configured" => problem(id, -32602, "Tool unavailable"),
        _ => problem(id, -32602, "Invalid arguments or stale tool"),
    }
}
fn prepare(
    s: &State,
    peer: &Peer,
    name: &str,
    params: &Value,
    args: Value,
) -> Result<(String, Value)> {
    let mut registry = s.toolbox.lock().unwrap();
    let d = registry.inventory()?.get(&peer.tenant, name)?;
    if d.name != name || !methods::visible(d, peer) {
        return Err(Diagnostic("tool_not_offered"));
    }
    let rev = d.revision;
    if params["_meta"]
        .get("io.antigem/catalog")
        .is_some_and(|n| n.as_u64() != Some(registry.revision()))
        || params["_meta"]
            .get("io.antigem/revision")
            .is_some_and(|n| n.as_u64() != Some(rev))
    {
        return Err(BAD);
    }
    d.prepare(&args)?;
    let now = s.clock.now();
    let offer = registry.act(&peer.tenant, Command::Discover { ttl_ms: 30000 }, now)?;
    let call_id = random_id("mcp_")?;
    let request = Proposal {
        offer: offer["offer"].as_u64().ok_or(BAD)?,
        revision: rev,
        turn: 1,
        call_id: call_id.clone(),
        tool: name.to_string(),
        arguments: args,
        timeout_ms: 20000,
    };
    let row = registry.act(&peer.tenant, Command::Propose { request }, now)?;
    Ok((call_id, row))
}

pub(super) fn call(s: &Arc<State>, peer: Peer, id: &Value, params: &Value) -> Answer {
    let Some(name) = params["name"].as_str().filter(|v| valid(v)) else {
        return problem(id, -32602, "Tool name required");
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !args.is_object() || args.to_string().len() > 8192 {
        return problem(id, -32602, "Invalid tool arguments");
    }
    if matches!(name, methods::ASK | methods::SAMPLE) {
        if args != json!({}) {
            return problem(id, -32602, "No input arguments expected");
        }
        return interactive(s, peer, id, params, name);
    }
    if params.get("inputResponses").is_some() || params.get("requestState").is_some() {
        return problem(id, -32602, "Unexpected input response");
    }
    let Some(ticket) = rpc::Ticket::take(s, &peer, id, params) else {
        return problem(id, -32600, "Duplicate id or active token");
    };
    let (call_id, row) = match prepare(s, &peer, name, params, args) {
        Ok(v) => v,
        Err(e) => return rpc_error(id, e),
    };
    let (tx, answer) = Answer::stream();
    let id = id.clone();
    let token = params["_meta"].get("progressToken").cloned();
    tokio::spawn(execute(ticket, peer, id, token, call_id, row, tx));
    answer
}
async fn execute(
    ticket: rpc::Ticket,
    peer: Peer,
    id: Value,
    token: Option<Value>,
    call_id: String,
    mut row: Value,
    tx: Channel,
) {
    let s = &ticket.s;
    let act = |op| {
        s.toolbox
            .lock()
            .unwrap()
            .act(&peer.tenant, op, s.clock.now())
    };
    let start = Instant::now();
    let mut seen = 0;
    let mut progress = 0u64;
    if peer.log {
        let _ = tx.try_send(Packet::Json(message()));
    }
    loop {
        if ticket.canceled() || tx.is_closed() || !peer.authorized(s) || start.elapsed() > INPUT_TTL
        {
            let _ = act(Command::Cancel {
                call_id: call_id.clone(),
            });
            if !ticket.canceled() && !tx.is_closed() {
                let _ = tx.try_send(Packet::Json(failure(
                    &id,
                    -32000,
                    "Access changed or request expired",
                )));
            }
            return;
        }
        if let Some(token) = &token {
            for event in row["events"].as_array().into_iter().flatten().skip(seen) {
                seen += 1;
                if matches!(
                    event["stage"].as_str(),
                    Some("progress" | "hosted_progress" | "awaiting_approval")
                ) {
                    progress += 1;
                    let data = json!({"progressToken":token,"progress":progress,"message":event["text"].as_str().unwrap_or("Awaiting approval")});
                    if tx
                        .try_send(Packet::Json(notify("notifications/progress", data)))
                        .is_err()
                    {
                        let _ = act(Command::Cancel {
                            call_id: call_id.clone(),
                        });
                        return;
                    }
                }
            }
        }
        let next = match row["stage"].as_str() {
            Some("granted") => Command::Invoke {
                call_id: call_id.clone(),
            },
            Some("approval" | "running") => {
                tokio::select! {_=tx.closed()=>{let _=act(Command::Cancel{call_id:call_id.clone()});return},
                _=tokio::time::sleep(POLL)=>{}}
                if ticket.canceled() || !peer.authorized(s) {
                    continue;
                }
                Command::Poll {
                    call_id: call_id.clone(),
                }
            }
            Some("completed" | "failed") => {
                let receipt = &row["receipt"];
                let data = receipt["content"].clone();
                let mut result = text_result(
                    data.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| data.to_string())
                        .as_str(),
                    receipt["ok"] != true,
                );
                if data.is_object() && receipt["ok"] == true {
                    result["structuredContent"] = data;
                }
                result["_meta"] =
                    json!({"io.antigem/result":receipt["result_id"],"io.antigem/synthetic":true});
                // Transport acceptance cannot prove that a client consumed the reply.
                let _ = tx.try_send(Packet::Json(success(&id, result, peer.modern)));
                return;
            }
            _ => {
                let reason = match row["stage"].as_str() {
                    Some("denied") => "Operator denied the call",
                    Some("unknown") => "Unverified delivery, reconcile the receipt",
                    _ => "Synthetic tool is no longer available",
                };
                let _ = tx.try_send(Packet::Json(success(
                    &id,
                    text_result(reason, true),
                    peer.modern,
                )));
                return;
            }
        };
        match act(next) {
            Ok(v) => row = v,
            Err(_) => {
                let _ = tx.try_send(Packet::Json(success(
                    &id,
                    text_result("No verified tool receipt", true),
                    peer.modern,
                )));
                return;
            }
        }
    }
}

fn embedded(sampling: bool) -> Value {
    if sampling {
        json!({"method":"sampling/createMessage","params":{"messages":[{"role":"user","content":{"type":"text","text":"Return a synthetic local example."}}],"maxTokens":32}})
    } else {
        json!({"method":"elicitation/create","params":{"mode":"form","message":"Supply an invented fixture label.",
          "requestedSchema":{"type":"object","properties":{"label":{"type":"string","maxLength":64}},"required":["label"]}}})
    }
}
fn validate_input(sampling: bool, value: &Value) -> bool {
    if value.to_string().len() > MAX_INPUT_RESPONSE
        || mock_core::pack::sensitive(&value.to_string())
    {
        return false;
    }
    if sampling {
        value["role"] == "assistant"
            && value["model"].is_string()
            && value["content"]["type"] == "text"
            && value["content"]["text"].is_string()
    } else {
        matches!(value["action"].as_str(), Some("decline" | "cancel"))
            || value["action"] == "accept" && value["content"]["label"].as_str().is_some_and(valid)
    }
}
fn input_result(id: &Value, sampling: bool, value: &Value, modern: bool) -> Value {
    if !validate_input(sampling, value) {
        return failure(id, -32602, "Invalid or sensitive client result");
    }
    let received = sampling || value["action"] == "accept";
    success(
        id,
        text_result(
            if received {
                "Synthetic input received"
            } else {
                "Input declined"
            },
            !received,
        ),
        modern,
    )
}
fn interactive(s: &Arc<State>, peer: Peer, id: &Value, p: &Value, name: &str) -> Answer {
    let sampling = name == methods::SAMPLE;
    let enabled = if sampling {
        peer.policy.sampling
    } else {
        peer.policy.elicitation
    };
    if !enabled {
        return problem(id, -32602, "Tool unavailable");
    }
    let supported = if sampling {
        peer.caps.sampling
    } else {
        peer.caps.elicitation
    };
    if !supported {
        let mut v = failure(id, -32021, "Missing required client capability");
        let required = if sampling {
            json!({"sampling":{}})
        } else {
            json!({"elicitation":{"form":{}}})
        };
        v["error"]["data"] = json!({"requiredCapabilities":required});
        return Answer::one(v).code(if peer.modern { 400 } else { 200 });
    }
    let binding = peer.ident(&json!([name, peer.epoch]));
    if peer.modern && (p.get("inputResponses").is_some() || p.get("requestState").is_some()) {
        let Some(key) = p["requestState"].as_str() else {
            return problem(id, -32602, "Missing input state");
        };
        let mut hub = s.mcp.lock().unwrap();
        if hub
            .inputs
            .get(key)
            .is_none_or(|v| v.binding != binding || v.channel.is_some())
        {
            return problem(id, -32602, "Unknown input state");
        }
        if p["inputResponses"].to_string().len() > MAX_INPUT_RESPONSE {
            return problem(id, -32602, "Client result too large").code(413);
        }
        if p["inputResponses"]
            .as_object()
            .is_none_or(|r| r.len() != 1 || !r.contains_key("sample"))
        {
            return problem(id, -32602, "Invalid input response");
        }
        hub.inputs.remove(key);
        return Answer::one(input_result(
            id,
            sampling,
            &p["inputResponses"]["sample"],
            true,
        ));
    }
    if s.mcp.lock().unwrap().inputs.len() >= 64 {
        return problem(id, -32000, "Input limit").code(429);
    }
    let Ok(token) = random_id("input_") else {
        return Answer::empty(503);
    };
    let expires = Instant::now() + INPUT_TTL;
    let mut request = embedded(sampling);
    if peer.modern {
        s.mcp.lock().unwrap().inputs.insert(
            token.clone(),
            Pending {
                expires,
                binding,
                channel: None,
            },
        );
        return Answer::one(success(
            id,
            json!({"resultType":"input_required","inputRequests":{"sample":request},"requestState":token}),
            true,
        ));
    }
    let Some(ticket) = rpc::Ticket::take(s, &peer, id, p) else {
        return problem(id, -32600, "Duplicate request");
    };
    let (result, mut wait) = oneshot::channel();
    let channel_id = peer.ident(&json!(token));
    s.mcp.lock().unwrap().inputs.insert(
        channel_id.clone(),
        Pending {
            expires,
            binding,
            channel: Some(result),
        },
    );
    request["id"] = token.into();
    request["jsonrpc"] = "2.0".into();
    let (tx, answer) = Answer::stream();
    let _ = tx.try_send(Packet::Json(request));
    let id = id.clone();
    tokio::spawn(async move {
        loop {
            if ticket.canceled() || tx.is_closed() {
                break;
            }
            if !peer.authorized(&ticket.s) || Instant::now() >= expires {
                let _ = tx.try_send(Packet::Json(failure(&id, -32000, "Input expired")));
                break;
            }
            tokio::select! {
                response=&mut wait=>{
                    if let Ok(value)=response{let _=tx.try_send(Packet::Json(input_result(&id,sampling,&value,false)));}
                    break
                }
                _=tokio::time::sleep(POLL)=>()
            }
        }
        ticket.s.mcp.lock().unwrap().inputs.remove(&channel_id);
    });
    answer
}
pub(super) fn deliver(hub: &mut Hub, peer: &Peer, id: &Value, body: &Value) -> Answer {
    if body.to_string().len() > MAX_INPUT_RESPONSE {
        return Answer::empty(413);
    }
    let key = peer.ident(id);
    let Some(input) = hub.inputs.remove(&key) else {
        return Answer::empty(400);
    };
    let Some(tx) = input.channel else {
        return Answer::empty(400);
    };
    let _ = tx.send(body["result"].clone());
    Answer::empty(202)
}
