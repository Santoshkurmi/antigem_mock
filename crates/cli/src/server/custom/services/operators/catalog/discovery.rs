//! Task and scope discovery never grants access or reads application data.
use super::super::{INVALID, Result, permission};
use super::{Profile, Tool, schema};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const HOST: [&str; 9] = [
    "reveal",
    "client_target_decide",
    "client_target_halt",
    "script_decide",
    "script_disable",
    "action_decide",
    "action_reconcile",
    "action_disable",
    "trace_decide",
];
const TASKS: [&str; 5] = ["understand", "design", "test", "operate", "share"];
const PREFIX: &str = "antigem://operator/";
const MIME: &str = "application/json";

pub fn trusted(action: &str) -> bool {
    matches!(
        action,
        "compat_start"
            | "compat_ticket"
            | "compat_play"
            | "compat_stop"
            | "documents_check"
            | "grpc_start"
            | "grpc_ticket"
            | "grpc_play"
            | "grpc_stop"
            | "graphql_run"
            | "mqtt_start"
            | "mqtt_stop"
            | "mqtt_ticket"
            | "mqtt_snapshot"
            | "mqtt_purge"
            | "mqtt_restore"
            | "peer_permit"
    )
}

pub fn approval(action: &str) -> bool {
    matches!(
        action,
        "git_init"
            | "git_branch"
            | "git_commit"
            | "git_restore"
            | "sync_select"
            | "sync_apply"
            | "sync_disconnect"
            | "restore"
            | "purge_uploads"
            | "trace_purge"
            | "data_migrate"
            | "data_maintain"
            | "data_manage"
            | "project_recover"
            | "reference_restore"
            | "handoff_restore"
            | "revoke_issuer"
    )
}

fn introduced(action: &str) -> &'static str {
    match action {
        "activate" | "drain" | "import" | "preview" | "restore" | "status" => "M50",
        "project_capabilities"
        | "project_clone"
        | "project_create"
        | "project_draft"
        | "project_open"
        | "project_read"
        | "project_recover"
        | "project_save"
        | "project_validate" => "M50A",
        "identities" | "provision" | "revoke" | "revoke_issuer" => "M51A",
        "attachments" | "purge_uploads" => "M51B",
        "cases" | "openapi_export" | "openapi_import" | "validate" => "M51C",
        "data_call" | "data_manage" | "data_status" => "M52",
        "capture" | "intervene" | "queue" | "templates" => "M52A",
        "data_export" | "data_maintain" | "data_migrate" => "M52B",
        "socket_control" | "socket_status" => "M53",
        "client_cancel"
        | "client_clear"
        | "client_compare"
        | "client_history"
        | "client_preview"
        | "client_result"
        | "client_send"
        | "client_ws_assert"
        | "client_ws_close"
        | "client_ws_open"
        | "client_ws_pause"
        | "client_ws_preview"
        | "client_ws_reconnect"
        | "client_ws_send"
        | "client_ws_state" => "M54",
        "client_collection_bind"
        | "client_collection_cancel"
        | "client_collection_compare"
        | "client_collection_export"
        | "client_collection_list"
        | "client_collection_rerun"
        | "client_collection_resume"
        | "client_collection_run"
        | "client_collection_status"
        | "client_collection_template"
        | "client_collection_unbind"
        | "client_collection_validate" => "M54A",
        "client_exchange_accept"
        | "client_exchange_begin"
        | "client_exchange_cancel"
        | "client_exchange_export"
        | "client_exchange_formats"
        | "client_exchange_rollback"
        | "client_exchange_source"
        | "client_exchange_status"
        | "client_exchange_step" => "M54B",
        "client_target_preview"
        | "client_target_request"
        | "client_target_result"
        | "client_target_revoke"
        | "client_target_send"
        | "client_target_status"
        | "client_target_stop" => "M54C",
        "flow_cancel" | "flow_debug" | "flow_edit" | "flow_scaffold" | "flow_status" => "M54D",
        "journey_begin" | "journey_compare" | "journey_control" | "journey_execute"
        | "journey_fork" | "journey_status" => "M55",
        "job_clock" | "job_command" | "job_delivery" | "job_replay" | "job_status" => "M55A",
        "script_cancel" | "script_export" | "script_result" | "script_review" | "script_revoke"
        | "script_status" | "script_test" => "M55B",
        "action_answer" | "action_cancel" | "action_define" | "action_invoke" | "action_result"
        | "action_review" | "action_revoke" | "action_status" => "M55C",
        "client_suite_boundary"
        | "client_suite_cancel"
        | "client_suite_report"
        | "client_suite_restore"
        | "client_suite_run"
        | "client_suite_status"
        | "client_suite_template"
        | "client_suite_validate" => "M56",
        "trace_cancel" | "trace_compare" | "trace_export" | "trace_extract" | "trace_infer"
        | "trace_inspect" | "trace_next" | "trace_play" | "trace_play_bundle" | "trace_purge"
        | "trace_review" | "trace_status" | "trace_stop" | "trace_summary" => "M56A",
        "client_suite_compare" => "M56B",
        "io_ask" | "io_client" | "io_control" | "io_send" | "io_status" => "M57",
        "peer_client" | "peer_permit" | "peer_start" | "peer_status" | "peer_stop" => "M57A",
        "mqtt_play" | "mqtt_purge" | "mqtt_restore" | "mqtt_snapshot" | "mqtt_start"
        | "mqtt_status" | "mqtt_stop" | "mqtt_ticket" => "M57B",
        "graphql_inspect" | "graphql_run" | "graphql_status" => "M57C",
        "grpc_play" | "grpc_start" | "grpc_status" | "grpc_stop" | "grpc_ticket" => "M57D",
        "documents_check" | "documents_status" => "M57E",
        "compat_play" | "compat_start" | "compat_status" | "compat_stop" | "compat_ticket" => {
            "M57F"
        }
        "reference_cancel" | "reference_commit" | "reference_prepare" | "reference_read"
        | "reference_restore" | "reference_status" | "reference_try" => "M59",
        "handoff_cancel" | "handoff_commit" | "handoff_prepare" | "handoff_read"
        | "handoff_restore" | "handoff_status" => "M60",
        "git_branch" | "git_cancel" | "git_commit" | "git_file" | "git_init" | "git_plan"
        | "git_restore" | "git_stage" | "git_status" => "M61",
        "sync_apply" | "sync_cancel" | "sync_disconnect" | "sync_fetch" | "sync_file"
        | "sync_prepare" | "sync_select" | "sync_status" => "M62",
        _ => "unknown",
    }
}

