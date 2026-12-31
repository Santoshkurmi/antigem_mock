//! Discovery for the interactive client. Commands share the owner's wire schema.
use super::*;
pub(super) fn extend(items: &mut Vec<(&'static str, &'static str)>, write: bool) {
    items.extend([
        ("client_history","List bounded private HTTP metadata and running IDs. No response payloads."),
        ("client_preview","Resolve a local request without sending it. Credentials are masked. Only use synthetic data."),
    ]);
    if write {
        items.extend([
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
    let (fields, required) = match action {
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
