//! A separate, instance-pinned stdio operator. There is deliberately no
//! arbitrary HTTP, credential access or project-selected target here.
use crate::client;
use mock_core::{Diagnostic, Format, Result, decode};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const VERSION: &str = "2025-11-25";
const BAD: Diagnostic = Diagnostic("operator_io");
const MAX: usize = 1 << 20;
const TOOLS: [(&str, &str); 6] = [
    (
        "status",
        "Read the active project, revision, redacted decisions and supported features.",
    ),
    (
        "import",
        "Convert a v1 route document into a draft and report unsupported bindings.",
    ),
    (
        "preview",
        "Lint and diff a draft. An optional sample dry-runs the HTTP response without changing state.",
    ),
    (
        "activate",
        "Install the exact reviewed project if the revision still matches.",
    ),
    (
        "drain",
        "Stop new service calls and release run reservations at the expected revision.",
    ),
    (
        "restore",
        "Restore the previous project once, advancing the revision.",
    ),
];

const CONTRACT_TOOLS: [(&str, &str); 4] = [
    (
        "validate",
        "Check an input context or event and optional output against an antigem.contract/v1 contract. No state changes.",
    ),
    (
        "cases",
        "Draft boundary cases from one reviewed object example and a schema.",
    ),
    (
        "openapi_import",
        "Read an OpenAPI 3.1 JSON example subset as an inert project draft.",
    ),
    (
        "openapi_export",
        "Export one compatible HTTP service and verify a lossless schema round trip.",
    ),
];

const IDENTITY_TOOLS: [(&str, &str); 4] = [
    (
        "identities",
        "List synthetic identity handles and expiry. No credentials.",
    ),
    (
        "provision",
        "Issue an expiring fixture handle for a service subject and host test key ID. The owner must collect its credentials separately.",
    ),
    ("revoke", "Revoke the selected application identity handle."),
    (
        "revoke_issuer",
        "Invalidate all issued credentials for one service.",
    ),
];

const FILE_TOOLS: [(&str, &str); 9] = [
    (
        "project_capabilities",
        "Get project formats, limits and operation classes. Use tool discovery for current grants.",
    ),
    (
        "project_open",
        "Read a portable project. Use its project field for service_preview. No activation.",
    ),
    (
        "project_validate",
        "Check references and run saved synthetic expectations in memory.",
    ),
    (
        "project_read",
        "Read one named object from services, collections or tests.",
    ),
    (
        "project_draft",
        "Preview an atomic batch. Return affected IDs, review digest and test results.",
    ),
    (
        "project_create",
        "Create a new named project. Omit project for an inventory starter with a request and test.",
    ),
    (
        "project_save",
        "Save reviewed changes at the exact file revision. Inspect the receipt on lost reply.",
    ),
    (
        "project_clone",
        "Clone the reviewed version to a new slot with no credentials or live state.",
    ),
    (
        "project_recover",
        "Restore the prior complete folder and preserve interrupted drafts separately.",
    ),
];
fn file_schema(action: &str) -> Value {
    if action == "project_capabilities" {
        return json!({"type":"object","properties":{},"additionalProperties":false});
    }
    let name = json!({"type":"string","pattern":"^[A-Za-z0-9_-]{1,64}$"});
    let mut fields = json!({"slot":name});
    let mut required = vec!["slot"];
    let kind = json!({"enum":["services","collections","tests"]});
    if matches!(action, "project_draft" | "project_save" | "project_clone") {
        fields["expected"] = json!({"type":"integer","minimum":1});
        required.push("expected");
    }
    if matches!(action, "project_draft" | "project_save") {
        fields["changes"] = json!({"type":"array","minItems":1,"maxItems":64,"items":{"type":"object",
            "required":["op","kind"],"properties":{"kind":kind,"op":{"enum":["rename","put","remove"]},
            "value":{"type":"object","description":"Complete object with id for put"},"id":name,"to":name},
            "additionalProperties":false}});
        required.push("changes");
    }
    match action {
        "project_read" => {
            fields["kind"] = kind;
            fields["id"] = name;
            required.extend(["kind", "id"])
        }
        "project_create" => {
            fields["starter"] = json!({"enum":["store"]});
            fields["project"] =
                json!({"type":"object","description":"Optional antigem.services/v1 draft"})
        }
        "project_save" => {
            fields["reviewed"] = json!({"type":"string"});
            required.push("reviewed")
        }
        "project_clone" => {
            fields["to"] = name;
            required.push("to")
        }
        _ => (),
    }
    json!({"type":"object","properties":fields,"required":required,"additionalProperties":false})
}