pub const PRESETS: [&str; 5] = ["inspector", "designer", "tester", "runner", "publisher"];
pub fn preset(role: &str) -> Result<BTreeSet<String>> {
    let names: &[&str] = match role {
        "inspector" => &[
            "status",
            "project_capabilities",
            "templates",
            "reference_status",
            "git_status",
            "flow_status",
        ],
        "designer" => &[
            "status",
            "templates",
            "preview",
            "validate",
            "cases",
            "activate",
            "project_create",
            "project_clone",
            "project_open",
            "project_read",
            "project_draft",
            "project_save",
            "project_validate",
            "reference_prepare",
            "reference_commit",
            "reference_read",
            "reference_status",
            "git_status",
            "git_plan",
            "git_stage",
            "git_file",
            "git_commit",
            "git_cancel",
            "git_restore",
        ],
        "tester" => &[
            "status",
            "preview",
            "project_validate",
            "client_suite_template",
            "client_suite_validate",
            "client_suite_run",
            "client_suite_compare",
            "client_suite_status",
            "client_suite_restore",
            "client_suite_cancel",
            "client_suite_report",
        ],
        "runner" => &[
            "status",
            "templates",
            "project_validate",
            "client_collection_validate",
            "client_collection_run",
            "client_collection_status",
            "client_collection_cancel",
            "client_collection_bind",
            "client_collection_unbind",
        ],
        "publisher" => &[
            "sync_status",
            "sync_file",
            "sync_fetch",
            "sync_prepare",
            "sync_apply",
            "sync_cancel",
        ],
        _ => return Err(INVALID),
    };
    Ok(names.iter().map(|s| (*s).into()).collect())
}

fn roles(tools: &[Tool]) -> Value {
    let mut roles = json!({});
    for key in PRESETS {
        let mut keys = preset(key).expect("static preset");
        keys.retain(|action| tools.iter().any(|t| t.0 == action));
        if !keys.is_empty() {
            roles[key] = json!(keys)
        }
    }
    roles
}

fn task(key: &str) -> &'static str {
    match permission(key) {
        Some("read") => "understand",
        Some("draft") => "design",
        Some("test") => "test",
        Some("git" | "sync" | "export") => "share",
        _ if key.starts_with("client_") => "test",
        _ if key.starts_with("project_") => "design",
        _ => "operate",
    }
}

// Examples fill required fields only. Nested application objects need a real
// project, and fresh revisions and review digests must come from the server.
fn example(s: &Value) -> Value {
    if let Some(v) = s.get("const").or_else(|| s["enum"].get(0)) {
        return v.clone();
    }
    match s["type"].as_str() {
        Some("integer" | "number") => s.get("minimum").cloned().unwrap_or(json!(0)),
        Some("boolean") => json!(false),
        Some("object") => {
            let mut args = json!({});
            for key in s["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                args[key] = match key {
                    "slot" => json!("shop"),
                    "reviewed" | "review" => json!("REVIEW_DIGEST"),
                    _ => example(&s["properties"][key]),
                };
            }
            args
        }
        Some("array") => json!([example(&s["items"])]),
        _ => json!("example"),
    }
}

