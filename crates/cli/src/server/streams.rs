//! A bounded SSE design surface. All test sends return to the authenticated
//! owner socket. There is no destination parameter or upstream client.
use super::{
    self as host, State,
    auth::Provider,
    manual::render,
    native::Trace,
    routes::{Reply, error, json_reply},
};
use hyper::{Request, body::Bytes};
use mock_core::{
    Diagnostic, Format, Result,
    schedule::{Kind, Schedule},
    streaming::{Mode, Record, Stream, Transport, kind},
    timeline::Archive,
};
use serde::Deserialize;
use serde_json::json;
use std::time::Instant;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Render {
        family: String,
        text: Vec<String>,
        thought: Option<String>,
        tool: Option<bool>,
        usage: Option<[u32; 2]>,
        transport: Option<Transport>,
    },
    Preview {
        document: Stream,
    },
    Compare {
        document: Stream,
        baseline: Stream,
    },
    Play {
        document: Stream,
    },
    Publish {
        document: Stream,
        expected: u64,
        rule: String,
    },
}
const BAD: Diagnostic = Diagnostic("invalid_stream_project");

async fn build(
    family: String,
    text: Vec<String>,
    thought: Option<String>,
    tool: bool,
    usage: Option<[u32; 2]>,
    transport: Transport,
) -> Result<Stream> {
    if text.is_empty() || text.len() > 128 || text.iter().map(String::len).sum::<usize>() > 32768 {
        return Err(BAD);
    }
    let stream = transport == Transport::Sse;
    let (state, _) = host::initialize(
        &host::Config::default(),
        "timeline".into(),
        host::scenario::Active::new(None),
        host::catalog::Registry::load(None)?,
        host::clock::Clock::simulated(0),
    )?;
    let g = state.keys.lock().unwrap().by_id(1).ok_or(BAD)?;
    let model = if tool { "demo-b" } else { "demo-a" };
    let messages = json!([{"role":"user","content":"Test"}]);
    let mut native = json!({"model":model,"messages":messages,"stream":stream});
    let (p, url) = match family.as_str() {
        "chat" => {
            if stream {
                native["stream_options"] = json!({"include_usage":true});
            }
            (Provider::Openai, "/openai/v1/chat/completions")
        }
        "responses" => {
            native = json!({"model":model,"input":"Test","stream":stream});
            (Provider::Openai, "/openai/v1/responses")
        }
        "messages" => {
            native["max_tokens"] = 128.into();
            (Provider::Anthropic, "/anthropic/v1/messages")
        }
        "gemini" if !tool => {
            native = json!({"contents":[{"parts":[{"text":"Test"}]}]});
            (
                Provider::Gemini,
                if stream {
                    "/gemini/v1beta/models/demo-a:streamGenerateContent?alt=sse"
                } else {
                    "/gemini/v1beta/models/demo-a:generateContent"
                },
            )
        }
        _ => return Err(BAD),
    };
    let mut draft = json!({"parts":text,"thinking":thought,"usage":usage});
    if tool {
        let spec =
            json!({"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]});
        native["tools"] = match family.as_str() {
            "chat" => {
                json!([{"type":"function","function":{"name":"read_note","parameters":spec}}])
            }
            "responses" => json!([{"type":"function","name":"read_note","parameters":spec}]),
            _ => json!([{"name":"read_note","input_schema":spec}]),
        };
        draft["calls"] =
            json!([{"name":"read_note","arguments":{"id":42},"fragments":["{\"id\":","42}"]}])
    }
    let (head, _) = Request::post(url)
        .header("anthropic-version", "2026-10-21")
        .body(())
        .map_err(|_| BAD)?
        .into_parts();
    let input = render::Input::parse(&state, &head, &Bytes::from(native.to_string()), p, &g)?;
    let plan = render::prepare(&state, 1, &input, draft).await?;
    let records = plan
        .frames
        .into_iter()
        .enumerate()
        .map(|(i, bytes)| {
            let k = if stream { kind(&bytes) } else { Kind::Text };
            Record {
                id: format!("r{i}"),
                kind: k,
                bytes,
                marker: (i == 0).then_some("first".into()),
            }
        })
        .collect();
    let program = Stream {
        schema: "antigem.stream/v1".into(),
        family,
        transport,
        mode: Mode::Valid,
        records,
        schedule: Schedule {
            interval_ms: 65,
            headers_ms: 30,
            ..Default::default()
        },
        bookmarks: vec![],
    };
    program.preview()?;
    Ok(program)
}

async fn handle(state: &State, c: Command) -> Result<Reply> {
    match c {
        Command::Render {
            family,
            text,
            thought,
            tool,
            usage,
            transport,
        } => {
            let doc = build(
                family,
                text,
                thought,
                tool.unwrap_or(false),
                usage,
                transport.unwrap_or(Transport::Sse),
            )
            .await?;
            Ok(json_reply(200, json!(doc)))
        }
        Command::Preview { document } => {
            let plan = document.preview()?;
            let timeline = plan.timeline();
            let archive = Archive::record(timeline.clone())?;
            archive.encode()?;
            Ok(json_reply(
                200,
                json!({"document":document,"plan":plan,"timeline":timeline}),
            ))
        }
        Command::Compare { document, baseline } => Ok(json_reply(
            200,
            document.preview()?.difference(&baseline.preview()?),
        )),
        Command::Play { document } => {
            let plan = document.preview()?;
            if document.schedule.before_headers_close {
                return Err(Diagnostic("headers_close_preview_only"));
            }
            let sse = document.transport == Transport::Sse;
            let mime = if sse {
                "text/event-stream"
            } else {
                "application/json"
            };
            let id = state
                .inspector
                .lock()
                .unwrap()
                .remember(json!({"route":"studio.stream","method":"POST","status":200,
                "fields":{"stream":sse},"delivery":"pending","expected_body_bytes":plan.length}));
            let trace = Trace::new(id, state, Instant::now(), document.schedule);
            let records = document
                .records
                .into_iter()
                .map(|r| (r.kind, Bytes::from(r.bytes)))
                .collect();
            Ok(host::transport::response(
                records,
                None,
                trace,
                "completed",
                mime,
                None,
            ))
        }
        Command::Publish {
            document,
            expected,
            rule,
        } => {
            document.preview()?;
            if document.transport != Transport::Sse {
                return Err(Diagnostic("unsupported_byte_edit"));
            }
            let current = state
                .scenario
                .lock()
                .unwrap()
                .source()
                .ok_or(Diagnostic("scenario_missing"))?;
            if current.revision != expected {
                return Err(Diagnostic("stale_revision"));
            }
            let mut source = current.source().clone();
            let entry = source["rules"]
                .as_array_mut()
                .and_then(|a| a.iter_mut().find(|r| r["id"] == rule))
                .ok_or(Diagnostic("unknown_rule"))?;
            entry["wire"]["schedule"] = json!(document.schedule);
            source["revision"] = expected.checked_add(1).ok_or(BAD)?.into();
            Ok(host::scenario::replace(
                json!({"scenario":source,"expected":expected})
                    .to_string()
                    .as_bytes(),
                state,
            ))
        }
    }
}
pub async fn command(state: &State, bytes: &[u8]) -> Reply {
    let Ok(c) = mock_core::parse::<Command>(bytes, Format::Json) else {
        return error(400, BAD.0);
    };
    match handle(state, c).await {
        Ok(r) => r,
        Err(e) => error(if e.0 == "stale_revision" { 409 } else { 400 }, e.0),
    }
}
