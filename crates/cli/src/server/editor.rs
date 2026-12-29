//! Pure owner operations on bounded candidate documents. No live reservations.
use super::{
    State,
    routes::{Reply, error, json_reply},
};
use mock_core::{
    Diagnostic, Format, Result, decode,
    input::{Mode, Profile, Turn},
    matching::{Context, Guard, Hints},
    rules::{Position, Scenario},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const BAD: Diagnostic = Diagnostic("invalid_edit");
const JS_LIMIT: u64 = 9_007_199_254_740_991;
fn exact(v: &Value) -> bool {
    match v {
        Value::Number(v) => {
            v.as_u64().is_none_or(|n| n <= JS_LIMIT)
                && v.as_i64().is_none_or(|n| n.unsigned_abs() <= JS_LIMIT)
        }
        Value::Object(m) => m.values().all(exact),
        Value::Array(a) => a.iter().all(exact),
        _ => true,
    }
}
fn format_yaml(value: &Value, depth: usize, output: &mut String) {
    let mut child = |key: &str, v: &Value| {
        output.push_str(&"  ".repeat(depth));
        output.push_str(key);
        if v.as_object().is_some_and(|m| !m.is_empty())
            || v.as_array().is_some_and(|a| !a.is_empty())
        {
            output.push('\n');
            format_yaml(v, depth + 1, output);
        } else {
            output.push(' ');
            output.push_str(&v.to_string());
            output.push('\n');
        }
    };
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (k, v) in map {
                let key = if mock_core::session::name(k) {
                    k.clone()
                } else {
                    json!(k).to_string()
                };
                child(&format!("{key}:"), v);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for item in items {
                child("-", item)
            }
        }
        _ => output.push_str(&value.to_string()),
    }
}
fn display(v: Value) -> Value {
    let mut yaml = String::new();
    format_yaml(&v, 0, &mut yaml);
    let round = decode(yaml.as_bytes(), Format::Yaml)
        .ok()
        .is_some_and(|y| y == v);
    let can_edit = exact(&v);
    let raw = serde_json::to_string_pretty(&v).ok();
    let mut result = match Scenario::compile(v.clone()) {
        Ok(s) => json!({"valid":true,"fingerprint":s.fingerprint,"warnings":s.lint}),
        Err(e) => json!({"valid":false,"issues":issues(&v,e)}),
    };
    result["read_only"] = json!(!can_edit);
    result["yaml"] = json!(round.then_some(yaml));
    result["json"] = json!(raw);
    if can_edit {
        result["document"] = v;
    }
    result
}
fn issues(v: &Value, err: Diagnostic) -> Vec<Value> {
    let mut errors = vec![];
    let mut seen = std::collections::BTreeSet::new();
    let mut report = |field: String, code: &str| {
        if errors.len() < 32 {
            errors.push(json!({"path":field,"code":code}))
        }
    };
    if v["schema"] != "antigem.rules/v1" {
        report("/schema".into(), "unsupported_schema")
    }
    if v["revision"].as_u64().is_none_or(|n| n == 0) {
        report("/revision".into(), "invalid_revision")
    }
    if v["id"].as_str().is_none_or(str::is_empty) {
        report("/id".into(), "missing_id")
    }
    if let Some(rules) = v["rules"].as_array() {
        if rules.is_empty() || rules.len() > 256 {
            report("/rules".into(), "rule_count")
        }
        for (i, r) in rules.iter().enumerate() {
            let root = format!("/rules/{i}");
            if r["id"]
                .as_str()
                .is_none_or(|s| s.is_empty() || !seen.insert(s))
            {
                report(format!("{root}/id"), "invalid_rule_id")
            }
            if r["priority"].as_i64().is_none() {
                report(format!("{root}/priority"), "priority_required")
            }
            if let Some(guard) = r.get("when")
                && let Err(e) = Guard::compile(guard)
            {
                report(format!("{root}/when"), e.0)
            }
            if let Some(selection) = r.get("selection") {
                let n = r["sequence"].as_array().map_or(0, Vec::len);
                if serde_json::from_value::<mock_core::choice::Selection>(selection.clone())
                    .ok()
                    .is_none_or(|s| s.validate(n).is_err())
                {
                    report(format!("{root}/selection"), "invalid_distribution")
                }
            }
            if r.get("sequence").is_some() == r.get("actions").is_some() {
                report(format!("{root}/actions"), "select_one_reply_mode")
            }
            if let Some(w) = r.get("wire")
                && serde_json::from_value::<mock_core::dialects::Wire>(w.clone())
                    .ok()
                    .is_none_or(|w| w.validate().is_err())
            {
                report(format!("{root}/wire"), "invalid_wire")
            }
        }
    } else {
        report("/rules".into(), "rules_required")
    }
    if errors.is_empty() {
        let path = if err.0.contains("generator") || err.0.contains("loop") {
            "/generators"
        } else if err.0.contains("template") {
            "/templates"
        } else if err.0.contains("session") || err.0.contains("state") {
            "/session"
        } else if err.0.contains("driver") {
            "/driver"
        } else {
            "/"
        };
        errors.push(json!({"path":path,"code":err.0}))
    }
    errors
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Action {
    action: String,
    document: Value,
    format: String,
    source: Vec<String>,
    name: String,
    request: Value,
    provider: Option<String>,
    actor: Option<String>,
    state: Option<String>,
    account: Option<String>,
    turn: Option<u32>,
    seed: Option<u64>,
    path: Option<String>,
    attempt: Option<u32>,
    vars: Value,
    forced: Option<String>,
}
fn evaluate(doc: Scenario, c: &Action) -> Result<Value> {
    let p = c.provider.as_deref().unwrap_or("openai");
    let route = match p {
        "openai" => "chat",
        "anthropic" => "messages",
        "gemini" => "generate_content",
        _ => return Err(BAD),
    };
    let turn = Turn::chat(
        c.request.clone(),
        Profile {
            tools: true,
            images: true,
            stream: true,
            reasoning: true,
            max_output: 536870912,
            ..Default::default()
        },
        Mode::Strict,
    )
    .map_err(|e| Diagnostic(e.code))?;
    let initial = doc.session.as_ref().map(|s| s.initial.clone());
    let state = c.state.clone().or(initial);
    let vars = if c.vars.is_null() {
        if let Some(flow) = &doc.session
            && let Some(step) = state.as_ref().and_then(|v| flow.states.get(v))
        {
            json!(step.set)
        } else {
            json!({})
        }
    } else {
        c.vars.clone()
    };
    let hints = Hints {
        actor: c.actor.clone(),
        state,
        turn: c.turn.unwrap_or(1),
        event: Some(u64::from(c.turn.unwrap_or(1))),
        account: c.account.clone().or(Some("default".into())),
        seed: c.seed,
        force: c.forced.clone(),
        route: Some(route.into()),
        attempt: c.attempt.unwrap_or(1),
        vars,
        ..Default::default()
    };
    let sample = c
        .path
        .as_deref()
        .map(|path| Context::new(p, &turn, &hints).preview(path))
        .transpose()?;
    let decision = doc.scoped(p, &turn, &mut Position::default(), false, &hints);
    let mut result = json!({"decision":decision,"fields":turn.metadata(),"plan":decision.plan,"sample":sample,
        "warnings":doc.lint,"digest":doc.fingerprint});
    if let Some(id) = &decision.winner {
        result["distribution"] = doc.distribution(id, &hints)?;
    }
    Ok(result)
}
fn operation(mut c: Action) -> Result<Value> {
    if c.action == "example" {
        let (bytes, format): (&[u8], Format) = match c.name.as_str() {
            "hello" => (
                include_bytes!("../../../../examples/hello.json"),
                Format::Json,
            ),
            "lost-confirmation" => (
                include_bytes!("../../../../examples/lost-confirmation.yaml"),
                Format::Yaml,
            ),
            "one-gib" => (
                include_bytes!("../../../../examples/one-gib.yaml"),
                Format::Yaml,
            ),
            "long-run" => (
                include_bytes!("../../../../examples/long-run.yaml"),
                Format::Yaml,
            ),
            "probability" => (
                include_bytes!("../../../../examples/probability.yaml"),
                Format::Yaml,
            ),
            "templates" => (
                include_bytes!("../../../../examples/templates.yaml"),
                Format::Yaml,
            ),
            _ => return Err(Diagnostic("unknown_example")),
        };
        return Ok(display(decode(bytes, format)?));
    }
    if c.action == "parse" {
        let fmt = match c.format.as_str() {
            "yaml" => Format::Yaml,
            "json" => Format::Json,
            _ => return Err(BAD),
        };
        return Ok(display(decode(c.source.concat().as_bytes(), fmt)?));
    }
    if c.action == "check" {
        return Ok(display(c.document));
    }
    let doc = Scenario::compile(c.document.take())?;
    match c.action.as_str() {
        "evaluate" => evaluate(doc, &c),
        "sample" => {
            let program = doc
                .generators
                .get(&c.name)
                .ok_or(Diagnostic("unknown_generator"))?;
            let start = Instant::now();
            let samples = program.samples(|| start.elapsed() > Duration::from_secs(15))?;
            Ok(
                json!({"preview":program.preview(),"samples":samples,"tick_ms":program.emit.tick_ms}),
            )
        }
        _ => Err(BAD),
    }
}
pub(super) async fn edit(state: &State, bytes: &[u8]) -> Reply {
    let Ok(c) = mock_core::parse::<Action>(bytes, Format::Json) else {
        return error(400, BAD.0);
    };
    let Ok(permit) = state.editors.clone().try_acquire_owned() else {
        return error(429, "editor_busy");
    };
    let result = tokio::task::spawn_blocking(move || {
        let _guard = permit;
        operation(c)
    })
    .await;
    match result {
        Ok(Ok(v)) => json_reply(200, v),
        Ok(Err(e)) => error(400, e.0),
        Err(_) => error(500, "editor_failure"),
    }
}
pub(super) fn source(state: &State) -> Reply {
    let current = state.scenario.lock().unwrap().source();
    let Some(s) = current else {
        return json_reply(200, json!({"revision":0}));
    };
    json_reply(
        200,
        json!({"revision":s.revision,"fingerprint":s.fingerprint,"document":s.source(),
        "read_only":!exact(s.source())}),
    )
}
