use super::*;

pub(super) fn ui(lab: &Lab, key: u64, now: u64, path: &str, cursor: usize) -> Result<Reply> {
    let id = path.strip_prefix("/ag-ui/runs/").ok_or(UNSUPPORTED)?;
    let r = lab
        .runs
        .get(id)
        .filter(|r| r.key == key && r.expires > now)
        .ok_or(STALE)?;
    let mut events = vec![
        json!({"type":"RUN_STARTED","threadId":r.parent,"runId":r.id}),
        json!({"type":"STEP_STARTED","stepName":r.step}),
        json!({"type":"TOOL_CALL_START","toolCallId":r.tool,"toolCallName":"propose_patch"}),
        json!({"type":"TOOL_CALL_ARGS","toolCallId":r.tool,"delta":"{}"}),
        json!({"type":"TOOL_CALL_END","toolCallId":r.tool}),
        json!({"type":"CUSTOM","name":"approval_required","value":r.links()}),
    ];
    if r.phase.terminal() {
        if r.phase == Phase::Completed {
            events.push(json!({"type":"TOOL_CALL_RESULT","toolCallId":r.tool,"messageId":format!("result-{}",r.id),"content":ARTIFACT,"role":"tool"}));
            events.push(json!({"type":"STEP_FINISHED","stepName":r.step}));
            events.push(json!({"type":"RUN_FINISHED","threadId":r.parent,"runId":r.id}));
        } else {
            events.push(
                json!({"type":"RUN_ERROR","message":"Review did not complete","code":r.phase}),
            )
        }
    }
    sse(events, cursor)
}

// This simulator profile has its own lifecycle. It cannot resolve A2A tasks.
pub(super) fn managed(
    lab: &mut Lab,
    key: u64,
    now: u64,
    path: &str,
    method: &str,
    v: Value,
    cursor: usize,
) -> Result<Reply> {
    let path = path.strip_prefix("/managed/v1/").ok_or(UNSUPPORTED)?;
    if cursor > 0 && !(method == "GET" && path.ends_with("/events")) {
        return Err(BAD);
    }
    let run = match (method, path.split('/').collect::<Vec<_>>().as_slice()) {
        ("POST", ["sessions"]) => {
            only(&v, &["request_id", "agent", "input"])?;
            if v["agent"] != "reviewer" {
                return Err(UNSUPPORTED);
            }
            lab.submit(
                key,
                Peer::Managed,
                now,
                identifier(&v["request_id"])?,
                None,
                v["input"].as_str().ok_or(BAD)?,
            )?
        }
        ("POST", ["sessions", id, "input"]) => {
            only(&v, &["request_id", "tool", "decision"])?;
            let r = lab.lookup(key, id, Peer::Managed, now)?;
            if v["tool"] != r.tool {
                return Err(CONFLICT);
            }
            lab.submit(
                key,
                Peer::Managed,
                now,
                identifier(&v["request_id"])?,
                Some(id),
                v["decision"].as_str().ok_or(BAD)?,
            )?
        }
        ("POST", ["sessions", id, "interrupt"]) => {
            only(&v, &[])?;
            lab.cancel(key, Peer::Managed, id, now)?
        }
        ("GET", ["sessions", id]) => lab.lookup(key, id, Peer::Managed, now)?.clone(),
        ("GET", ["sessions", id, "events"]) => {
            let r = lab.lookup(key, id, Peer::Managed, now)?;
            return sse(
                r.events
                    .iter()
                    .map(|phase| json!({"type":"session.status","state":phase,"links":r.links()}))
                    .collect(),
                cursor,
            );
        }
        _ => return Err(UNSUPPORTED),
    };
    Ok(json_reply(
        200,
        json!({"version":"mock-managed/v1","session_id":run.id,"state":run.phase,"links":run.links(),
        "output":(run.phase==Phase::Completed).then_some(ARTIFACT)}),
    ))
}