mod client_tools;
fn schema(action: &str) -> Value {
    if action.starts_with("client_") {
        return client_tools::schema(action);
    }
    if action.starts_with("project_") {
        return file_schema(action);
    }
    let revision = json!({"type":"integer","minimum":0});
    let project = json!({"type":"object","required":["schema","id","services"],
        "properties":{"schema":{"const":"antigem.services/v1"},"id":{"type":"string"},
        "services":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object",
            "required":["kind","id"],"properties":{"kind":{"enum":["ai","http","socket","mqtt","graphql","grpc","documents","compat","peer","socket_io","journey"]},"id":{"type":"string"},
            "document":{"type":"object","description":"antigem.routes/v1 fixtures or antigem.routes/v2 typed HTTP"},
            "database":{"type":"object"},"workflows":{"type":"object"},"scheduler":{"type":"object"},"behaviors":{"type":"object"},"contracts":{"type":"object"},"identity":{"type":"object"},"uploads":{"type":"object"},"conditions":{"type":"object","description":"Route ID to a field and scalar equals value"}}}}},
        "additionalProperties":false});
    let sample = json!({"type":"object","required":["method","target","account"],
        "properties":{"method":{"type":"string"},"target":{"type":"string"},"account":{"type":"string"},
        "timeline":{"type":"object"},"principal":{"type":"object","properties":{"subject":{"type":"string"},"scheme":{"enum":["basic","api_key","bearer","cookie"]}},"required":["subject","scheme"],"additionalProperties":false},"fixture":{"type":"object","required":["source","sha256","label"]},"body":{},"raw":{"type":"string"},"base64":{"type":"string"},"content_type":{"type":"string"},
        "headers":{"type":"array","items":{"type":"array","items":{"type":"string"},"minItems":2,"maxItems":2}}},
        "additionalProperties":false});
    let scope = json!({"type":"object","required":["service","tenant","run"],"properties":{"service":{"type":"string"},"tenant":{"type":"string"},"run":{"type":"string"}},"additionalProperties":false});
    let (props, required) = match action {
        "sync_status" | "sync_fetch" | "sync_disconnect" | "git_status" => (json!({}), json!([])),
        "sync_select" => (
            json!({"repository":{"type":"string"},"branch":{"type":"string"}}),
            json!(["repository", "branch"]),
        ),
        "sync_file" => (
            json!({"fetch":{"type":"string"},"path":{"type":"string"},"side":{"type":"string","enum":["base","local","remote"]},"offset":revision}),
            json!(["fetch", "path", "side"]),
        ),
        "sync_prepare" => (
            json!({"fetch":{"type":"string"},"direction":{"type":"string","enum":["create","clone","pull","push"]}}),
            json!(["fetch", "direction"]),
        ),
        "sync_apply" | "sync_cancel" => (json!({"review":{"type":"string"}}), json!(["review"])),
        "git_init" => (json!({"root":{"type":"string"}}), json!(["root"])),
        "git_branch" => (
            json!({"base":{"type":"string"},"branch":{"type":"string"}}),
            json!(["base", "branch"]),
        ),
        "git_plan" => (
            json!({"options":{"type":"object","required":["expected"],"properties":{"expected":revision,"seeds":{"type":"boolean"},"slot":{"type":"string"},"script":{"type":"string"}},"additionalProperties":false}}),
            json!(["options"]),
        ),
        "git_file" => (
            json!({"plan":{"type":"string"},"path":{"type":"string"},"before":{"type":"boolean"},"offset":revision}),
            json!(["plan", "path", "before"]),
        ),
        "git_stage" => (
            json!({"plan":{"type":"string"},"paths":{"type":"array","items":{"type":"string"}},"message":{"type":"string"}}),
            json!(["plan", "paths", "message"]),
        ),
        "git_commit" => (json!({"review":{"type":"string"}}), json!(["review"])),
        "git_cancel" => (json!({"plan":{"type":"string"}}), json!(["plan"])),
        "git_restore" => (
            json!({"commit":{"type":"string"},"slot":{"type":"string"}}),
            json!(["commit", "slot"]),
        ),
        "handoff_status" | "reference_status" => (json!({}), json!([])),
        "handoff_prepare" => (
            json!({"expected":revision,"reference":{"type":"string"},"base":{"type":"string"},"notes":{"type":"object","additionalProperties":{"type":"string","maxLength":512}}}),
            json!(["expected", "reference"]),
        ),
        "handoff_read" => (
            json!({"id":{"type":"string"},"format":{"enum":["bundle","types","guide","client","tests","collection","impact","mapping","notes","manifest"]},"offset":revision}),
            json!(["id", "format"]),
        ),
        "reference_prepare" => (json!({"expected":revision}), json!(["expected"])),
        "handoff_commit" | "handoff_cancel" | "handoff_restore" | "reference_commit"
        | "reference_cancel" | "reference_restore" => (
            json!({"expected":revision,"id":{"type":"string"}}),
            json!(["expected", "id"]),
        ),
        "reference_read" => (
            json!({"id":{"type":"string"},"format":{"enum":["index","openapi","schema","asyncapi","markdown","html","pdf"]},"offset":revision}),
            json!(["id", "format"]),
        ),
        "reference_try" => (
            json!({"expected":revision,"id":{"type":"string"},"request":{"type":"object","required":["operation"],"properties":{"operation":{"type":"string"},"body":{},"id":{"type":"string"},"query":{"type":"string"},"if_match":{"type":"string"}},"additionalProperties":false}}),
            json!(["expected", "id", "request"]),
        ),
        "compat_start" => (
            json!({"service":{"type":"string"},"expected":revision,"key_id":revision,"origin_port":{"type":"integer","minimum":1024,"maximum":65535}}),
            json!(["service", "expected", "key_id"]),
        ),
        "compat_play" => (
            json!({"service":{"type":"string"},"expected":revision,"call":{"type":"object","required":["protocol","method","path","expect_status"],
            "properties":{"protocol":{"enum":["http1","http2"]},"method":{"type":"string"},"path":{"enum":["/fixture","/parts","/redirect","/slow","/broken"]},
            "headers":{"type":"object","additionalProperties":{"type":"string"}},"body":{"type":"string"},"expect_status":{"type":"integer"},"expect_text":{"type":"string"}},"additionalProperties":false}}),
            json!(["service", "expected", "call"]),
        ),
        "grpc_start" => (
            json!({"expected":revision,"service":{"type":"string"},"key_id":revision}),
            json!(["expected", "service", "key_id"]),
        ),
        "grpc_play" => (
            json!({"expected":revision,"service":{"type":"string"},"call":{"type":"object","required":["method","steps","expect","tag","copies","deadline_ms"],
            "properties":{"method":{"enum":["Echo","Watch","Collect","Chat"]},"tag":{"type":"string"},"fail":{"type":"boolean"},
            "steps":{"type":"array","minItems":1,"maxItems":8,"items":{"type":"object","required":["at_ms","message"],"properties":{"at_ms":{"type":"integer","minimum":0,"maximum":3000},"message":{"type":"object"}},"additionalProperties":false}},
            "expect":{"type":"array","maxItems":8,"items":{"type":"object"}},"copies":{"type":"integer","minimum":1,"maximum":8},"deadline_ms":{"type":"integer","minimum":1,"maximum":5000}},"additionalProperties":false}}),
            json!(["expected", "service", "call"]),
        ),
        "mqtt_start" | "peer_start" => (
            json!({"expected":revision,"service":{"type":"string"},"key_id":revision}),
            json!(["expected", "service"]),
        ),
        "compat_stop" | "compat_ticket" | "grpc_stop" | "grpc_ticket" | "mqtt_stop"
        | "peer_stop" => (
            json!({"expected":revision,"service":{"type":"string"}}),
            json!(["expected", "service"]),
        ),
        "peer_permit" => (
            json!({"expected":revision,"service":{"type":"string"},"source_port":{"type":"integer","minimum":1024,"maximum":65535}}),
            json!(["expected", "service", "source_port"]),
        ),
        "peer_client" => (
            json!({"expected":revision,"service":{"type":"string"},"packets":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object","required":["at_ms"],"properties":{"at_ms":{"type":"integer","minimum":0,"maximum":3000},"text":{"type":"string"},"hex":{"type":"string"},"generate":{"type":"integer","minimum":0,"maximum":1024},"expect_fields":{"type":"object"},"expect_hex":{"type":"string"}},"additionalProperties":false}}}),
            json!(["expected", "service", "packets"]),
        ),
        "mqtt_snapshot" | "mqtt_purge" | "mqtt_restore" => (
            json!({"expected":revision,"service":{"type":"string"},"tenant":{"type":"string"}}),
            json!(["expected", "service", "tenant"]),
        ),
        "mqtt_ticket" => (
            json!({"expected":revision,"service":{"type":"string"},"tenant":{"type":"string"},"device":{"type":"string"}}),
            json!(["expected", "service", "tenant", "device"]),
        ),
        "mqtt_play" => (
            json!({"expected":revision,"service":{"type":"string"},"tenant":{"type":"string"},"device":{"type":"string"},"filter":{"type":"string"},"steps":{"type":"array","minItems":1,"maxItems":16,
          "items":{"type":"object","additionalProperties":false,"required":["op","topic","text","qos"],"properties":{"op":{"enum":["publish","expect"]},"at_ms":{"type":"integer","minimum":0,"maximum":3000},"topic":{"type":"string"},"text":{"type":"string"},"qos":{"enum":[0,1]},"retain":{"type":"boolean"}}}}}),
            json!(["expected", "service", "tenant", "device", "steps"]),
        ),
        "graphql_inspect" => (
            json!({"service":{"type":"string"},"expected":revision,"config":{"type":"object"}}),
            json!(["service", "expected", "config"]),
        ),
        "graphql_run" => (
            json!({"service":{"type":"string"},"expected":revision,"key_id":revision,
         "run":{"type":"string"},"actor":{"type":"string"},"request":{"type":"object","required":["query"],"properties":{"query":{"type":"string","maxLength":8192},"variables":{"type":"object"},"operationName":{"type":"string"}},"additionalProperties":false}}),
            json!(["service", "expected", "key_id", "request"]),
        ),
        "documents_check" => (
            json!({"expected":revision,"service":{"type":"string"},"key_id":revision,"kind":{"enum":["text","custom","html","csv","xml","soap11","soap12"]},
                "body":{"type":"string"},"assertions":{"type":"object","maxProperties":16,"additionalProperties":{"type":"string"}},"action_name":{"type":"string"}}),
            json!([
                "expected",
                "service",
                "key_id",
                "kind",
                "body",
                "assertions"
            ]),
        ),
        "compat_status" | "documents_status" | "grpc_status" | "graphql_status" | "mqtt_status"
        | "peer_status" | "io_status" => (json!({}), json!([])),
        "io_control" => (
            json!({"expected":revision,"service":{"type":"string"},"op":{"enum":["disconnect","release","drain","resume"]},"sid":{"type":"string"}}),
            json!(["expected", "service", "op"]),
        ),
        "io_client" => (
            json!({"expected":revision,"probe":{"type":"object","required":["service","namespace","role","event"],"properties":{"service":{"type":"string"},"namespace":{"type":"string"},"role":{"type":"string"},"event":{"type":"string"},"data":{},"equals":{},"base64":{"type":"string"},"key_id":revision,"run":{"type":"string"}}}}),
            json!(["expected", "probe"]),
        ),
        "io_ask" => (
            json!({"expected":revision,"service":{"type":"string"},"sid":{"type":"string"},"namespace":{"type":"string"},"event":{"type":"string"},"data":{},"equals":{}}),
            json!([
                "expected",
                "service",
                "sid",
                "namespace",
                "event",
                "data",
                "equals"
            ]),
        ),
        "io_send" => (
            json!({"expected":revision,"service":{"type":"string"},"run":{"type":"string"},"namespace":{"type":"string"},"room":{"type":"string"},"event":{"type":"string"},"data":{},"exclude":{"type":"string"}}),
            json!(["expected", "service", "namespace", "event", "data"]),
        ),
        "trace_status" => (json!({}), json!([])),
        "trace_review" => (
            json!({"expected":revision,"policy":{"type":"object","required":["service","run","actor","key_id","synthetic","routes","request","response","limit","ttl_ms"],
            "properties":{"service":{"type":"string"},"run":{"type":"string"},"actor":{"type":"string"},"key_id":revision,
                "synthetic":{"const":true},"routes":{"type":"array","items":{"type":"string"}},"request":{"type":"array","items":{"type":"string"}},
                "response":{"type":"array","items":{"type":"string"}},"query":{"type":"array","items":{"type":"string"}},
                "headers":{"type":"array","items":{"type":"string"}},"limit":revision,"ttl_ms":revision}}}),
            json!(["expected", "policy"]),
        ),
        "trace_stop" | "trace_purge" => (json!({"expected":revision}), json!(["expected"])),
        "trace_inspect" | "trace_play" => (json!({"id":revision}), json!(["id"])),
        "trace_summary" => (
            json!({"service":{"type":"string"},"revision":revision}),
            json!(["service"]),
        ),
        "trace_infer" | "trace_export" => (
            json!({"ids":{"type":"array","items":revision,"maxItems":48}}),
            json!(["ids"]),
        ),
        "trace_play_bundle" => (
            json!({"bundle":{"type":"object"},"digest":{"type":"string"},"id":revision}),
            json!(["bundle", "digest", "id"]),
        ),
        "trace_compare" => (
            json!({"first":revision,"second":revision}),
            json!(["first", "second"]),
        ),
        "trace_extract" => (
            json!({"first":revision,"second":revision,"expected":revision,"reduce":{"type":"boolean"},"reviewed":{"type":"string"}}),
            json!(["first", "second", "expected", "reduce"]),
        ),
        "trace_next" => (
            json!({"ticket":{"type":"string"},"cursor":revision}),
            json!(["ticket", "cursor"]),
        ),
        "trace_cancel" => (json!({"ticket":{"type":"string"}}), json!(["ticket"])),
        "action_status" => (json!({}), json!([])),
        "action_define" => (
            json!({"expected":revision,"profile":{"type":"object","required":["id","project","service","tenant","adapter","input","output","fields"]}}),
            json!(["expected", "profile"]),
        ),
        "action_review" | "action_invoke" => {
            let mut args = json!({"expected":revision,"scope":{"type":"object","required":["service","tenant","actor","run","key_id"]},
                "request":{"type":"object","required":["id","name","input","mode"],"properties":{"id":{"type":"string"},"name":{"type":"string"},"input":{"type":"object"},
                "mode":{"enum":["fixture","manual","live","record","replay","hybrid"]},"branch":{"type":"string"},"source":{"type":"string"}}}});
            let mut required = json!(["expected", "scope", "request"]);
            if action == "action_review" {
                args["via"] = json!({"enum":["operator","service","collection"]});
                required.as_array_mut().unwrap().push(json!("via"));
            }
            (args, required)
        }
        "action_result" => (json!({"receipt":{"type":"string"}}), json!(["receipt"])),
        "action_answer" => (
            json!({"expected":revision,"receipt":{"type":"string"},"value":{"type":"object"}}),
            json!(["expected", "receipt", "value"]),
        ),
        "action_cancel" | "action_revoke" => (
            json!({"expected":revision,"receipt":{"type":"string"}}),
            json!(["expected", "receipt"]),
        ),
        "script_status" => (json!({}), json!([])),
        "script_review" => (
            json!({"expected":revision,"script":{"type":"object","required":["schema","id","service","target","hook","source"],
            "properties":{"schema":{"const":"antigem.javascript/v1"},"id":{"type":"string"},"service":{"type":"string"},"target":{"type":"string"},
            "hook":{"enum":["pre_request","validation","mapping","response","workflow","socket","post_response"]},"source":{"type":"string","maxLength":8192},
            "access":{"type":"array","items":{"enum":["request","value","response","event","assert","debug","random","clock"]}},"variables":{"type":"array","items":{"type":"string"}},
            "events":{"type":"array","items":{"type":"string"}},"reads":{"type":"array","items":{"type":"object","required":["table","id","fields"]}},"seed":revision},"additionalProperties":false}}),
            json!(["expected", "script"]),
        ),
        "script_test" => (
            json!({"expected":revision,"id":{"type":"string"},"reviewed":{"type":"string"},"context":{"type":"object"},"breakpoint":{"type":"string"},"delay_ms":revision}),
            json!(["expected", "id", "reviewed", "context"]),
        ),
        "script_cancel" | "script_result" => (json!({"job":revision}), json!(["job"])),
        "script_export" => (json!({"id":{"type":"string"}}), json!(["id"])),
        "script_revoke" => (
            json!({"expected":revision,"id":{"type":"string"}}),
            json!(["expected", "id"]),
        ),
        "job_clock" => (
            json!({"change":{"type":"object","required":["id","expected","op"],"properties":{
            "id":{"type":"string"},"expected":revision,"op":{"enum":["pause","advance","resume"]},"ms":revision}}}),
            json!(["change"]),
        ),
        "job_status" => (json!({"scope":scope}), json!(["scope"])),
        "job_replay" => (
            json!({"scope":scope,"id":{"type":"string"}}),
            json!(["scope", "id"]),
        ),
        "job_delivery" => (
            json!({"scope":scope,"id":{"type":"string"},"expected":revision,"version":revision,"grant":{"type":"integer","minimum":1},"reviewed":{"type":"string"}}),
            json!(["scope", "id", "expected", "version", "grant"]),
        ),
        "job_command" => (
            json!({"scope":scope,"expected":revision,"version":revision,"task":{"type":"object","required":["op"],"properties":{
            "op":{"enum":["enqueue","subscribe","unsubscribe","retry","cancel","compensate","reconcile","drain","resume","tick","prune"]},
            "id":{"type":"string"},"timing":{"type":"object"},"kind":{"type":"string"},"event":{"type":"string"},"depends":{"type":"array","items":{"type":"string"}},
            "outcome":{"enum":["acknowledged","not_delivered","abandon"]},"target":{"type":"string"},"ttl_ms":revision}}}),
            json!(["scope", "expected", "version", "task"]),
        ),
        "templates" => (
            json!({"name":{"enum":["inventory","buyers","workflow","journey","mixed","jobs","sockets","mqtt","graphql","grpc","documents","compat","peers","socketio","forms","pricing","drift","booking","shop","login","uploads","manual"]}}),
            json!(["name"]),
        ),
        "flow_status" => (json!({}), json!([])),
        "flow_cancel" => (
            json!({"expected":revision,"id":{"type":"integer","minimum":1}}),
            json!(["expected", "id"]),
        ),
        "flow_scaffold" => (
            json!({"expected":revision,"service":{"type":"string"},"project":project,"route":{"type":"object","required":["collection","operation","flow"],
                "properties":{"collection":{"type":"string"},"operation":{"enum":["list","get","create","patch","replace","delete"]},"flow":{"type":"string"}}}}),
            json!(["expected", "service", "project"]),
        ),
        "flow_edit" => (
            json!({"expected":revision,"service":{"type":"string"},"project":project,"edits":{"type":"array","items":{"type":"object"}},"baseline":{"type":"object"}}),
            json!(["expected", "service", "project"]),
        ),
        "flow_debug" => (
            json!({"expected":revision,"service":{"type":"string"},"project":project,"sample":{"type":"object","required":["tenant","actor","method","path"]},
        "controls":{"type":"object","properties":{"steps":{"type":"integer"},"after":{"type":"integer"},"breakpoints":{"type":"array","items":{"type":"string"}},"cancel_at":{"type":"string"},"ignore_breakpoints":{"type":"boolean"}}}}),
            json!(["expected", "service", "project", "sample"]),
        ),
        "journey_status" => (json!({"run":{"type":"string"}}), json!([])),
        "journey_compare" => (
            json!({"first":{"type":"string"},"second":{"type":"string"}}),
            json!(["first", "second"]),
        ),
        "journey_begin" => (
            json!({"expected":revision,"recover":{"type":"boolean"},"request":{"type":"object","required":["project","run","actor","tenant","order"],
            "properties":{"project":{"type":"string"},"run":{"type":"string"},"actor":{"type":"string"},"tenant":{"type":"string"},
            "key_id":{"type":"integer"},"chat_key_id":{"type":"integer"},"paused":{"type":"boolean"},"fault":{"enum":["","http","chat","socket","hold"]},"order":{"type":"object"}}}}),
            json!(["expected", "request"]),
        ),
        "journey_control" => (
            json!({"expected":revision,"request":{"type":"object","required":["op"],"properties":{"op":{"enum":["pause","resume","revoke","reconcile","release","adapter"]},"run":{"type":"string"},"status":{"enum":["confirmed","packed","delayed"]},"adapter":{"enum":["http","socket","chat"]},"enabled":{"type":"boolean"}}}}),
            json!(["expected", "request"]),
        ),
        "journey_execute" => (
            json!({"expected":revision,"run":{"type":"string"}}),
            json!(["expected", "run"]),
        ),
        "journey_fork" => (
            json!({"expected":revision,"run":{"type":"string"},"target":{"type":"string"},"fault":{"enum":["","http","chat","socket","hold"]},"paused":{"type":"boolean"}}),
            json!(["expected", "run", "target"]),
        ),
        "socket_status" => (json!({}), json!([])),
        "socket_control" => (
            json!({"expected":revision,"request":{"type":"object","required":["op"]}}),
            json!(["expected", "request"]),
        ),
        "queue" => (json!({}), json!([])),
        "intervene" => (
            json!({"id":{"type":"string"},"expected":revision,"op":{"type":"string"},"text":{"type":"string"}}),
            json!(["id", "expected", "op"]),
        ),
        "capture" => (
            json!({"id":{"type":"string"},"expected":revision,"reviewed":{"type":"string"}}),
            json!(["id", "expected"]),
        ),
        "data_maintain" | "data_migrate" | "data_export" => (
            json!({"expected":revision,"request":{"type":"object"},"reviewed":{"type":"string"}}),
            json!(["expected", "request"]),
        ),
        "data_call" => (
            json!({"expected":revision,"request":{"type":"object","properties":{
            "service":{"type":"string"},"tenant":{"type":"string"},"run":{"type":"string"},"actor":{"type":"string"},
            "subject":{"type":"string"},"method":{"enum":["GET","POST","PATCH","PUT","DELETE"]},"path":{"type":"string"},
            "body":{},"preview":{"type":"boolean"},"if_match":{"type":"string"},"idempotency_key":{"type":"string"}},
            "required":["service","tenant","run","actor","method","path"]}}),
            json!(["expected", "request"]),
        ),
        "data_status" => (
            json!({"service":{"type":"string"},"tenant":{"type":"string"},"run":{"type":"string"}}),
            json!(["service", "tenant", "run"]),
        ),
        "data_manage" => (
            json!({"expected":revision,"request":{"type":"object","properties":{
            "service":{"type":"string"},"tenant":{"type":"string"},"run":{"type":"string"},"command":{"enum":["snapshot","fork","reset","drop_snapshot"]},"expected":{"type":"string"},"snapshot":{"type":"string"},"target":{"type":"string"}},"required":["service","tenant","run","command","expected"]}}),
            json!(["expected", "request"]),
        ),
        "purge_uploads" => (
            json!({"expected":revision,"service":{"type":"string"},"key_id":{"type":"integer"},"run":{"type":"string"}}),
            json!(["expected", "service", "key_id", "run"]),
        ),
        "validate" => (
            json!({"contract":{"type":"object"},"context":{"type":"object"},"output":{},"language":{"type":"string"}}),
            json!(["contract", "context"]),
        ),
        "cases" => (
            json!({"schema":{"type":"object"},"sample":{"type":"object"}}),
            json!(["schema", "sample"]),
        ),
        "openapi_import" => (
            json!({"service":{"type":"string"},"id":{"type":"string"},"auth":{"type":"string"},"document":{"type":"object"}}),
            json!(["id", "service", "auth", "document"]),
        ),
        "openapi_export" => (
            json!({"project":project,"service":{"type":"string"},"samples":{"type":"object"}}),
            json!(["project", "service"]),
        ),
        "status" | "identities" | "attachments" => (json!({}), json!([])),
        "provision" => (
            json!({"expected":revision,"service":{"type":"string"},"subject":{"type":"string"},
            "key_id":{"type":"integer","minimum":1},"ttl_ms":{"type":"integer","minimum":1,"maximum":86400000}}),
            json!(["expected", "service", "subject", "key_id", "ttl_ms"]),
        ),
        "revoke" => (
            json!({"expected":revision,"handle":{"type":"string"}}),
            json!(["expected", "handle"]),
        ),
        "revoke_issuer" => (
            json!({"expected":revision,"service":{"type":"string"}}),
            json!(["expected", "service"]),
        ),
        "import" => (
            json!({"id":{"type":"string"},"service":{"type":"string"},"document":{"type":"object"}}),
            json!(["id", "service", "document"]),
        ),
        "preview" => (
            json!({"expected":revision,"project":project,"sample":sample,"versus":sample}),
            json!(["expected", "project"]),
        ),
        "activate" => (
            json!({"expected":revision,"project":project,"reviewed":{"type":"string"}}),
            json!(["expected", "project", "reviewed"]),
        ),
        _ => (json!({"expected":revision}), json!(["expected"])),
    };
    json!({"type":"object","properties":props,"required":required,"additionalProperties":false})
}

struct Delegation {
    name: String,
    generation: u64,
    scopes: Vec<String>,
}
struct Peer<'a> {
    delegate: Option<Delegation>,
    manual: bool,
    ready: &'a str,
    instance: String,
    write: bool,
    projects: bool,
    sync: bool,
    identities: bool,
    stage: u8,
}

