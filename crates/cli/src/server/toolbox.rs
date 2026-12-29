//! The data peer can propose and poll. Only the control listener may approve,
//! install handlers or reconcile a receipt after an ambiguous acknowledgment.
use super::{
    State,
    auth::Grant,
    routes::{Reply, error, json_reply},
};
use mock_core::{
    Diagnostic, Format, Result, parse,
    toolbox::{Command, Control, Scope},
};
use serde_json::Value;

pub(super) fn scope(g: &Grant) -> Result<Scope> {
    let scope = Scope {
        key_id: g.id,
        actor: g.hints.actor.clone().unwrap_or_default(),
        run: g.hints.run.clone().unwrap_or_default(),
    };
    scope.check()?;
    Ok(scope)
}

fn response(result: Result<Value>) -> Reply {
    match result {
        Ok(v) => json_reply(200, v),
        Err(Diagnostic(code)) => error(
            match code {
                "binding_mismatch" | "permission_required" | "tool_not_offered" => 403,
                "unknown_tool_call" | "tools_not_configured" => 404,
                "acknowledgment_lost" => 504,
                "tool_limit" => 429,
                "expired_offer"
                | "tool_state_conflict"
                | "receipt_mismatch"
                | "stale_tool_revision"
                | "missing_receipt" => 409,
                _ => 400,
            },
            code,
        ),
    }
}
pub(super) fn settle(s: &State) {
    let keys = s.keys.lock().unwrap();
    let mut world = s.toolbox.lock().unwrap();
    let now = s.clock.now();
    for key in world.live_keys() {
        if !keys.is_live(key) {
            world.revoke(key, now)
        }
    }
    world.advance(now)
}
pub(super) fn dispatch(s: &State, g: &Grant, body: &[u8]) -> Reply {
    let Ok(scope) = scope(g) else {
        return error(400, "tool_scope_required");
    };
    settle(s);
    response(
        parse::<Command>(body, Format::Json)
            .and_then(|op| s.toolbox.lock().unwrap().act(&scope, op, s.clock.now())),
    )
}
pub(super) fn control(s: &State, method: &str, body: &[u8]) -> Reply {
    settle(s);
    if method == "GET" {
        return json_reply(200, s.toolbox.lock().unwrap().overview(s.clock.now()));
    }
    response(
        parse::<Control>(body, Format::Json)
            .and_then(|op| s.toolbox.lock().unwrap().control(op, s.clock.now())),
    )
}
