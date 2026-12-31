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

fn schema(action: &str) -> Value {
    let revision = json!({"type":"integer","minimum":0});
    let project = json!({"type":"object","required":["schema","id","services"],
        "properties":{"schema":{"const":"antigem.services/v1"},"id":{"type":"string"},
        "services":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"object",
            "required":["kind","id"],"properties":{"kind":{"enum":["ai","http"]},"id":{"type":"string"},
            "document":{"type":"object","description":"antigem.routes/v1 fixtures for HTTP"},
            "conditions":{"type":"object","description":"Route ID to a field and scalar equals value"}}}}},
        "additionalProperties":false});
    let (props, required) = match action {
        "status" => (json!({}), json!([])),
        "import" => (
            json!({"id":{"type":"string"},"service":{"type":"string"},"document":{"type":"object"}}),
            json!(["id", "service", "document"]),
        ),
        "preview" => (
            json!({"expected":revision,"project":project,"sample":{"type":"object","required":["method","target","account"],"properties":{"method":{"type":"string"},"target":{"type":"string"},"account":{"type":"string"},"body":{}},"additionalProperties":false}}),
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

struct Peer<'a> {
    ready: &'a str,
    instance: String,
    write: bool,
    stage: u8,
}

impl Peer<'_> {
    fn tools(&self) -> &'static [(&'static str, &'static str)] {
        if self.write { &TOOLS } else { &TOOLS[..3] }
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
                cmd["action"] = json!(action);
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
    if !opts.is_empty() && opts != ["--write"] {
        return Err(Diagnostic("operator_usage"));
    }
    let mut peer = Peer {
        ready,
        instance: client::service_instance(ready)?,
        write: !opts.is_empty(),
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
