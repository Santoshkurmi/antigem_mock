use super::*;
use crate::server as host;
use crate::server::routes::full;
use base64::{Engine, engine::general_purpose::STANDARD};
use http_body_util::BodyExt;
use hyper::{
    Response,
    body::{Body, Bytes, Frame},
    http::request::Parts,
};
use std::{
    io::{self, BufRead, Write},
    pin::Pin,
    task::{Context, Poll},
};

struct Events(mpsc::Receiver<Packet>);
impl Body for Events {
    type Data = Bytes;
    type Error = io::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        self.0.poll_recv(cx).map(|p| {
            p.map(|packet| {
                let bytes = match packet {
                    Packet::Json(v) => Bytes::from(format!("event: message\ndata: {v}\n\n")),
                    Packet::Cut => Bytes::from_static(b"event: message\ndata: {\"jsonrpc\":"),
                };
                Ok(Frame::data(bytes))
            })
        })
    }
}
fn respond(answer: Answer) -> Reply {
    let base = Response::builder()
        .status(answer.status)
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff");
    let mut res = match answer.content {
        Content::Empty => base.body(full(Bytes::new())).expect("empty"),
        Content::One(v) => json_reply(answer.status, v),
        Content::Events(rx) => base
            .header("content-type", "text/event-stream")
            .header("x-accel-buffering", "no")
            .body(Events(rx).boxed())
            .expect("stream"),
    };
    if let Some(token) = answer.session {
        res.headers_mut()
            .insert("mcp-session-id", token.parse().expect("generated id"));
    }
    if answer.status == 405 {
        res.headers_mut().insert("allow", "POST".parse().unwrap());
    }
    res
}
fn one<'a>(parts: &'a Parts, key: &str) -> Option<&'a str> {
    parts.headers.get(key)?.to_str().ok()
}
fn header_matches(actual: &str, source: &str) -> bool {
    if let Some(b64) = actual
        .strip_prefix("=?base64?")
        .and_then(|s| s.strip_suffix("?="))
    {
        return STANDARD.decode(b64).is_ok_and(|v| v == source.as_bytes());
    }
    actual == source
}
fn accept(parts: &Parts, kind: &str) -> bool {
    parts
        .headers
        .get_all("accept")
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|s| {
            s.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case(kind)
        })
}
pub(in crate::server) fn http(s: &Arc<State>, parts: &Parts, grant: &Grant, raw: &[u8]) -> Reply {
    let Ok(scope) = host::toolbox::scope(grant) else {
        return error(400, "mcp_scope_required");
    };
    if parts.uri.query().is_some() {
        return error(400, "invalid_query");
    }
    for key in [
        "mcp-session-id",
        "mcp-protocol-version",
        "mcp-method",
        "mcp-name",
    ] {
        if parts.headers.get_all(key).iter().count() > 1
            || parts.headers.contains_key(key) && one(parts, key).is_none()
        {
            return respond(problem(&Value::Null, -32020, "Header mismatch").code(400));
        }
    }
    let session = one(parts, "mcp-session-id");
    let version = one(parts, "mcp-protocol-version");
    if parts.method != "POST" {
        if version != Some(LEGACY) && session.is_none() {
            return respond(Answer::empty(405));
        }
        if version.is_some_and(|v| v != LEGACY) {
            return respond(Answer::empty(400));
        }
        if parts.method == "GET" && !accept(parts, "text/event-stream") {
            return respond(Answer::empty(406));
        }
        return respond(rpc::legacy_transport(
            s,
            scope,
            session,
            parts.method.as_str(),
        ));
    }
    if !accept(parts, "application/json") || !accept(parts, "text/event-stream") {
        return respond(Answer::empty(406));
    }
    if raw.len() > MAX_MESSAGE {
        return respond(problem(&Value::Null, -32600, "Message too large").code(413));
    }
    let Ok(body) = decode(raw, Format::Json) else {
        return respond(problem(&Value::Null, -32700, "Parse error").code(400));
    };
    let id = if valid_id(&body["id"]) {
        &body["id"]
    } else {
        &Value::Null
    };
    let header_error = || respond(problem(id, -32020, "Header mismatch").code(400));
    let method = body["method"].as_str().unwrap_or("");
    let modern = version == Some(CURRENT)
        || body["params"]["_meta"].get(VERSION).is_some()
        || method == "server/discover";
    if let Some(v) = version
        && v != LEGACY
        && v != CURRENT
    {
        return respond(rpc::unsupported(s, id, v).code(400));
    }
    // The pinned client additionally posts a cancellation on stream
    // closure. Notifications have no request routing headers.
    if modern
        && method == "notifications/cancelled"
        && body.get("id").is_none()
        && version == Some(CURRENT)
        && session.is_none()
        && one(parts, "mcp-method").is_none_or(|v| v == method)
        && one(parts, "mcp-name").is_none()
        && body["params"]["_meta"]
            .get(VERSION)
            .is_none_or(|v| v == CURRENT)
    {
        return respond(rpc::dispatch(
            s,
            rpc::Route {
                scope,
                stdio: false,
                session: String::new(),
                modern: true,
            },
            body,
        ));
    }
    if modern {
        if version != Some(CURRENT)
            || body["params"]["_meta"][VERSION] != CURRENT
            || session.is_some()
            || one(parts, "mcp-method") != Some(method)
        {
            return header_error();
        }
        let source = match method {
            "tools/call" | "prompts/get" => Some("name"),
            "resources/read" => Some("uri"),
            _ => None,
        };
        match (source, one(parts, "mcp-name")) {
            (Some(field), Some(name))
                if body["params"][field]
                    .as_str()
                    .is_some_and(|v| header_matches(name, v)) => {}
            (None, None) => (),
            _ => return header_error(),
        }
        if parts.headers.contains_key("last-event-id") {
            return respond(Answer::empty(400));
        }
    } else if method != "initialize" && version != Some(LEGACY) {
        return header_error();
    }
    let route = rpc::Route {
        scope,
        stdio: false,
        session: session.unwrap_or("").into(),
        modern,
    };
    respond(rpc::dispatch(s, route, body))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    run: String,
    actor: String,
    policy: Policy,
    inventory: mock_core::toolbox::Inventory,
    project: Option<mock_core::project::Fixture>,
}
pub fn stdio(args: &[String]) -> Result<()> {
    let doc_resources = args.last().is_some_and(|s| s == "--docs");
    let args = if doc_resources {
        &args[..args.len() - 1]
    } else {
        args
    };
    let defaults = ["--stdio", "--revision", LEGACY, "--sample"].map(String::from);
    let args = if args == ["--stdio"] && doc_resources {
        &defaults[..]
    } else {
        args
    };
    let [flag, option, version, extra @ ..] = args else {
        return Err(BAD);
    };
    if flag != "--stdio" || option != "--revision" || !matches!(version.as_str(), CURRENT | LEGACY)
    {
        return Err(BAD);
    }
    let mut config = match extra {
        [sample] if sample == "--sample" => Config {
            schema: "antigem.mcp/v1".into(),
            run: "demo".into(),
            actor: "developer".into(),
            policy: serde_json::from_value(example()).map_err(|_| BAD)?,
            inventory: parse(
                include_bytes!("../../../../../examples/toolbox.json"),
                Format::Json,
            )?,
            project: Some(parse(
                include_bytes!("../../../../../examples/project.json"),
                Format::Json,
            )?),
        },
        [cmd, path] if cmd == "--config" => {
            serde_json::from_value(crate::packs::read(path)?).map_err(|_| BAD)?
        }
        _ => return Err(BAD),
    };
    if doc_resources && extra == ["--sample"] {
        config.policy.page_size = 32;
    }
    let scope = Scope {
        key_id: 1,
        run: config.run,
        actor: config.actor,
    };
    scope.check()?;
    if config.schema != "antigem.mcp/v1"
        || !config.policy.enabled(version)
        || !config.policy.accepts(&scope)
    {
        return Err(BAD);
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| BAD)?;
    runtime.block_on(async move {
        let (s, _) = host::initialize(
            &host::Config {
                doc_resources,
                ..Default::default()
            },
            "stdio".into(),
            host::scenario::Active::new(None),
            host::catalog::Registry::load(None)?,
            host::clock::Clock::default(),
        )?;
        s.mcp.lock().unwrap().configure(config.policy)?;
        let revision = config.inventory.revision;
        if revision != 1 {
            return Err(BAD);
        }
        s.toolbox.lock().unwrap().control(
            mock_core::toolbox::Control::Install {
                expected: 0,
                inventory: config.inventory,
            },
            0,
        )?;
        if let Some(project) = config.project {
            s.projects.lock().unwrap().open(
                Key {
                    key_id: 1,
                    run: scope.run.clone(),
                },
                project,
            )?;
        }
        serve(s, scope, version == CURRENT).await
    })
}
fn lines(tx: mpsc::Sender<Vec<u8>>) {
    let mut input = io::stdin().lock();
    let mut line = vec![];
    while let Ok(bytes) = input.fill_buf() {
        if bytes.is_empty() {
            break;
        }
        let end = bytes.iter().position(|b| *b == b'\n');
        let n = end.unwrap_or(bytes.len());
        line.extend_from_slice(&bytes[..n.min((MAX_MESSAGE + 1).saturating_sub(line.len()))]);
        input.consume(n + usize::from(end.is_some()));
        if end.is_some() && tx.blocking_send(std::mem::take(&mut line)).is_err() {
            break;
        }
    }
}
async fn serve(s: Arc<State>, scope: Scope, modern: bool) -> Result<()> {
    let (tx, mut incoming) = mpsc::channel(8);
    let (send, mut outgoing) = mpsc::channel::<Value>(16);
    std::thread::spawn(move || lines(tx));
    let writer = std::thread::spawn(move || {
        let mut stdout = io::stdout().lock();
        while let Some(v) = outgoing.blocking_recv() {
            writeln!(stdout, "{v}")
                .and_then(|_| stdout.flush())
                .map_err(|_| BAD)?;
        }
        Ok(())
    });
    while let Some(raw) = incoming.recv().await {
        let route = rpc::Route {
            scope: scope.clone(),
            stdio: true,
            session: "stdio".into(),
            modern,
        };
        let answer = if raw.len() > MAX_MESSAGE {
            problem(&Value::Null, -32600, "Message too large")
        } else {
            match decode(&raw, Format::Json) {
                Ok(v) => rpc::dispatch(&s, route, v),
                Err(_) => problem(&Value::Null, -32700, "Parse error"),
            }
        };
        match answer.content {
            Content::Empty => (),
            Content::One(v) => send.send(v).await.map_err(|_| BAD)?,
            Content::Events(mut rx) => {
                let channel = send.clone();
                tokio::spawn(async move {
                    while let Some(Packet::Json(v)) = rx.recv().await {
                        if channel.send(v).await.is_err() {
                            break;
                        }
                    }
                });
            }
        }
    }
    s.mcp.lock().unwrap().epoch += 1;
    drop(send);
    tokio::task::spawn_blocking(move || writer.join())
        .await
        .map_err(|_| BAD)?
        .map_err(|_| BAD)?
}
