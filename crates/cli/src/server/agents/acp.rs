//! ACP v1 newline-delimited peers. No cwd access, tool launch or child process.
use super::*;
use std::io::{self, BufRead, Write};

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn result(id: &Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}
fn update(r: &Run, data: Value) -> Value {
    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":r.parent,"update":data,"_meta":r.links()}})
}
fn tool(r: &Run) -> Value {
    update(
        r,
        json!({"sessionUpdate":"tool_call","toolCallId":r.tool,"title":"Review virtual repair","kind":"edit","status":"pending",
        "content":[{"type":"diff","path":"/fixture/sum.ts","oldText":"broken","newText":ARTIFACT}]}),
    )
}
fn done(r: &Run) -> Value {
    update(
        r,
        json!({"sessionUpdate":"tool_call_update","toolCallId":r.tool,"status":if r.phase==Phase::Completed{"completed"}else{"failed"}}),
    )
}
#[derive(Default)]
struct Agent {
    ready: bool,
    seen: BTreeSet<String>,
    sessions: BTreeMap<String, Option<Run>>,
    pending: BTreeMap<String, (String, Value)>,
}
impl Agent {
    fn receive(&mut self, v: &Value) -> Result<Vec<Value>> {
        if v["jsonrpc"] != "2.0" {
            return Err(BAD);
        }
        let id = &v["id"];
        let p = &v["params"];
        let Some(method) = v["method"].as_str() else {
            let ticket = identifier(id)?;
            let (session, prompt) = self.pending.get(ticket).ok_or(STALE)?.clone();
            let answer = &v["result"]["outcome"];
            let choice = match (answer["outcome"].as_str(), answer["optionId"].as_str()) {
                (Some("selected"), Some("allow")) => "approve",
                (Some("selected"), Some("deny")) | (Some("cancelled"), None) => "decline",
                _ => return Err(BAD),
            };
            let r = self
                .sessions
                .get_mut(&session)
                .and_then(Option::as_mut)
                .ok_or(STALE)?;
            r.resolve(choice)?;
            self.pending.remove(ticket);
            let mut out = vec![done(r)];
            if r.phase == Phase::Completed {
                out.push(update(r,json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":ARTIFACT}})))
            }
            out.push(result(&prompt, json!({"stopReason":"end_turn"})));
            return Ok(out);
        };
        if method != "session/cancel" {
            if !(id.is_i64() || identifier(id).is_ok()) || !self.seen.insert(id.to_string()) {
                return Err(CONFLICT);
            }
        } else if v.get("id").is_some() {
            return Err(BAD);
        }
        if method == "initialize" {
            if self.ready || p["protocolVersion"] != 1 {
                return Err(BAD);
            }
            self.ready = true;
            return Ok(vec![result(
                id,
                json!({"protocolVersion":1,"agentCapabilities":{"loadSession":true},
                "agentInfo":{"name":"repair","version":"1.0.0"}}),
            )]);
        }
        if !self.ready {
            return Err(BAD);
        }
        if matches!(method, "session/new" | "session/load") {
            if p["cwd"] != "/fixture" || p["mcpServers"] != json!([]) {
                return Err(BAD);
            }
            if method == "session/new" {
                if self.sessions.len() >= 16 {
                    return Err(LIMIT);
                }
                let sid = format!("context-acp-{}", self.sessions.len() + 1);
                self.sessions.insert(sid.clone(), None);
                return Ok(vec![result(id, json!({"sessionId":sid}))]);
            }
            let sid = identifier(&p["sessionId"])?;
            let mut out = vec![];
            if let Some(r) = self.sessions.get(sid).ok_or(STALE)? {
                out.push(tool(r));
                if r.phase.terminal() {
                    out.push(done(r))
                }
            }
            out.push(result(id, json!({})));
            return Ok(out);
        }
        if !matches!(method, "session/prompt" | "session/cancel") {
            return Err(UNSUPPORTED);
        }
        let sid = identifier(&p["sessionId"])?;
        let slot = self.sessions.get_mut(sid).ok_or(STALE)?;
        if method == "session/cancel" {
            let Some(r) = slot.as_mut() else {
                return Ok(vec![]);
            };
            if r.phase.terminal() {
                return Ok(vec![]);
            }
            r.transition(Phase::Canceled)?;
            let (_, pid) = self.pending.remove(&r.tool).ok_or(STALE)?;
            return Ok(vec![
                done(r),
                result(&pid, json!({"stopReason":"cancelled"})),
            ]);
        }
        if slot.is_some() {
            return Err(CLOSED);
        }
        if p["prompt"] != json!([{"type":"text","text":"repair"}]) {
            return Err(BAD);
        }
        let mut r = Run::new(sid.trim_start_matches("context-").into(), Peer::Acp, 0, 0);
        r.review()?;
        let permission = request(
            json!(r.tool),
            "session/request_permission",
            json!({"sessionId":sid,"toolCall":{"toolCallId":r.tool},
            "options":[{"optionId":"allow","name":"Accept","kind":"allow_once"},{"optionId":"deny","name":"Decline","kind":"reject_once"}]}),
        );
        self.pending
            .insert(r.tool.clone(), (sid.into(), id.clone()));
        let out = vec![
            update(
                &r,
                json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Review proposed patch"}}),
            ),
            tool(&r),
            permission,
        ];
        *slot = Some(r);
        Ok(out)
    }
}

struct Client {
    choice: &'static str,
    session: String,
    tool: String,
    phase: u8,
}
impl Client {
    fn receive(&mut self, v: &Value) -> Result<Vec<Value>> {
        if v["jsonrpc"] != "2.0" || v.get("error").is_some() {
            return Err(BAD);
        }
        let p = &v["params"];
        match (self.phase, v["method"].as_str()) {
            (0, None) if v["id"] == 1 && v["result"]["protocolVersion"] == 1 => {
                self.phase = 1;
                Ok(vec![request(
                    json!(2),
                    "session/new",
                    json!({"cwd":"/fixture","mcpServers":[]}),
                )])
            }
            (1, None) if v["id"] == 2 => {
                self.session = identifier(&v["result"]["sessionId"])?.into();
                self.phase = 2;
                Ok(vec![request(
                    json!(3),
                    "session/prompt",
                    json!({"sessionId":self.session,"prompt":[{"type":"text","text":"repair"}]}),
                )])
            }
            (2..=4, Some("session/update")) if p["sessionId"] == self.session => {
                let u = &p["update"];
                match u["sessionUpdate"].as_str() {
                    Some("agent_message_chunk") => {}
                    Some("tool_call")
                        if self.phase == 2
                            && self.tool.is_empty()
                            && u["kind"] == "edit"
                            && u["content"]
                                == json!([{"type":"diff","path":"/fixture/sum.ts","oldText":"broken","newText":ARTIFACT}]) =>
                    {
                        self.tool = identifier(&u["toolCallId"])?.into();
                    }
                    Some("tool_call_update")
                        if self.phase == 3
                            && u["toolCallId"] == self.tool
                            && u["status"]
                                == if self.choice == "allow" {
                                    "completed"
                                } else {
                                    "failed"
                                } =>
                    {
                        self.phase = 4
                    }
                    _ => return Err(BAD),
                }
                Ok(vec![])
            }
            (2, Some("session/request_permission"))
                if !self.tool.is_empty()
                    && p["sessionId"] == self.session
                    && p["toolCall"]["toolCallId"] == self.tool =>
            {
                only(&p["toolCall"], &["toolCallId"])?;
                let options = p["options"].as_array().ok_or(BAD)?;
                let mut ids = BTreeSet::new();
                for option in options {
                    if !ids.insert(identifier(&option["optionId"])?) {
                        return Err(CONFLICT);
                    }
                }
                let kind = if self.choice == "allow" {
                    "allow_once"
                } else {
                    "reject_once"
                };
                if !options
                    .iter()
                    .any(|o| o["optionId"] == self.choice && o["kind"] == kind)
                    || !(v["id"].is_i64() || identifier(&v["id"]).is_ok())
                {
                    return Err(BAD);
                }
                self.phase = 3;
                Ok(vec![result(
                    &v["id"],
                    json!({"outcome":{"outcome":"selected","optionId":self.choice}}),
                )])
            }
            (4, None) if v["id"] == 3 && v["result"]["stopReason"] == "end_turn" => {
                self.phase = 5;
                Ok(vec![])
            }
            _ => Err(UNSUPPORTED),
        }
    }
}
pub fn stdio(args: &[String]) -> Result<()> {
    let choice = match args {
        [m] if m == "agent" => None,
        [m, c] if m == "client" && c == "--allow" => Some("allow"),
        [m, c] if m == "client" && c == "--deny" => Some("deny"),
        _ => return Err(Diagnostic("acp_options")),
    };
    let mut client = Client {
        choice: choice.unwrap_or("deny"),
        session: String::new(),
        tool: String::new(),
        phase: 0,
    };
    let mut agent = Agent::default();
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut emit = |v: Value| {
        writeln!(out, "{v}")
            .and_then(|_| out.flush())
            .map_err(|_| Diagnostic("acp_io"))
    };
    if choice.is_some() {
        emit(request(
            json!(1),
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{}}),
        ))?
    }
    for _ in 0..256 {
        use std::io::Read;
        let mut line = vec![];
        if (&mut input)
            .take(16385)
            .read_until(b'\n', &mut line)
            .map_err(|_| BAD)?
            == 0
        {
            return if choice.is_none() && agent.pending.is_empty() {
                Ok(())
            } else {
                Err(Diagnostic("acp_interrupted"))
            };
        }
        if line.len() > 16384 || line.last() != Some(&b'\n') {
            return Err(BAD);
        }
        let v = decode(&line, Format::Json)?;
        if choice.is_some() {
            for msg in client.receive(&v)? {
                emit(msg)?
            }
            if client.phase == 5 {
                return Ok(());
            }
        } else {
            match agent.receive(&v) {
                Ok(messages) => {
                    for msg in messages {
                        emit(msg)?
                    }
                }
                Err(e) if v.get("method").is_some() && v.get("id").is_some() => {
                    let id = if v["id"].is_i64() || identifier(&v["id"]).is_ok() {
                        v["id"].clone()
                    } else {
                        Value::Null
                    };
                    emit(
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":if e==UNSUPPORTED{-32601}else{-32602},"message":e.0}}),
                    )?
                }
                Err(_) => {}
            }
        }
    }
    Err(LIMIT)
}
