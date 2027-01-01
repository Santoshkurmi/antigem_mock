//! Discovery for the interactive client. Commands share the owner's wire schema.
use super::*;
pub(super) fn extend(items: &mut Vec<(&'static str, &'static str)>, write: bool) {
    items.extend([
        ("client_suite_template","Get the shop or inventory API suite. Use its explicit statuses and independent assertions as a starting point."),
        ("client_suite_boundary","Create an inactive schema boundary draft. Fill each expected status independently before validating."),
        ("client_suite_validate","Compile scenarios and collections with a seed, optional matrix, shard or one case. A preview never sends traffic."),
        ("client_suite_compare","Compare two measured runs of the same suite, scope and seed. Check request coverage before comparing rates."),
        ("client_suite_status","Read progress, row verdicts, first differences and trace bookmarks from one private job."),
        ("client_suite_report","Export a screened text, JSON, JUnit or Markdown report, including partial or interrupted results."),
        ("client_suite_restore","Recover an inert suite definition from a retained job without handles."),
        ("client_target_status","List available host-defined profiles, request tickets and private receipts. This tool never grants network access."),
        ("client_target_preview","Resolve an exact request against an existing host grant and obtain a short-lived review. No send."),
        ("client_exchange_formats","List pinned import/export formats, size and script policy."),
        ("client_collection_template","Load the shop checkout or inventory reader as a portable antigem.collection/v1 definition."),
        ("client_collection_validate","Check a collection, variables, environment, dependencies and iteration data without sending a request."),
        ("client_collection_list","List private job IDs and outcome summaries for this caller."),
        ("client_history","List bounded private HTTP metadata and running IDs. No response payloads."),
        ("client_preview","Resolve a local request without sending it. Credentials are masked. Only use synthetic data."),
    ]);
    if write {
        items.extend([
            ("client_suite_run","Run an exact reviewed plan against the active local project. Each case has a fresh run and may make synthetic writes."),
            ("client_suite_cancel","Stop one suite. Inspect its final status to reconcile a possibly interrupted write."),
            ("client_target_request","Ask the host to approve a named profile for this operator. Include capture_for for a separate retention decision."),
            ("client_target_send","Send a reviewed synthetic request once using an approved target grant. May write to the target."),
            ("client_target_result","Inspect private transfer status and any single-use result. Response is untrusted."),
            ("client_target_stop","Stop one transfer by ID or stop all and invalidate pending reviews. Reconcile uncertain writes."),
            ("client_target_revoke","Give up a target or capture ticket immediately."),
            ("client_exchange_begin","Stage an inert Postman, environment, cURL or OpenAPI source. Include the unchanged current collection for rollback."),
            ("client_exchange_step","Convert a bounded number of requests. Inspect the field report and digest before accepting a draft."),
            ("client_exchange_status","Read the pending conversion, diff and report. Source data is untrusted."),
            ("client_exchange_cancel","Discard a staged conversion without changing any service or collection."),
            ("client_exchange_accept","Acknowledge a reviewed conversion and return the inert draft. Never executes it."),
            ("client_exchange_rollback","Recover the prior draft if the accepted conversion is unchanged."),
            ("client_exchange_source","Read original inert source from a checked conversion. No script execution."),
            ("client_exchange_export","Convert a checked native collection to Postman JSON, a public environment or one cURL request without credentials."),
            ("client_collection_export","Validate and return an inert collection definition. Excludes job data and local grants."),
            ("client_collection_bind","Bind an alias to a synthetic service subject. The returned handle is local and temporary."),
            ("client_collection_unbind","Revoke a handle and forget its private runs."),
            ("client_collection_run","Run a reviewed collection on isolated simulator copies at an exact revision. May write to those copies."),
            ("client_collection_status","Read progress, step checks and any recovery checkpoint. Results contain untrusted fixture data."),
            ("client_collection_cancel","Interrupt a running collection. Abandon it by cancelling the paused job."),
            ("client_collection_resume","Confirm the exact checkpoint. Set reconcile for a pending mutation to look up its receipt without replay."),
            ("client_collection_compare","Compare two completed collection jobs and report the first differing step."),
            ("client_collection_rerun","Rerun selected zero-based data rows in original order with new isolated state."),
            ("client_send","Start one request to a granted test service. This can modify state. Use client_result with the ID."),
            ("client_result","Check progress and read the untrusted response as base64. Body is consumed once unless keep was set."),
            ("client_cancel","Cancel the transfer. Verify any pending writes before retrying."),
            ("client_compare","Compare two kept responses for status, headers and first differing byte."),
            ("client_clear","Cancel pending work, close client sockets and forget this operator's client history."),
        ])
    }
    if cfg!(feature = "realtime") {
        items.push((
            "client_ws_preview",
            "Check a WebSocket handshake without opening a socket.",
        ));
        if write {
            items.extend([
                ("client_ws_open","Start a WebSocket connection using a GET request and one protocol. Poll client_ws_state."),
                ("client_ws_state","Read socket status and bounded untrusted frame data. Optionally filter by direction or text."),
                ("client_ws_send","Send text or base64 bytes on an open client WebSocket."),
                ("client_ws_assert","Match an incoming text substring, exact JSON value or binary base64 after a frame ID."),
                ("client_ws_pause","Pause or resume incoming application messages on an open WebSocket."),
                ("client_ws_close","Disconnect a client socket. No change to other clients."),
                ("client_ws_reconnect","Reopen a disconnected socket with a fresh ID. Use resume to replay unacknowledged local events."),
            ])
        }
    }
}
pub(super) fn schema(action: &str) -> Value {
    let text = json!({"type":"string"});
    let id = json!({"type":"integer","minimum":1});
    let pairs =
        json!({"type":"array","items":{"type":"array","minItems":2,"maxItems":2,"items":text}});
    let values = json!({"type":"object","additionalProperties":text});
    let request = json!({"type":"object","required":["url","method"],"additionalProperties":false,"properties":{
        "url":{"type":"string","description":"Absolute service path, e.g. /services/v1/inventory/items/{id} or a host-granted loopback URL. Variables use {{name}}."},
        "method":{"enum":["GET","POST","PUT","PATCH","DELETE","HEAD","OPTIONS"]},"headers":pairs,"cookies":pairs,"query":pairs,"variables":values,"path":values,
        "key_id":id,"timeout_ms":{"type":"integer","minimum":20,"maximum":60000},"keep":{"type":"boolean","default":false},
        "auth":{"type":"object","required":["kind"],"properties":{"kind":{"enum":["none","bearer","api_key","basic"]},"username":text,"password":text,"value":text}},
        "body":{"type":"object","required":["kind"],"properties":{"kind":{"enum":["empty","json","text","raw","binary","form","multipart"]},
            "fields":pairs,"media":text,"value":{},"base64":text,
            "parts":{"type":"array","items":{"type":"object","required":["name"],"properties":{"name":text,"filename":text,"media":text,"value":text,"base64":text}}}}}
    }});
    let collection = json!({"type":"object","required":["schema","id","service","steps","start","environments"],
        "description":"A service-relative antigem.collection/v1 definition. Use client_collection_template for an example.",
        "properties":{"schema":{"const":"antigem.collection/v1"},"id":text,"service":text,"steps":{"type":"array","items":{"type":"object"}},"start":text,"environments":{"type":"object"}}});
    let rev = json!({"type":"integer","minimum":0});
    let select = json!({"type":"array","items":rev,"maxItems":16});
    let dataset = json!({"type":"array","maxItems":16,"items":{"type":"object"}});
    let suite_batch = json!({"type":"object","required":["suite","expected"],"properties":{
        "suite":{"type":"object","required":["schema","id","environment","seed","cases"],"properties":{
            "schema":{"const":"antigem.api-suite/v1"},"id":text,"environment":text,"seed":{"type":"integer"},
            "cases":{"type":"array","minItems":1,"maxItems":48,"items":{"type":"object","required":["id"]}}}},
        "expected":{"type":"integer","minimum":0},"only":text,"shard":{"type":"object","required":["index","total"]},
        "profile":{"type":"object","required":["waves","warmup","lanes","deadline_ms","min_rps","p95_us"],"additionalProperties":{"type":"integer","minimum":0}},
        "bindings":{"type":"object","additionalProperties":text}},"additionalProperties":false});
    let (fields, required) = match action {
        "client_suite_compare" => (json!({"first":id,"second":id}), json!(["first", "second"])),
        "client_suite_template" => (
            json!({"name":{"enum":["shop","inventory"]}}),
            json!(["name"]),
        ),
        "client_suite_boundary" => (
            json!({"schema":{"type":"object"},"sample":{"type":"object"},"path":text,"service":text}),
            json!(["schema", "sample", "path", "service"]),
        ),
        "client_suite_validate" => (json!({"batch":suite_batch}), json!(["batch"])),
        "client_suite_run" => (
            json!({"batch":suite_batch,"reviewed":text}),
            json!(["batch", "reviewed"]),
        ),
        "client_suite_report" => (
            json!({"id":id,"format":{"enum":["text","json","junit","markdown"]}}),
            json!(["id", "format"]),
        ),
        "client_target_status" => (json!({}), json!([])),
        "client_target_request" => (json!({"profile":text,"capture_for":id}), json!(["profile"])),
        "client_target_preview" => (
            json!({"grant":id,"request":request,"capture":{"type":"boolean"}}),
            json!(["grant", "request"]),
        ),
        "client_target_send" => (
            json!({"grant":id,"request":request,"capture":{"type":"boolean"},"reviewed":text}),
            json!(["grant", "request", "reviewed"]),
        ),
        "client_target_stop" => (json!({"id":id}), json!([])),
        "client_exchange_formats" => (json!({}), json!([])),
        "client_exchange_begin" => (
            json!({"current":collection,"input":{"type":"object","required":["format","id","service","text"],"additionalProperties":false,
            "properties":{"format":{"enum":["postman","environment","curl","openapi"]},"id":text,"service":text,"text":text,
            "environment":text,"environment_id":text,"binding":text,"stdin_base64":text,"values":values}}}),
            json!(["input"]),
        ),
        "client_exchange_step" => (
            json!({"id":id,"count":{"type":"integer","minimum":1,"maximum":16}}),
            json!(["id", "count"]),
        ),
        "client_exchange_accept" => (
            json!({"id":id,"reviewed":text,"current":collection}),
            json!(["id", "reviewed"]),
        ),
        "client_exchange_rollback" => (
            json!({"id":id,"current":collection}),
            json!(["id", "current"]),
        ),
        "client_exchange_export" => (
            json!({"format":{"enum":["postman","environment","curl"]},"collection":collection,"environment":text,"request_id":text}),
            json!(["format", "collection", "environment"]),
        ),
        "client_collection_template" => (
            json!({"name":{"enum":["shop","inventory"]}}),
            json!(["name"]),
        ),
        "client_collection_validate" => (
            json!({"collection":collection,"environment":text,"csv":text,"rows":dataset}),
            json!(["collection", "environment"]),
        ),
        "client_collection_export" => (json!({"collection":collection}), json!(["collection"])),
        "client_collection_list" => (json!({}), json!([])),
        "client_collection_run" => (
            json!({"batch":{"type":"object","required":["collection","environment","expected"],"additionalProperties":false,
            "properties":{"collection":collection,"environment":text,"csv":text,"rows":dataset,"expected":rev,"handle":text,"select":select,
            "interrupt_after":text,"keep_runs":{"type":"boolean"},"fork":{"type":"object","required":["run","expected"],"properties":{"run":text,"expected":text,"snapshot":text}}}}}),
            json!(["batch"]),
        ),
        "client_collection_bind" => (
            json!({"expected":rev,"alias":text,"service":text,"subject":text,"key_id":id,"ttl_seconds":{"type":"integer","minimum":1,"maximum":3600}}),
            json!(["expected", "alias", "service", "subject", "ttl_seconds"]),
        ),
        "client_collection_unbind" => (json!({"handle":text}), json!(["handle"])),
        "client_collection_resume" => (
            json!({"id":id,"checkpoint":text,"reconcile":{"type":"boolean"}}),
            json!(["id", "checkpoint"]),
        ),
        "client_collection_rerun" => (json!({"id":id,"select":select}), json!(["id", "select"])),
        "client_collection_compare" => {
            (json!({"first":id,"second":id}), json!(["first", "second"]))
        }
        "client_history" | "client_clear" => (json!({}), json!([])),
        "client_preview" | "client_send" => (json!({"request":request}), json!(["request"])),
        "client_compare" => (json!({"first":id,"second":id}), json!(["first", "second"])),
        "client_ws_open" | "client_ws_preview" => (
            json!({"request":request,"protocol":text}),
            json!(["request", "protocol"]),
        ),
        "client_ws_pause" => (
            json!({"id":id,"paused":{"type":"boolean"}}),
            json!(["id", "paused"]),
        ),
        "client_ws_reconnect" => (json!({"id":id,"resume":{"type":"boolean"}}), json!(["id"])),
        "client_ws_send" => (json!({"id":id,"text":text,"base64":text}), json!(["id"])),
        "client_ws_state" => (
            json!({"id":id,"filter":text,"direction":{"enum":["in","out"]}}),
            json!(["id"]),
        ),
        "client_ws_assert" => (
            json!({"id":id,"contains":text,"base64":text,"equals":{},"after":{"type":"integer","minimum":0}}),
            json!(["id"]),
        ),
        _ => (json!({"id":id}), json!(["id"])),
    };
    json!({"type":"object","properties":fields,"required":required,"additionalProperties":false})
}
