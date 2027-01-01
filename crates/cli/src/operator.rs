//! A separate, instance-pinned stdio operator. There is deliberately no
//! arbitrary HTTP, credential access or project-selected target here.
use crate::client;
use mock_core::{Diagnostic, Format, Result, decode};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const VERSION: &str = "2025-11-25";
const BAD: Diagnostic = Diagnostic("operator_io");
const MAX: usize = 1 << 20;
use antigem_mock::server::services::operators::catalog::{self, schema};

struct Delegation {
    name: String,
    generation: u64,
    scopes: Vec<String>,
    allowed: Option<Vec<String>>,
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
    fn tools(&self) -> Vec<catalog::Tool> {
        let mut entries = catalog::Profile {
            write: self.write,
            manual: self.manual,
            identities: self.identities,
            sync: self.sync,
            projects: self.projects,
            delegated: self.delegate.is_some(),
        }
        .tools();
        if let Some(delegate) = &self.delegate {
            entries.retain(|(action, _)| {
                delegate
                    .allowed
                    .as_ref()
                    .is_none_or(|keys| keys.iter().any(|a| a == action))
                    && antigem_mock::server::services::operators::permission(action)
                        .is_some_and(|scope| delegate.scopes.iter().any(|s| s == scope))
            });
        }
        entries
    }

    fn session(&self) -> Option<Value> {
        let grant = self.delegate.as_ref()?;
        let (ok, data) = client::service_control(
            self.ready,
            &self.instance,
            &json!({"command":"session","name":grant.name,"generation":grant.generation}),
        )
        .ok()?;
        ok.then_some(data)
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
                json!({"protocolVersion":VERSION,"capabilities":{"tools":{},"resources":{}},
                    "serverInfo":{"name":"antigem-service-operator","version":antigem_mock::VERSION}})
            }
            "ping" => json!({}),
            _ if self.stage != 2 => return Some(error(-32002, "Initialize first")),
            "resources/list" | "resources/read" => {
                let session = self.session();
                if self.delegate.is_some() && session.is_none() {
                    return Some(error(-32001, "Grant unavailable"));
                }
                let tools = self.tools();
                if request["method"] == "resources/list" {
                    json!({"resources":catalog::resources(&tools,session.is_some())})
                } else {
                    let uri = params["uri"].as_str().unwrap_or("");
                    let Some(value) = catalog::read(uri, &tools, session) else {
                        return Some(error(-32002, "Resource unavailable"));
                    };
                    let text = value.to_string();
                    if text.len() > 24576 {
                        return Some(error(-32003, "Context limit"));
                    }
                    json!({"contents":[{"uri":uri,"mimeType":"application/json","text":text}]})
                }
            }
            "tools/list" => json!({"tools":self.tools().iter().map(|(action,description)|
                json!({"name":format!("service_{action}"),"description":description,
                    "inputSchema":schema(action),"outputSchema":catalog::output(action)})).collect::<Vec<_>>()}),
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
                } else {
                    cmd = json!({"command":"owner","operation":cmd});
                }
                if let Some(key) = params["_meta"].get("antigem/operationId") {
                    if !key.is_string() {
                        return Some(error(-32602, "Invalid operation ID"));
                    }
                    cmd["operation_id"] = key.clone();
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
            allowed: serde_json::from_value(v["allowed"].clone()).map_err(|_| BAD)?,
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