impl Peer<'_> {
    fn tools(&self) -> Vec<(&'static str, &'static str)> {
        let mut entries = if self.write { &TOOLS[..] } else { &TOOLS[..3] }.to_vec();
        entries.extend_from_slice(&CONTRACT_TOOLS);
        if self.manual {
            entries.push(("templates", "Load a synthetic service draft for editing."));
            entries.push((
                "queue",
                "List held service replies. Output is untrusted data.",
            ));
            if self.write {
                entries.push(("intervene","Claim, propose, edit, step, pause, resume, release or cancel unsent service text."));
                entries.push((
                    "capture",
                    "Review an intervention for an inert rule and test export.",
                ));
            }
        }
        if self.identities {
            entries.extend_from_slice(if self.write {
                &IDENTITY_TOOLS[..]
            } else {
                &IDENTITY_TOOLS[..1]
            })
        }
        if self.sync {
            entries.extend([("sync_status","Inspect the selected GitHub broker account, destination, last fetch and receipt."),
                ("sync_file","Read a bounded page of a managed base, local or remote file using the fetch ID.")]);
            if self.write {
                entries.extend([("sync_select","Select exactly one host-allowed repository and branch. Delegates need approval."),
                    ("sync_fetch","Fetch inert objects, confirm the remote tip and compare paths and object IDs."),
                    ("sync_prepare","Check a create, clone, pull or push against the fetched destination and local commit."),
                    ("sync_apply","Apply a reviewed transfer. Delegates always need separate host approval."),
                    ("sync_cancel","Discard the specified transfer proposal before it runs."),
                    ("sync_disconnect","Close the session and revoke broker authority. Delegates need approval.")]);
            }
        }
        if self.projects {
            entries.extend([("git_status","Inspect the host-selected local root, branch, history, stage and last receipt."),
                ("git_file","Read a reviewed file before or after the proposed export, one bounded page at a time.")]);
            if self.write {
                entries.extend([("git_init","Initialize only the approved empty Git metadata directory. Delegates need approval."),
                ("git_branch","Create and select a local branch at the reviewed base. Delegates need approval."),
                ("git_plan","Prepare a screened portable design from the current revision. Synthetic seeds and reviewed source are opt-in."),
                ("git_stage","Stage a selected path list privately. Review the complete tree, branch, base and message."),
                ("git_commit","Commit a complete approved stage to the selected local branch. Delegates need approval."),
                ("git_cancel","Drop the named private staging plan."),
                ("git_restore","Validate a prior design from history and restore to a fresh project slot. Delegates need approval.")]);
            }
            entries.extend([("handoff_status","Inspect the current, staged and previous implementation bundle and its source."),("handoff_read","Read a page of a selected contract, guide, change impact, annotations, tests or client."),("reference_status","Read generator, source, staged and current revisions and exact file digests."),
            ("reference_read","Read a UTF-8 page of a generated reference. Pass next as the next byte offset.")]);
            if self.write {
                entries.extend([("handoff_prepare","Generate a developer bundle from a live reference. Pass the current bundle ID as base. Notes patch by operation ID."),
                ("handoff_commit","Complete a reviewed bundle by ID at the pinned reference."),
                ("handoff_cancel","Discard the exact staged bundle."),
                ("handoff_restore","Select a previous handoff without changing the service."),
                ("reference_prepare","Generate a candidate from the active design in memory."),
                ("reference_commit","Select the reviewed candidate by digest and keep the prior reference."),
                ("reference_cancel","Discard only the matching staged candidate."),
                ("reference_restore","Select a previous reference by digest. Check stale before use."),
                ("reference_try","Test one supported collection operation in a disposable, rolled-back seed copy.")]);
            }
        }
        if self.projects && cfg!(feature = "realtime") {
            entries.push((
                "compat_status",
                "Read HTTP profiles, ALPN diagnostics and cancellation counts.",
            ));
            if self.write && self.delegate.is_none() {
                entries.extend([("compat_start","Start a private TLS fixture for one service key and optional local origin."),
                ("compat_ticket","Read one ephemeral test ticket and public certificate. Keep in memory."),
                ("compat_play","Run a single pinned HTTPS request and compare the result."),
                ("compat_stop","Discard the test certificate and stop the fixture.")]);
            }
            entries.push((
                "documents_status",
                "Inspect reviewed document templates, media types and WSDL.",
            ));
            if self.write && self.delegate.is_none() {
                entries.push(("documents_check","Check typed document fields, SOAP faults and round trips with a service grant."));
            }
            entries.push((
                "grpc_status",
                "Read reviewed descriptors, method shapes and loopback stream counts.",
            ));
            if self.write && self.delegate.is_none() {
                entries.extend([
                    (
                        "grpc_start",
                        "Open a local h2c listener for a service grant.",
                    ),
                    (
                        "grpc_ticket",
                        "Read the private RPC client ticket. Keep it in memory.",
                    ),
                    (
                        "grpc_play",
                        "Run a timed native RPC and compare typed replies.",
                    ),
                    ("grpc_stop", "Cancel open RPCs and discard the ticket."),
                ]);
            }
            entries.extend([("graphql_status","Show published shop schema fields, examples and live subscription counts."),
            ("graphql_inspect","Validate a local GraphQL schema and compare field signatures against the active service.")]);
            if self.write && self.delegate.is_none() {
                entries.push(("graphql_run","Execute a shop operation with a service key or preview the first subscription result. Purchases write data."))
            }
            entries.push((
                "mqtt_status",
                "Inspect loopback brokers, topics, connections and pending deliveries.",
            ));
            if self.write {
                entries.push((
                    "mqtt_play",
                    "Use a simulated device for timed MQTT publications and expected deliveries.",
                ));
                if self.delegate.is_none() {
                    entries.extend([
                     ("mqtt_start","Open a private MQTT 3.1.1 listener for a scoped service key."),
                     ("mqtt_stop","Close a broker and discard its volatile state."),
                     ("mqtt_ticket","Owner only. Read private local device credentials. Never export them."),
                     ("mqtt_snapshot","Save one tenant's retained messages and persistent sessions in memory."),
                     ("mqtt_purge","Close one tenant and purge its active data and credentials."),
                     ("mqtt_restore","Restore one tenant's saved sessions and retained messages without credentials.")]);
                }
            }
            entries.push((
                "peer_status",
                "Read dedicated loopback ports, bounded peer counts and timing metadata.",
            ));
            if self.write {
                entries.extend([("peer_start","Start one loopback TCP or UDP service for a live service key."),
                 ("peer_client","Play up to 16 local synthetic packets in timestamp order and check replies."),
                 ("peer_stop","Stop one listener and cancel its connected peers.")]);
                if self.delegate.is_none() {
                    entries.push(("peer_permit","Owner only. Issue a temporary ticket for one bound loopback source port. Keep it private."))
                }
            }
            entries.push(("io_status","Inspect Socket.IO namespaces, rooms, pending acknowledgments and bounded packet metadata."));
            if self.write {
                entries.extend([("io_client","Use one local Socket.IO WebSocket connection to emit a typed event and await its acknowledgment."),
                ("io_ask","Request a Socket.IO acknowledgment from a connected client. Supply the exact expected JSON value."),
                ("io_send","Send a local event to one namespace, optionally limiting room, run and excluded socket."),
                ("io_control","Release acknowledgments, disconnect a transport, drain a service or resume it.")])
            }
            entries.push(("journey_status","Read a correlated timeline, committed order ID, state changes and missing effects. Omit run for a summary."));
            entries.push((
                "journey_compare",
                "Compare two order journeys ignoring run-specific receipt IDs.",
            ));
            if self.write {
                entries.push(("journey_begin","Bind a synthetic tenant, actor, service key, optional chat key and order to a fresh local journey."));
                entries.push(("journey_control","Pause, resume, reconcile, release manual status, revoke a run or toggle a single journey adapter."));
                entries.push(("journey_execute","Use the local WebSocket, HTTP and status model for this order. May commit a synthetic purchase."));
                entries.push(("journey_fork","Create a fresh replay branch from the original journey input. Set fault to an empty string for a corrected run."));
            }
            entries.push((
                "socket_status",
                "Read service sessions, rooms and a bounded metadata timeline.",
            ));
            if self.write {
                entries.push(("socket_control","Send, hold, release, cancel, revoke a subscription, disconnect or drain a local socket service."))
            }
        }
        if self.projects {
            client_tools::extend(&mut entries, self.write);
            entries.extend([
                ("trace_status","List projected synthetic record IDs and capture limits."),
                ("trace_summary","Count covered routes, branches, variants, timings and validation failures."),
                ("trace_inspect","Read one completed synthetic projection."),
                ("trace_play_bundle","Check an exported synthetic packet and replay one entry without activating or sending it."),
                ("trace_play","Evaluate a projected stimulus against the active design offline. Never send or invoke a worker."),
                ("trace_compare","Compare two records, including inputs, data, time, routing and error statuses."),
                ("trace_infer","Propose an inactive schema from selected complete records for one route."),
                ("trace_export","Begin a bounded export. No records are returned until finalization."),
                ("trace_next","Advance a trace export at an exact cursor."),
                ("trace_cancel","Discard the pending trace export.")
            ]);
            if self.write {
                entries.extend([
                ("trace_review","Request separate host approval for a synthetic scope and selected fields."),
                ("trace_stop","Stop capture and discard the pending export."),
                ("trace_purge","Purge traces of the current project without editing rules."),
                ("trace_extract","Propose a regression, optionally minimize its request and return an inert suite after exact review.")
            ])
            }
            entries.extend([("action_status","List private adapter names, pending reviews and external action receipts without code or arguments."),
                ("action_result","Inspect an individual action receipt and any approved output.")]);
            if self.write {
                entries.extend([
                ("action_define","Register a synthetic fixture or manual adapter in this service session. Cannot register commands or targets."),
                ("action_review","Propose one call to a named host capability with exact scope, arguments and mode. The host must approve separately."),
                ("action_invoke","Execute a fixture, manual action or replay, or use a one-time host grant with the exact reviewed request."),
                ("action_answer","Provide a screened human or delegated result to an open manual operation."),
                ("action_revoke","Revoke one pending or active external operation."),
                ("action_cancel","Cancel an operation. Inspect the receipt to distinguish prior writes from a known cancellation.")
            ])
            }
            entries.extend([
                ("script_status","Read the local JavaScript API version, resource limits, pending reviews and session approvals."),
                ("script_result","Read an isolated fixture job, checkpoint or assertion result."),
                ("script_export","Export inert JavaScript source and its capability declaration without host approval.")
            ]);
            if self.write {
                entries.extend([
                ("script_review","Lint an inert antigem.javascript/v1 script. Request a separate host decision before any evaluation."),
                ("script_test","Run synthetic JSON against an approved script. Optional breakpoint names stop the fixture at a checkpoint."),
                ("script_cancel","Cancel a pending JavaScript fixture."),
                ("script_revoke","Remove an approved script and cancel its pending fixtures at an exact project revision.")
            ])
            }
            entries.push(("job_status","Read the scheduler, due times, attempts, subscription and application progress for one scope."));
            if self.write {
                entries.push(("job_clock","Change the shared simulation clock using an exact clock revision. This affects all simulated services."));
                entries.extend([("job_command","Schedule, subscribe, cancel, compensate, retry, drain or reconcile a synthetic job at a checked version."),
                    ("job_replay","Inspect a recorded event and progress without sending anything."),
                    ("job_delivery","Preview or send a single committed callback to an approved loopback write profile with its review token.")])
            }
            entries.push((
                "flow_status",
                "List in-flight and completed workflow receipts without request bodies.",
            ));
            entries.push(("flow_scaffold","Add checkout and catalog flows to an existing compatible products and orders schema. Returns an inert draft."));
            entries.push(("flow_edit","Compile a complete service-flow graph or apply typed node edits to a private draft and inspect its edit log."));
            entries.push(("flow_debug","Step through seeded data without committing. Use controls for breakpoints, cancellation and masked inspection."));
            if self.write {
                entries.push(("flow_cancel","Cancel a waiting service transaction before commit at an exact service revision."))
            }
            entries.push(("data_status","List generated collection routes, row counts, revisions and pending event and receipt counts for a tenant run."));
            if self.write {
                entries.push(("data_migrate","Preview or commit a versioned service database migration across all tenant runs and snapshots."));
                entries.push(("data_maintain","Preview or apply private run backup, restore to a copy, import, retention, linked assets, jobs and snapshot comparison."));
                entries.push(("data_export","Review or export selected synthetic seed records, excluding hidden fields and private storage."));
                entries.push(("data_call","Read or change synthetic rows in a named service. Only generated collection paths are allowed."));
                entries.push(("data_manage","Snapshot, fork or reset a named run after checking its version and service revision."));
            }
            entries.push((
                "attachments",
                "Inspect attachment count and size without downloading private data.",
            ));
            if self.write {
                entries.push((
                    "purge_uploads",
                    "Purge a service run for one key and all its actors at a reviewed revision.",
                ));
            }
            entries.extend_from_slice(if self.write {
                &FILE_TOOLS[..]
            } else {
                &FILE_TOOLS[..5]
            })
        }
        if let Some(delegate) = &self.delegate {
            entries.retain(|(action, _)| {
                antigem_mock::server::services::operators::permission(action)
                    .is_some_and(|scope| delegate.scopes.iter().any(|s| s == scope))
            });
        }
        entries
    }
    fn handle(&mut self, request: Value) -> Option<Value> {
        let id = &request["id"];
        let error = |code, message| json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}});
        if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
            return Some(error(-32600, "Invalid request"));
        }
        if request.get("id").is_none() {
            if request["method"] == "notifications/initialized" && self.stage == 1 {
                self.stage = 2
            }
            return None;
        }
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return Some(error(-32600, "Invalid ID"));
        }
        let params = &request["params"];
        let result = match request["method"].as_str()? {
            "initialize" if self.stage == 0 && params["protocolVersion"].is_string() => {
                self.stage = 1;
                json!({"protocolVersion":VERSION,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"antigem-service-operator","version":antigem_mock::VERSION}})
            }
            "ping" => json!({}),
            _ if self.stage != 2 => return Some(error(-32002, "Initialize first")),
            "tools/list" => json!({"tools":self.tools().iter().map(|(action,description)|
                json!({"name":format!("service_{action}"),"description":description,
                    "inputSchema":schema(action)})).collect::<Vec<_>>()}),
            "tools/call" => {
                let Some(action) = params["name"]
                    .as_str()
                    .and_then(|t| t.strip_prefix("service_"))
                    .filter(|a| self.tools().iter().any(|(k, _)| k == a))
                else {
                    return Some(error(-32602, "Unknown or unavailable tool"));
                };
                let mut cmd = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if !cmd.is_object() || cmd.get("action").is_some() {
                    return Some(error(-32602, "Invalid arguments"));
                }
                if cmd.get("command").is_some() {
                    return Some(error(-32602, "Invalid arguments"));
                }
                cmd["action"] = json!(action);
                if let Some(delegate) = &self.delegate {
                    cmd = json!({"command":"invoke","name":delegate.name,"generation":delegate.generation,"operation":cmd});
                } else if action.starts_with("git_")
                    || action.starts_with("sync_")
                    || action.starts_with("io_")
                    || action.starts_with("mqtt_")
                    || action.starts_with("graphql_")
                    || action.starts_with("grpc_")
                    || action.starts_with("documents_")
                    || action.starts_with("compat_")
                    || action.starts_with("peer_")
                    || action.starts_with("trace_")
                    || action.starts_with("action_")
                    || action.starts_with("script_")
                    || matches!(action, "templates" | "queue" | "intervene" | "capture")
                {
                    cmd = json!({"command":"owner","operation":cmd});
                }
                let (ok, data) = client::service_control(self.ready, &self.instance, &cmd)
                    .unwrap_or_else(|_| (false, json!({"error":{"code":"operator_unavailable"}})));
                json!({"content":[{"type":"text","text":data.to_string()}],
                    "structuredContent":data,"isError":!ok})
            }
            _ => return Some(error(-32601, "Unknown method")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let [ready, opts @ ..] = args else {
        return Err(Diagnostic("operator_usage"));
    };
    let instance = client::service_instance(ready)?;
    let delegate = if let [flag, name] = opts
        && flag == "--delegate"
    {
        let (ok, v) =
            client::service_control(ready, &instance, &json!({"command":"resolve","name":name}))?;
        if !ok {
            return Err(Diagnostic("delegation_unavailable"));
        }
        Some(Delegation {
            name: name.clone(),
            generation: v["generation"].as_u64().ok_or(BAD)?,
            scopes: serde_json::from_value(v["scopes"].clone()).map_err(|_| BAD)?,
        })
    } else {
        None
    };
    if delegate.is_none()
        && (opts.iter().any(|o| {
            !matches!(
                o.as_str(),
                "--write" | "--projects" | "--identities" | "--manual" | "--sync"
            )
        }) || opts.iter().collect::<std::collections::BTreeSet<_>>().len() != opts.len())
    {
        return Err(Diagnostic("operator_usage"));
    }
    let mut peer = Peer {
        ready,
        instance,
        manual: delegate.is_some() || opts.iter().any(|s| s == "--manual"),
        write: delegate.is_some() || opts.iter().any(|s| s == "--write"),
        identities: delegate.is_some() || opts.iter().any(|s| s == "--identities"),
        sync: delegate.is_some() || opts.iter().any(|s| s == "--sync"),
        projects: delegate.is_some() || opts.iter().any(|s| s == "--projects"),
        delegate,
        stage: 0,
    };
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut line = Vec::new();
        let n = input
            .by_ref()
            .take((MAX + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| BAD)?;
        if n == 0 {
            return Ok(());
        }
        if n > MAX || line.last() != Some(&b'\n') {
            return Err(Diagnostic("operator_frame"));
        }
        let response = match decode(&line, Format::Json) {
            Ok(v) => peer.handle(v),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(v) = response {
            writeln!(output, "{v}")
                .and_then(|_| output.flush())
                .map_err(|_| BAD)?
        }
    }
}

pub fn files(args: &[String]) -> Result<std::process::ExitCode> {
    use antigem_mock::server::services::files::Folder;
    use std::process::ExitCode;
    let bad = Diagnostic("services_usage");
    let [parent, verb, slot] = args else {
        return Err(bad);
    };
    let root = Folder::open(std::path::Path::new(parent))?;
    let bytes = match verb.as_str() {
        "init-store" => json!({"action":"project_create","slot":slot,"starter":"store"})
            .to_string()
            .into_bytes(),
        "init" | "open" | "validate" => {
            let op = match verb.as_str() {
                "init" => "project_create",
                "open" => "project_open",
                _ => "project_validate",
            };
            json!({"action":op,"slot":slot}).to_string().into_bytes()
        }
        "exec" if slot == "-" => {
            let mut bytes = vec![];
            io::stdin()
                .take(MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| BAD)?;
            bytes
        }
        "exec" => match slot.strip_prefix('@') {
            Some(path) => antigem_mock::read_input(path)?.0,
            None => slot.as_bytes().to_vec(),
        },
        _ => return Err(bad),
    };
    let result = root.execute(&bytes)?;
    writeln!(io::stdout().lock(), "{result}").map_err(|_| BAD)?;
    Ok(if result["passed"] == false {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
