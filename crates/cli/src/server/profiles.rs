//! Owner-only dry runs. Test credentials never travel back to a model editor.
use super::{
    State,
    auth::{self, Provider, Scope},
    catalog::{Catalog, Lifecycle, Snapshot},
    discovery,
    native::Request,
    routes::{Reply, error, json_reply},
    scenario,
};
use mock_core::{Format, parse};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    expected: u64,
    catalog: Option<Snapshot>,
    provider: Provider,
    key_id: u64,
    model: String,
    prompt: String,
}
pub fn preview(state: &State, bytes: &[u8]) -> Reply {
    let Ok(input) = parse::<Preview>(bytes, Format::Json) else {
        return error(400, "invalid_preview");
    };
    if input.prompt.len() > 4096 {
        return error(400, "sample_too_long");
    }
    let Some(mut grant) = state.keys.lock().unwrap().by_id(input.key_id) else {
        return error(404, "unknown_key");
    };
    let current = state.registry.lock().unwrap().current.clone();
    if current.revision != input.expected {
        return error(409, "stale_revision");
    }
    let pinned = grant.pinned.is_some();
    let draft = input.catalog.is_some() && !pinned;
    let catalog = if let Some(s) = grant.pinned.clone() {
        s
    } else if let Some(snapshot) = input.catalog {
        match Catalog::build(Arc::new(snapshot), input.expected.saturating_add(1)) {
            Ok(s) => Arc::new(s),
            Err(e) => return error(400, e.0),
        }
    } else {
        current
    };
    let bound = grant.provider.is_none_or(|p| p == input.provider);
    let scope = |s| bound && grant.scopes.as_ref().is_none_or(|v| v.contains(&s));
    let mut rows = catalog
        .snapshot
        .models
        .iter()
        .filter(|m| {
            m.provider == input.provider
                && m.lifecycle != Lifecycle::Retired
                && scope(Scope::Models)
                && grant.allows(&m.id)
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|m| &m.id);
    if input.provider != Provider::Gemini {
        rows.reverse()
    }
    let count = rows.len();
    let listed = rows
        .iter()
        .take(100)
        .map(|m| discovery::wire(m))
        .collect::<Vec<_>>();
    let mut output = json!({"revision":catalog.revision,"pinned":pinned,"draft":draft,"visible":count,
        "models":listed,"discovery_allowed":scope(Scope::Models),"key_id":grant.id});
    if !scope(Scope::Generate) {
        output["blocked"] = json!("scope_denied");
        return json_reply(200, output);
    }
    let (name, route) = match input.provider {
        Provider::Openai => ("openai", "chat"),
        Provider::Anthropic => ("anthropic", "messages"),
        Provider::Gemini => ("gemini", "generate_content"),
    };
    grant.pinned = Some(catalog);
    grant.hints.route = Some(route.into());
    grant.hints.time_ms = state.clock.now();
    let request = Request {
        state,
        grant: &grant,
        provider: input.provider,
        route,
        body: &[],
    };
    let message = json!({"role":"user","content":input.prompt});
    let projection = json!({"model":input.model,"messages":[message]});
    let native = match input.provider {
        Provider::Openai => projection.clone(),
        Provider::Anthropic => json!({"model":input.model,"messages":[message],"max_tokens":128}),
        Provider::Gemini => json!({"contents":[{"role":"user","parts":[{"text":input.prompt}]}]}),
    };
    match request.normalize(native, projection) {
        Err(e) => output["blocked"] = json!(e.1),
        Ok(turn) => {
            if let Some(choice) = scenario::choose_for(name, &turn, &grant, state, false) {
                output["decision"] = json!(choice);
                output["plan"] = json!(choice.plan);
            } else {
                output["blocked"] = json!("scenario_missing")
            }
        }
    }
    json_reply(200, output)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rotation {
    id: u64,
    options: auth::Options,
}
pub fn rotate(s: &State, body: &[u8]) -> Reply {
    let Ok(change) = parse::<Rotation>(body, Format::Json) else {
        return error(400, "invalid_rotation");
    };
    let id = change.id;
    let Some(old) = s.keys.lock().unwrap().by_id(id) else {
        return error(409, "stale_key");
    };
    if old.until.is_some() {
        return error(409, "use_issuer");
    }
    let pin = if change.options.pin_catalog {
        match old.pinned {
            Some(pin) => Some(pin),
            None => match s.registry.lock().unwrap().pin() {
                Ok(p) => Some(p),
                Err(e) => return error(409, e.0),
            },
        }
    } else {
        None
    };
    let mut keys = s.keys.lock().unwrap();
    let (token, next) = match keys.issue(change.options, pin) {
        Ok(grant) => grant,
        Err(e) => return error(400, e.0),
    };
    if !keys.revoke(id) {
        keys.revoke(next);
        return error(409, "stale_key");
    }
    drop(keys);
    s.ledger.lock().unwrap().rotate(id, next);
    clear(s, id);
    json_reply(201, json!({"id":next,"test":token,"replaced":id}))
}

pub fn clear(s: &State, id: u64) {
    s.responses.lock().unwrap().revoke(id);
    s.google.lock().unwrap().revoke(id);
    s.reasoning.lock().unwrap().revoke(id);
    s.tools.lock().unwrap().revoke(id);
    s.toolbox.lock().unwrap().revoke(id, s.clock.now());
    s.sessions.lock().unwrap().revoke(id);
    s.faults.lock().unwrap().revoke(id);
    s.ledger.lock().unwrap().retain(|k| k != id);
}