// These are open result schemas. Each handler can add fields based on the
// selected profile and operation. A failed command uses the error schema.
pub fn output(key: &str) -> Value {
    let fields: &[(&str, &str)] = match key {
        "status" => &[
            ("revision", "integer"),
            ("features", "array"),
            ("limits", "object"),
        ],
        "templates" => &[("project", "object")],
        "project_draft" => &[
            ("impact", "array"),
            ("validation", "object"),
            ("review", "string"),
        ],
        "project_validate" => &[("passed", "boolean"), ("cases", "array")],
        "project_open" => &[("project", "object"), ("summary", "object")],
        "project_read" => &[("revision", "integer")],
        "project_create" | "project_save" | "project_clone" => {
            &[("revision", "integer"), ("digest", "string")]
        }
        "queue" => &[("items", "array")],
        "preview" => &[("review", "string")],
        "activate" | "restore" | "drain" => &[("revision", "integer")],
        "git_commit" => &[("commit", "string")],
        "git_plan" => &[("plan", "string"), ("paths", "array")],
        "git_stage" => &[("stage", "object")],
        "sync_fetch" => &[("observed", "object")],
        "sync_prepare" => &[("pending", "object")],
        "client_suite_run" | "client_collection_run" => &[("id", "integer")],
        "client_suite_status" | "client_collection_status" => &[("state", "string")],
        "reference_prepare" | "handoff_prepare" => &[("staged", "object")],
        _ => &[],
    };
    let mut s = json!({"type":"object","properties":{},"additionalProperties":true});
    for (field, kind) in fields {
        s["properties"][field] = json!({"type":kind})
    }
    s
}

fn entry((key, effect): Tool) -> Value {
    let input = schema(key);
    let scope = permission(key).expect("registered permission");
    let args = if key == "templates" {
        json!({"name":"inventory"})
    } else {
        example(&input)
    };
    let guards = [
        "expected",
        "reviewed",
        "review",
        "version",
        "revision",
        "plan",
        "fetch",
        "cursor",
        "offset",
        "id",
        "receipt",
        "generation",
        "lease",
    ]
    .into_iter()
    .filter(|g| input["properties"].get(*g).is_some())
    .collect::<Vec<_>>();
    json!({
        "action":key,"tool":format!("service_{key}"),"introduced":introduced(key),"task":task(key),
        "scope":scope,"effect":effect,"trusted_only":trusted(key),"approval":approval(key),
        "reviewable":matches!(scope,"activate"|"state"|"answer"|"export") && key!="queue",
        "inputSchema":input,"outputSchema":output(key),"example":args,"guards":guards,
        "errorSchema":{"type":"object","required":["error"],"properties":{"error":{"type":"object","required":["code"],"properties":{"code":{"type":"string"}}}}},
        "errors":["operator_denied","review_action_first","operator_conflict","operator_unavailable","handler-specific error.code"],
        "limits":{"frame_bytes":1048576,"grant_calls":512,"grant_seconds":3600,"individual_review_bytes":65536},
        "retry":"Use a unique operation_id in this generation. Inspect receipts before retrying an uncertain effect.",
        "route":"/control/v1/service-operators"
    })
}

pub fn page(query: &str, group: &str, offset: usize, limit: usize) -> Result<Value> {
    if query.len() > 80
        || (!group.is_empty() && !TASKS.contains(&group))
        || !(1..=16).contains(&limit)
    {
        return Err(INVALID);
    }
    let all = Profile::all(false).tools();
    let q = query.to_ascii_lowercase();
    let mut matched = all
        .iter()
        .copied()
        .filter(|(key, effect)| {
            (group.is_empty() || task(key) == group)
                && (key.contains(&q) || effect.to_ascii_lowercase().contains(&q))
        })
        .collect::<Vec<_>>();
    matched.sort_unstable();
    let n = matched.len();
    if offset > n {
        return Err(INVALID);
    }
    let next = (offset + limit < n).then_some(offset + limit);
    let entries = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(entry)
        .collect::<Vec<_>>();
    Ok(
        json!({"schema":"antigem.operations/v1","total":all.len(),"matched":n,
        "next":next,"operations":entries,"roles":roles(&all),"host":HOST,"tasks":TASKS}),
    )
}

pub fn resources(tools: &[Tool], session: bool) -> Vec<Value> {
    let res = |path: String| json!({"uri":format!("{PREFIX}{path}"),"name":path,"mimeType":MIME});
    let mut items = vec![res("roles".into())];
    if session {
        items.push(res("session".into()))
    }
    for group in TASKS {
        if tools.iter().any(|t| task(t.0) == group) {
            items.push(res(format!("tasks/{group}")))
        }
    }
    items.extend(tools.iter().map(|t| res(format!("operations/{}", t.0))));
    items
}
pub fn read(uri: &str, tools: &[Tool], session: Option<Value>) -> Option<Value> {
    let key = uri.strip_prefix(PREFIX)?;
    match key {
        "roles" => Some(roles(tools)),
        "session" => session,
        _ if key.starts_with("tasks/") => {
            let list = tools
                .iter()
                .filter(|t| task(t.0) == &key[6..])
                .map(|t| t.0)
                .collect::<Vec<_>>();
            (!list.is_empty()).then(|| json!({"actions":list}))
        }
        _ => tools
            .iter()
            .find(|t| Some(t.0) == key.strip_prefix("operations/"))
            .copied()
            .map(entry),
    }
}
