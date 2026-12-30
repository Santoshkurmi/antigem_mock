//! Authenticated access to key-scoped in-memory trees only.
use super::{
    State,
    auth::Grant,
    routes::{Reply, error, json_reply},
};
use mock_core::{
    Diagnostic, Format, Result, decode, parse,
    project::{Diff, Fixture, Key, Request},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Example,
    Open { key: Key, fixture: Fixture },
    Apply { key: Key, request: Request },
    Discard { key: Key, expected: u64 },
    Verify { fixture: Fixture, diff: Diff },
}
fn reply(result: Result<Value>) -> Reply {
    match result {
        Ok(v) => json_reply(200, v),
        Err(Diagnostic(code)) => error(
            match code {
                "virtual_permission" => 403,
                "unknown_project" | "virtual_not_found" | "unknown_command_fixture" => 404,
                "virtual_unavailable" => 503,
                "project_quota" => 507,
                "project_reply_lost" => 504,
                "retired_project"
                | "project_conflict"
                | "operation_conflict"
                | "patch_context"
                | "stale_preimage"
                | "directory_not_empty" => 409,
                _ => 400,
            },
            code,
        ),
    }
}
pub(super) fn dispatch(s: &State, g: &Grant, body: &[u8]) -> Reply {
    let Ok(scope) = super::toolbox::scope(g) else {
        return error(400, "project_scope_required");
    };
    let key = Key {
        key_id: g.id,
        run: scope.run,
    };
    reply(parse(body, Format::Json).and_then(|request| {
        s.projects
            .lock()
            .unwrap()
            .apply(&key, Some(&scope.actor), request)
    }))
}
pub(super) fn control(s: &State, method: &str, bytes: &[u8]) -> Reply {
    if method == "GET" {
        return json_reply(200, s.projects.lock().unwrap().list());
    }
    reply(
        parse::<Control>(bytes, Format::Json).and_then(|op| match op {
            Control::Example => decode(
                include_bytes!("../../../../examples/project.json"),
                Format::Json,
            ),
            Control::Open { key, fixture } => {
                if !s.keys.lock().unwrap().is_live(key.key_id) {
                    return Err(Diagnostic("invalid_key_id"));
                }
                s.projects.lock().unwrap().open(key, fixture)
            }
            Control::Apply { key, request } => {
                s.projects.lock().unwrap().apply(&key, None, request)
            }
            Control::Discard { key, expected } => {
                s.projects.lock().unwrap().discard(&key, expected)
            }
            Control::Verify { fixture, diff } => diff.verify(fixture),
        }),
    )
}
