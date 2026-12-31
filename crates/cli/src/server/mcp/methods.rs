use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
type Rpc<T> = std::result::Result<T, (i64, &'static str)>;
const PARAMS: (i64, &str) = (-32602, "Invalid params");
const RESOURCE: (i64, &str) = (-32002, "Resource not found");
const PREFIX: &str = "mock://project/";
const HELP: &str = "mock://guide/start";
pub(super) const SAMPLE: &str = "fixture_sample";
pub(super) const ASK: &str = "fixture_ask";

pub(super) fn visible(d: &mock_core::toolbox::Definition, peer: &Peer) -> bool {
    d.offered(&peer.tenant)
        && peer.policy.tools.contains(&d.name)
        && d.owner != mock_core::toolbox::Owner::Client
        && (!peer.stdio || !d.needs_approval())
        && !matches!(d.name.as_str(), ASK | SAMPLE)
}
fn tools(s: &State, peer: &Peer) -> (u64, Vec<Value>) {
    let world = s.toolbox.lock().unwrap();
    let mut all = vec![];
    if let Ok(inv) = world.inventory() {
        for d in inv.tools.iter().filter(|t| visible(t, peer)) {
            let mut v = json!({"name":d.name,"description":d.description,"inputSchema":d.arguments,
                "annotations":{"readOnlyHint":d.class==mock_core::toolbox::Class::Read,"openWorldHint":false},
                "_meta":{"io.antigem/catalog":world.revision(),"io.antigem/revision":d.revision,"io.antigem/approval":d.needs_approval()}});
            if d.result["type"] == "object" {
                v["outputSchema"] = d.result.clone()
            }
            all.push(v)
        }
    }
    for (enabled, name, description) in [
        (
            peer.policy.sampling,
            SAMPLE,
            "Ask the connected test client for a synthetic sample",
        ),
        (
            peer.policy.elicitation,
            ASK,
            "Request a synthetic label from this test client",
        ),
    ] {
        if enabled {
            all.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":{},"additionalProperties":false}}))
        }
    }
    (world.revision(), all)
}
fn cache(mut value: Value, modern: bool) -> Value {
    if modern {
        value["ttlMs"] = 0.into();
        value["cacheScope"] = "private".into();
    }
    value
}
fn page(
    peer: &Peer,
    name: &str,
    revision: u64,
    mut list: Vec<Value>,
    params: &Value,
) -> Rpc<Value> {
    let size = peer.policy.page_size;
    let stamp = json!([
        peer.tenant,
        peer.epoch,
        peer.modern,
        peer.session,
        name,
        revision
    ])
    .to_string();
    let cursor = |offset: usize| {
        format!(
            "p{offset}.{:x}",
            Sha256::digest(format!("{stamp}:{offset}").as_bytes())
        )
    };
    let start = match params.get("cursor") {
        None => 0,
        Some(v) => (size..list.len())
            .step_by(size)
            .find(|n| v == &cursor(*n))
            .ok_or((-32602, "Stale or invalid cursor"))?,
    };
    let stop = (start + size).min(list.len());
    let mut result = json!({});
    if stop < list.len() {
        result["nextCursor"] = cursor(stop).into();
    }
    result[name] = Value::Array(list.drain(start..stop).collect());
    Ok(cache(result, peer.modern))
}
pub(super) fn uri(path: &str) -> String {
    let mut value = String::from(PREFIX);
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            value.push(b as char)
        } else {
            use std::fmt::Write;
            let _ = write!(&mut value, "%{b:02X}");
        }
    }
    value
}
fn mime(path: &str, kind: &str) -> &'static str {
    if kind == "binary" {
        "application/octet-stream"
    } else if path.ends_with(".md") {
        "text/markdown"
    } else {
        "text/plain"
    }
}
pub(super) fn resources(s: &State, peer: &Peer) -> (u64, Vec<Value>) {
    let mut list = vec![json!({"uri":HELP,"name":"start","mimeType":"text/plain"})];
    if s.doc_resources && peer.stdio {
        list.extend(crate::handbook::PAGES.iter().map(|(path,text)|json!({
            "uri":format!("mock://docs/{path}"), "name":path, "mimeType":"text/markdown", "size":text.len()
        })));
    }
    let files =
        s.projects
            .lock()
            .unwrap()
            .apply(&peer.key(), Some(&peer.tenant.actor), FileRequest::View);
    let Ok(view) = files else { return (0, list) };
    for entry in view["files"].as_array().into_iter().flatten() {
        if entry["kind"] == "directory" {
            continue;
        }
        let path = entry["path"].as_str().unwrap_or("");
        list.push(json!({"uri":uri(path),"name":path,"mimeType":mime(path,entry["kind"].as_str().unwrap_or("")),
            "size":entry["bytes"],"_meta":{"io.antigem/revision":entry["revision"]}}))
    }
    (view["revision"].as_u64().unwrap_or(0), list)
}
fn file(s: &State, peer: &Peer, requested: &str) -> Rpc<Value> {
    if s.doc_resources
        && peer.stdio
        && let Some(path) = requested.strip_prefix("mock://docs/")
    {
        let text = crate::handbook::exact(path).ok_or(RESOURCE)?;
        return Ok(json!({"uri":requested,"mimeType":"text/markdown","text":text}));
    }
    if requested == HELP {
        return Ok(
            json!({"uri":HELP,"mimeType":"text/plain","text":"Local fixtures only. Inspect synthetic results before use."}),
        );
    }
    let mut project = s.projects.lock().unwrap();
    let key = peer.key();
    let actor = Some(peer.tenant.actor.as_str());
    let view = project
        .apply(&key, actor, FileRequest::View)
        .map_err(|_| RESOURCE)?;
    let path = view["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["path"].as_str())
        .find(|p| uri(p) == requested)
        .ok_or(RESOURCE)?;
    let data = project
        .apply(
            &key,
            actor,
            FileRequest::Read {
                path: path.into(),
                offset: 0,
                limit: 32768,
            },
        )
        .map_err(|_| RESOURCE)?;
    let mut result =
        json!({"uri":requested,"mimeType":mime(path,data["kind"].as_str().ok_or(RESOURCE)?)});
    if data["kind"] == "binary" {
        let bytes: Vec<u8> =
            serde_json::from_value(data["octets"].clone()).map_err(|_| RESOURCE)?;
        result["blob"] = STANDARD.encode(bytes).into();
    } else {
        result["text"] = data["text"].clone()
    }
    Ok(result)
}
fn prompts(p: &Policy) -> BTreeMap<String, String> {
    if !p.templates.is_empty() {
        return p.templates.clone();
    }
    BTreeMap::from([
        (
            "review".into(),
            "Review the synthetic change for {topic}.".into(),
        ),
        (
            "summarize".into(),
            "Summarize the fixture about {topic}.".into(),
        ),
    ])
}
pub(super) fn answer(s: &State, peer: &Peer, method: &str, p: &Value) -> Rpc<Value> {
    let policy = &peer.policy;
    match method {
        "server/discover" if peer.modern => Ok(cache(
            json!({"supportedVersions":[CURRENT],"capabilities":policy.caps(),
            "instructions":"Local synthetic peer. No remote inference."}),
            true,
        )),
        "ping" if !peer.modern => Ok(json!({})),
        "tools/list" => {
            let (revision, tools) = tools(s, peer);
            page(peer, "tools", revision, tools, p)
        }
        "prompts/list" if policy.prompts => {
            let list = prompts(policy)
                .into_keys()
                .map(|name| {
                    json!({"name":name,
                "arguments":[{"name":"topic","description":"Synthetic subject","required":true}]})
                })
                .collect();
            page(
                peer,
                "prompts",
                s.mcp.lock().unwrap().prompt_revision,
                list,
                p,
            )
        }
        "prompts/get" if policy.prompts => {
            let args = p["arguments"]
                .as_object()
                .filter(|v| v.len() == 1)
                .ok_or(PARAMS)?;
            let topic = args
                .get("topic")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 512 && !mock_core::pack::sensitive(s))
                .ok_or(PARAMS)?;
            let templates = prompts(policy);
            let template = templates
                .get(p["name"].as_str().ok_or(PARAMS)?)
                .ok_or(PARAMS)?;
            Ok(
                json!({"messages":[{"role":"user","content":{"type":"text","text":template.replace("{topic}",topic)}}]}),
            )
        }
        "resources/list" if policy.resources => {
            let (version, items) = resources(s, peer);
            page(peer, "resources", version, items, p)
        }
        "resources/templates/list" if policy.resources => page(
            peer,
            "resourceTemplates",
            peer.epoch,
            vec![json!({"uriTemplate":"mock://project/{+path}","name":"Virtual project file"})],
            p,
        ),
        "resources/read" if policy.resources => Ok(cache(
            json!({"contents":[file(s,peer,p["uri"].as_str().ok_or(PARAMS)?)?]}),
            peer.modern,
        )),
        "resources/subscribe" | "resources/unsubscribe"
            if policy.resources && policy.subscriptions && !peer.modern =>
        {
            let url = p["uri"].as_str().ok_or(PARAMS)?;
            if method == "resources/subscribe" {
                file(s, peer, url)?;
            }
            let mut hub = s.mcp.lock().unwrap();
            let subscriptions = &mut hub
                .sessions
                .get_mut(&peer.session)
                .ok_or(PARAMS)?
                .subscribed;
            if method == "resources/subscribe" {
                if subscriptions.len() >= 32 {
                    return Err(PARAMS);
                }
                subscriptions.insert(url.to_owned());
            } else {
                subscriptions.remove(url);
            }
            Ok(json!({}))
        }
        "logging/setLevel" if !peer.modern => {
            if !matches!(
                p["level"].as_str(),
                Some(
                    "debug"
                        | "info"
                        | "notice"
                        | "warning"
                        | "error"
                        | "critical"
                        | "alert"
                        | "emergency"
                )
            ) {
                return Err(PARAMS);
            }
            s.mcp
                .lock()
                .unwrap()
                .sessions
                .get_mut(&peer.session)
                .ok_or(PARAMS)?
                .logging = log_enabled(&p["level"]);
            Ok(json!({}))
        }
        _ => Err((-32601, "Method not found")),
    }
}
