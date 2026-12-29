//! Prepare native bodies once in a private adapter context. Outgoing call,
//! reference and reasoning hooks wait for the real producer to finish.
use super::*;
use crate::server::{self as host, auth::Provider, native, scenario};
use http_body_util::{BodyExt, Limited};
use hyper::{
    body::Bytes,
    http::{header, request::Parts},
};
use mock_core::{input::Turn, rules::Scenario};
use std::collections::BTreeMap;

pub const LIMIT: usize = 256 * 1024;
const BAD: Diagnostic = Diagnostic("invalid_manual_reply");

#[derive(Clone)]
pub struct Input {
    pub raw: Bytes,
    pub head: Parts,
    pub grant: Grant,
    pub provider: Provider,
    pub route: &'static str,
    pub turn: Turn,
    pub suggestion: Option<Value>,
    pub source: Option<String>,
    pub synthetic: bool,
}
fn shadow(s: &State, scenario: Option<Scenario>, stage: Stage, id: u64) -> Result<State> {
    let mut sub = Arc::try_unwrap(
        host::initialize(
            &host::Config::default(),
            "composer".into(),
            scenario::Active::new(scenario),
            host::catalog::Registry::load(None)?,
            host::clock::Clock::simulated(0),
        )?
        .0,
    )
    .map_err(|_| BAD)?;
    sub.keys = s.keys.clone();
    sub.tools = s.tools.clone();
    sub.toolbox = s.toolbox.clone();
    sub.reasoning = s.reasoning.clone();
    sub.responses = s.responses.clone();
    sub.google = s.google.clone();
    sub.google_api = s.google_api;
    sub.no_stream = s.no_stream;
    sub.stage = Some(stage);
    sub.inspector.lock().unwrap().start_at(1_000_000_000 + id);
    Ok(sub)
}
fn provider_name(p: Provider) -> &'static str {
    match p {
        Provider::Openai => "openai",
        Provider::Anthropic => "anthropic",
        Provider::Gemini => "gemini",
    }
}
pub fn sensitive(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "mock-test-",
        "mock-owner-",
        "mock-viewer-",
        "mock-decision-",
        "bearer ",
        "authorization",
        "password",
        "api_key",
        "private_marker",
        "sk-",
    ]
    .iter()
    .any(|k| lower.contains(k))
}
impl Input {
    pub fn parse(
        s: &State,
        parts: &Parts,
        body: &Bytes,
        provider: Provider,
        g: &Grant,
    ) -> Result<Self> {
        if body.len() > 65536 {
            return Err(Diagnostic("manual_input_limit"));
        }
        let stage = Stage {
            probe: Some(Arc::default()),
            ..Default::default()
        };
        let service = shadow(s, None, stage.clone(), 0)?;
        let mut grant = g.clone();
        grant.incident = None;
        grant.delay = Default::default();
        grant.receipt = Default::default();
        grant.lease = Default::default();
        grant.cancel = None;
        if grant.pinned.is_none() {
            grant.pinned = Some(s.registry.lock().unwrap().current.clone())
        }
        let mut head = parts.clone();
        head.extensions.clear();
        let query = form_urlencoded::parse(parts.uri.query().unwrap_or("").as_bytes())
            .filter(|(k, _)| k != "key")
            .fold(
                form_urlencoded::Serializer::new(String::new()),
                |mut out, (key, v)| {
                    out.append_pair(&key, &v);
                    out
                },
            )
            .finish();
        head.uri = if query.is_empty() {
            parts.uri.path().parse()
        } else {
            format!("{}?{query}", parts.uri.path()).parse()
        }
        .map_err(|_| BAD)?;
        head.headers.clear();
        for k in [
            "anthropic-version",
            "anthropic-beta",
            "content-type",
            "x-mock-deadline-ms",
            "accept",
        ] {
            for v in parts.headers.get_all(k) {
                head.headers.append(k, v.clone());
            }
        }
        let _ = host::routes::provider_reply(&head, body.clone(), Some(provider), &grant, &service);
        let turn = stage
            .probe
            .unwrap()
            .lock()
            .unwrap()
            .take()
            .ok_or(Diagnostic("manual_input_unsupported"))?;
        let decision = scenario::choose_for(provider_name(provider), &turn, &grant, s, false);
        let suggestion = decision.and_then(|d| {
            d.plan
                .map(|plan| json!({"winner":d.winner,"plan":plan,"revision":d.revision}))
        });
        let source = s
            .scenario
            .lock()
            .unwrap()
            .source()
            .map(|v| v.fingerprint.clone());
        let route = match head.uri.path() {
            "/openai/v1/responses" => "/openai/v1/responses",
            "/openresponses/v1/responses" => "/openresponses/v1/responses",
            "/anthropic/v1/messages" => "/anthropic/v1/messages",
            "/anthropic-gateway/v1/messages" => "/anthropic-gateway/v1/messages",
            "/gemini/v1beta/interactions" => "/v1beta/interactions",
            "/openai/v1/chat/completions" => "openai.chat",
            _ => "/models/:generateContent",
        };
        let synthetic = parts.headers.get_all("x-mock-synthetic").iter().count() == 1
            && parts
                .headers
                .get("x-mock-synthetic")
                .is_some_and(|v| v == "true");
        Ok(Self {
            raw: body.clone(),
            head,
            grant,
            provider,
            route,
            turn,
            suggestion,
            source,
            synthetic,
        })
    }
    pub fn public(&self, s: &State) -> Value {
        let show =
            self.synthetic && s.inspector.lock().unwrap().capture_status()["enabled"] == true;
        let text = self
            .turn
            .last_user_text()
            .filter(|t| show && t.len() <= 2048 && !sensitive(t));
        let tools = self
            .turn
            .tool_schemas
            .iter()
            .filter(|(k, _)| mock_core::session::name(k))
            .map(|(k, v)| {
                let mut fields = BTreeMap::new();
                if let Some(obj) = v["properties"].as_object() {
                    for (key, spec) in obj
                        .iter()
                        .filter(|(key, _)| mock_core::session::name(key))
                        .take(32)
                    {
                        let ty = spec["type"]
                            .as_str()
                            .filter(|v| {
                                matches!(
                                    *v,
                                    "number"
                                        | "string"
                                        | "integer"
                                        | "object"
                                        | "boolean"
                                        | "array"
                                )
                            })
                            .unwrap_or("value");
                        fields.insert(key, ty);
                    }
                }
                json!({"name":k,"fields":fields})
            })
            .take(32)
            .collect::<Vec<_>>();
        let suggestion=self.suggestion.as_ref().map(|v|{
            if show&&!sensitive(&v.to_string())&&v.to_string().len()<=8192{v.clone()}else{
                json!({"winner":v["winner"],"revision":v["revision"],"plan":"Text hidden. Only opted-in synthetic messages may show suggestion content."})
            }
        });
        json!({"summary":self.turn.metadata(),"model":self.turn.model,"text":text,"tools":tools,"suggestion":suggestion})
    }
    pub fn accept_results(&self, s: &State) -> Result<()> {
        let req = native::Request {
            state: s,
            body: &self.raw,
            grant: &self.grant,
            provider: self.provider,
            route: self.route,
        };
        s.tools
            .lock()
            .unwrap()
            .accept(&req, &self.turn)
            .map_err(|e| Diagnostic(e.1))
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Draft {
    parts: Vec<String>,
    json: Option<Value>,
    thinking: Option<String>,
    usage: Option<[u32; 2]>,
    calls: Vec<Value>,
    native: serde_json::Map<String, Value>,
    pace_ms: u64,
    error_status: Option<u16>,
    interrupt_after: Option<usize>,
    record: bool,
}
pub struct Prepared {
    pub frames: Vec<String>,
    pub status: u16,
    pub mime: &'static str,
    pub pace_ms: u64,
    pub stop: Option<usize>,
    pub usage: Option<[u32; 2]>,
    pub effects: Effects,
    pub record: bool,
    pub rule: Option<Value>,
    pub editable: bool,
}

fn extend(raw: &str, fields: &serde_json::Map<String, Value>) -> Result<String> {
    if fields.is_empty() {
        return Ok(raw.into());
    }
    let Some(pos) = raw.find('{') else {
        return Ok(raw.into());
    };
    let (pre, body) = raw.split_at(pos);
    let mut obj: Value = serde_json::from_str(body).map_err(|_| BAD)?;
    let map = obj.as_object_mut().ok_or(BAD)?;
    for (k, v) in fields {
        if k.is_empty()
            || k.len() > 128
            || map.contains_key(k)
            || [
                "tool_calls",
                "function_call",
                "arguments",
                "commands",
                "stream",
            ]
            .contains(&k.as_str())
        {
            return Err(Diagnostic("reserved_native_field"));
        }
        map.insert(k.clone(), v.clone());
    }
    Ok(format!("{pre}{obj}{}", &body[body.trim_end().len()..]))
}
impl Prepared {
    pub fn patch(&mut self, index: usize, text: String) -> Result<()> {
        if !self.editable || text.len() > 8192 || sensitive(&text) {
            return Err(Diagnostic("locked_frame"));
        }
        let mut bytes = self.frames.iter().map(String::len).sum::<usize>();
        let raw = self.frames.get_mut(index).ok_or(BAD)?;
        bytes -= raw.len();
        let pos = raw.find("data: {").ok_or(BAD)? + 6;
        let mut data: Value = serde_json::from_str(&raw[pos..]).map_err(|_| BAD)?;
        let path = if data["type"] == "content_block_delta" && data["delta"]["type"] == "text_delta"
        {
            "/delta/text"
        } else {
            "/choices/0/delta/content"
        };
        let v = data
            .pointer_mut(path)
            .filter(|v| v.is_string())
            .ok_or(Diagnostic("locked_frame"))?;
        *v = json!(text);
        let changed = format!("{}{data}\n\n", &raw[..pos]);
        if bytes + changed.len() > LIMIT {
            return Err(BAD);
        }
        *raw = changed;
        self.rule = None;
        Ok(())
    }
    pub fn save(&self, id: u64, sent: usize, operator: &str, disposition: &str) -> Value {
        let events=self.frames.iter().take(sent).enumerate().map(|(i,bytes)|{
            json!({"id":format!("frame_{i}"),"actor":"operator","kind":"manual","intervention":operator,
                "at_ms":i as u64*self.pace_ms,"bytes":bytes})
        }).collect::<Vec<_>>();
        json!({"status":self.status,"disposition":disposition,"rule":self.rule,
            "timeline":{"schema":"antigem.timeline/v1","id":format!("manual_{id}"),"profile":"manual",
                "profile_revision":1,"scenario_revision":1,"seed":0,"step_limit":256,"events":events}})
    }
}
pub async fn prepare(state: &State, id: u64, input: &Input, raw: Value) -> Result<Prepared> {
    if raw.to_string().len() > 65536 || sensitive(&raw.to_string()) {
        return Err(Diagnostic("review_manual_data"));
    }
    let draft: Draft = serde_json::from_value(raw).map_err(|_| BAD)?;
    if draft.pace_ms > 10000
        || draft.parts.len() > 128
        || draft.calls.iter().any(|c| c["invalid_json"] == true)
        || draft.json.is_some() && !draft.parts.is_empty()
        || draft.interrupt_after == Some(0)
    {
        return Err(BAD);
    }
    let stage = Stage::default();
    if let Some(status) = draft.error_status {
        if !(400..=599).contains(&status) {
            return Err(BAD);
        }
        let body = host::discovery::problem(input.provider, status, "manual_error").to_string();
        return Ok(Prepared {
            frames: vec![body],
            status,
            mime: "application/json",
            pace_ms: 0,
            stop: None,
            effects: stage.effects,
            usage: None,
            record: draft.record,
            rule: None,
            editable: false,
        });
    }
    // Some providers copy caller-owned fields into the response envelope.
    // Do not preview them unless both sides opted into synthetic content.
    let native = &input.turn.native;
    if ["metadata", "instructions"]
        .iter()
        .any(|field| !native[*field].is_null())
        && (!input.synthetic
            || state.inspector.lock().unwrap().capture_status()["enabled"] != true
            || sensitive(&native.to_string()))
    {
        return Err(Diagnostic("synthetic_consent_required"));
    }
    let mut actions = draft
        .parts
        .iter()
        .map(|text| json!({"text":text}))
        .collect::<Vec<_>>();
    if let Some(value) = draft.json {
        actions.push(json!({"json":value}));
    }
    if actions.is_empty() {
        actions.push(json!({"text":""}));
    }
    if let Some([input, output]) = draft.usage {
        actions.push(json!({"usage":{"input":input,"output":output}}));
    }
    actions.push(json!({"finish":"stop"}));
    let mut wire = json!({"calls":draft.calls,"schedule":{"interval_ms":0}});
    if let Some(summary) = draft.thinking.filter(|s| !s.is_empty()) {
        wire["reasoning"] = json!({"summary":summary})
    }
    let rule = json!({"id":"operator","priority":100,"when":{"field":"model","eq":input.turn.model},
        "actions":actions,"wire":wire});
    let source = json!({"schema":"antigem.rules/v1","id":"reviewed","revision":1,"on_miss":"fail","rules":[rule]});
    let scenario = Scenario::compile(source.clone())?;
    let temp = shadow(state, Some(scenario), stage.clone(), id)?;
    let res = host::routes::provider_reply(
        &input.head,
        input.raw.clone(),
        Some(input.provider),
        &input.grant,
        &temp,
    );
    let status = res.status().as_u16();
    let mime = if res
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v == "text/event-stream")
    {
        "text/event-stream"
    } else {
        "application/json"
    };
    let bytes = Limited::new(res.into_body(), LIMIT)
        .collect()
        .await
        .map_err(|_| Diagnostic("manual_limit"))?
        .to_bytes();
    if status != 200 {
        let issue = String::from_utf8_lossy(&bytes);
        return Err(if issue.contains("tool_argument_schema") {
            Diagnostic("tool_argument_schema")
        } else if issue.contains("tool_not_offered") {
            Diagnostic("tool_not_offered")
        } else if issue.contains("reasoning") {
            Diagnostic("unsupported_thinking")
        } else {
            Diagnostic("adapter_rejected_reply")
        });
    }
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| BAD)?;
    if sensitive(&text) {
        return Err(Diagnostic("review_manual_data"));
    }
    let sse = mime == "text/event-stream";
    let mut frames = vec![];
    let rows = if sse {
        text.split_terminator("\n\n")
            .filter(|s| !s.is_empty())
            .map(|s| format!("{s}\n\n"))
            .collect()
    } else {
        vec![text]
    };
    let mut bytes = 0;
    for row in rows {
        let data = extend(&row, &draft.native)?;
        bytes += data.len();
        if bytes > LIMIT || frames.len() >= 256 || data.len() > 65536 {
            return Err(Diagnostic("manual_limit"));
        }
        frames.push(data)
    }
    if frames.is_empty() || draft.interrupt_after.is_some_and(|n| n >= frames.len()) {
        return Err(BAD);
    }
    let editable = sse
        && matches!(
            input.route,
            "openai.chat" | "/anthropic/v1/messages" | "/anthropic-gateway/v1/messages"
        );
    Ok(Prepared {
        frames,
        mime,
        status,
        pace_ms: draft.pace_ms,
        stop: draft.interrupt_after,
        usage: draft.usage,
        effects: stage.effects,
        record: draft.record,
        rule: (draft.native.is_empty() && draft.interrupt_after.is_none()).then_some(source),
        editable,
    })
}
