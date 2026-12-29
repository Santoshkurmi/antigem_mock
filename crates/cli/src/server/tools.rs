//! Capability checks and single-consumption receipts. This module does not
//! execute functions. Only a complete, undamaged response registers a group.
use super::{
    auth::random_id,
    native::{Error, INVALID, Request, Result, Trace, UNSUPPORTED},
};
use mock_core::{
    dialects::Wire,
    input::{Part, Role, Turn},
    toolbox::{Proposal, Scope},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    time::{Duration, Instant},
};

pub struct Call {
    pub id: String,
    pub item: String,
    pub name: String,
    pub arguments: Value,
    pub fragments: Vec<String>,
    pub invalid: bool,
}
impl Call {
    pub fn chat(&self) -> Value {
        json!({"id":self.id,"type":"function","function":{"name":self.name,"arguments":self.fragments.concat()}})
    }
    pub fn response(&self) -> Value {
        json!({"id":self.item,"type":"function_call","call_id":self.id,"name":self.name,
            "arguments":self.fragments.concat(),"status":"completed"})
    }
}

struct Batch {
    scope: Scope,
    proposals: Vec<Proposal>,
}
struct Pending {
    scope: Option<Scope>,
    run: Option<String>,
    key: u64,
    route: &'static str,
    model: String,
    refs: Vec<(String, String)>,
    expires: Instant,
}

#[derive(Default)]
pub struct Book {
    groups: VecDeque<Pending>,
    consumed: VecDeque<(u64, String)>,
}
impl Book {
    pub fn expire(&mut self) {
        self.groups.retain(|g| g.expires > Instant::now());
    }
    pub fn revoke(&mut self, id: u64) {
        self.groups.retain(|g| g.key != id);
        self.consumed.retain(|(key, _)| *key != id);
    }
    pub(super) fn accept(&mut self, req: &Request, turn: &Turn) -> Result<()> {
        let mut received = BTreeSet::new();
        for msg in turn
            .messages
            .iter()
            .rev()
            .take_while(|m| m.role == Role::Tool)
        {
            let id = msg.result.as_deref().ok_or(INVALID)?;
            if !received.insert(id) {
                return Err(Error(400, "duplicate_tool_result"));
            }
        }
        if received.is_empty() {
            return Ok(());
        }
        self.expire();
        if self
            .consumed
            .iter()
            .any(|(k, id)| *k == req.grant.id && received.contains(id.as_str()))
        {
            return Err(Error(409, "replayed_tool_result"));
        }
        let i = self
            .groups
            .iter()
            .position(|g| {
                g.key == req.grant.id
                    && g.run == req.grant.lease.tag()
                    && g.model == turn.model
                    && g.route == req.route
                    && g.refs.iter().any(|(id, _)| received.contains(id.as_str()))
            })
            .ok_or(Error(400, "unknown_or_late_call_id"))?;
        let group = &self.groups[i];
        if group.refs.len() != received.len()
            || group
                .refs
                .iter()
                .any(|(id, _)| !received.contains(id.as_str()))
        {
            return Err(Error(400, "incomplete_or_mixed_call_ids"));
        }
        for (id, name) in &group.refs {
            if turn.messages.iter().any(|m| {
                m.result.as_ref() == Some(id) && m.result_name.as_ref().is_some_and(|n| n != name)
            }) {
                return Err(Error(400, "tool_name_mismatch"));
            }
        }
        if let Some(scope) = &group.scope {
            if super::toolbox::scope(req.grant).as_ref().ok() != Some(scope) {
                return Err(Error(403, "tool_actor_mismatch"));
            }
            let mut returns = vec![];
            for msg in turn
                .messages
                .iter()
                .rev()
                .take_while(|m| m.role == Role::Tool)
            {
                let [Part::Text(raw)] = msg.parts.as_slice() else {
                    return Err(Error(400, "tool_receipt_text_required"));
                };
                let content = mock_core::decode(raw.as_bytes(), mock_core::Format::Json)
                    .unwrap_or_else(|_| Value::String(raw.clone()));
                returns.push((msg.result.clone().ok_or(INVALID)?, content, msg.failed));
            }
            req.state
                .toolbox
                .lock()
                .unwrap()
                .submit_results(
                    scope,
                    &returns,
                    req.state.clock.now(),
                    req.state.stage.is_none(),
                )
                .map_err(|e| Error(409, e.0))?;
        }
        if req.state.stage.is_some() {
            return Ok(());
        }
        let g = self.groups.remove(i).expect("selected pending group");
        for (id, _) in g.refs {
            if self.consumed.len() >= 1024 {
                self.consumed.pop_front();
            }
            self.consumed.push_back((g.key, id))
        }
        Ok(())
    }
}

fn policy(turn: &Turn, calls: &[Call]) -> Result<()> {
    let b = &turn.native;
    let mut required = false;
    let mut forbidden = false;
    let mut parallel = true;
    let mut allowed = vec![];
    if let Some(choice) = b.get("tool_choice") {
        match choice.as_str().or_else(|| choice["type"].as_str()) {
            Some("none") => forbidden = true,
            Some("required" | "any") => required = true,
            Some("auto") => {}
            Some("function" | "tool") => {
                required = true;
                allowed.push(
                    choice["name"]
                        .as_str()
                        .or_else(|| choice["function"]["name"].as_str())
                        .ok_or(INVALID)?,
                )
            }
            _ => return Err(INVALID),
        }
        if choice["disable_parallel_tool_use"] == true {
            parallel = false
        }
    }
    if let Some(p) = b.get("parallel_tool_calls") {
        parallel = p.as_bool().ok_or(INVALID)?;
    }
    if let Some(c) = b["toolConfig"].get("functionCallingConfig") {
        match c["mode"].as_str() {
            Some("NONE") => forbidden = true,
            Some("ANY") => required = true,
            Some("AUTO" | "VALIDATED") => {}
            _ => return Err(INVALID),
        }
        if let Some(names) = c.get("allowedFunctionNames") {
            for n in names.as_array().ok_or(INVALID)? {
                allowed.push(n.as_str().ok_or(INVALID)?)
            }
        }
    }
    if required && calls.is_empty() {
        return Err(Error(400, "tool_required"));
    }
    if forbidden && !calls.is_empty() {
        return Err(Error(400, "tool_forbidden"));
    }
    if !parallel && calls.len() > 1 {
        return Err(Error(400, "parallel_disabled"));
    }
    if !allowed.is_empty() && calls.iter().any(|c| !allowed.contains(&c.name.as_str())) {
        return Err(Error(400, "named_tool_mismatch"));
    }
    for call in calls {
        let schema = turn
            .tool_schemas
            .get(&call.name)
            .ok_or(Error(400, "tool_not_offered"))?;
        if !call.invalid && !mock_core::schema::matches(schema, &call.arguments) {
            return Err(Error(400, "tool_argument_schema"));
        }
    }
    Ok(())
}

impl Request<'_> {
    pub fn calls(&self, turn: &Turn, wire: &Wire, trace: &mut Trace) -> Result<Vec<Call>> {
        let mut calls = vec![];
        for spec in &wire.calls {
            if spec.invalid_json && self.provider != super::auth::Provider::Openai {
                return Err(UNSUPPORTED);
            }
            let fragments = spec.fragments.clone().unwrap_or_else(|| {
                let raw = spec.arguments.to_string();
                vec!["{".to_string(), raw[1..].to_string()]
            });
            calls.push(Call {
                id: random_id("call_").map_err(|_| Error(503, "entropy_unavailable"))?,
                item: random_id("fc_").map_err(|_| Error(503, "entropy_unavailable"))?,
                name: spec.name.clone(),
                arguments: spec.arguments.clone(),
                fragments,
                invalid: spec.invalid_json,
            });
        }
        // Older provider-specific fixtures must obey the same choice policy.
        let portable = calls.len();
        if self.provider == super::auth::Provider::Anthropic
            && let Some(m) = &wire.anthropic
        {
            for block in &m.additional_blocks {
                if let mock_core::dialects::Block::ToolUse { id, name, input } = block {
                    calls.push(Call {
                        id: id.clone(),
                        name: name.clone(),
                        item: String::new(),
                        arguments: input.clone(),
                        fragments: vec![],
                        invalid: false,
                    });
                }
            }
        }
        if self.provider == super::auth::Provider::Gemini
            && let Some(g) = &wire.gemini
            && let Some(f) = &g.function
        {
            calls.push(Call {
                id: "mock_call".into(),
                name: f.name.clone(),
                item: String::new(),
                arguments: f.args.clone(),
                fragments: vec![],
                invalid: false,
            });
        }
        if calls.len() != portable && portable != 0 {
            return Err(Error(400, "mixed_tool_fixture"));
        }
        policy(turn, &calls)?;
        let batch = if let Some(offer) = self.grant.tool_offer
            && !calls.is_empty()
        {
            if calls.len() != portable
                || calls.iter().any(|c| c.invalid)
                || self.state.stage.is_some()
            {
                return Err(UNSUPPORTED);
            }
            let scope = super::toolbox::scope(self.grant).map_err(|e| Error(400, e.0))?;
            let mut registry = self.state.toolbox.lock().unwrap();
            let mut proposals = vec![];
            for call in &calls {
                let tool = registry
                    .inventory()
                    .and_then(|i| i.get(&scope, &call.name))
                    .map_err(|e| Error(400, e.0))?;
                proposals.push(Proposal {
                    call_id: call.id.clone(),
                    tool: call.name.clone(),
                    offer,
                    revision: tool.revision,
                    turn: u64::from(self.grant.hints.turn.max(1)),
                    arguments: call.arguments.clone(),
                    timeout_ms: 30000,
                });
            }
            registry
                .provider(
                    &scope,
                    proposals.clone(),
                    trace.id,
                    self.state.clock.now(),
                    false,
                )
                .map_err(|e| Error(400, e.0))?;
            Some(Batch { scope, proposals })
        } else {
            None
        };
        calls.truncate(portable);
        self.state.tools.lock().unwrap().accept(self, turn)?;
        if !calls.is_empty() && !calls.iter().any(|c| c.invalid) {
            self.linked(
                turn,
                trace,
                batch,
                calls
                    .iter()
                    .map(|c| (c.id.clone(), c.name.clone()))
                    .collect(),
            )
        }
        Ok(calls)
    }

    pub fn tool_error(&self, turn: &Turn, e: Error) -> super::routes::Reply {
        let mut value = super::discovery::problem(self.provider, e.0, e.1);
        let expected = match self.provider {
            super::auth::Provider::Openai if self.route == "openai.chat" => {
                "messages[].tool_call_id"
            }
            super::auth::Provider::Openai => "input[].call_id",
            super::auth::Provider::Anthropic => "messages[].content[].tool_use_id",
            super::auth::Provider::Gemini if self.route.ends_with("interactions") => {
                "input[].call_id"
            }
            super::auth::Provider::Gemini => "contents[].parts[].functionResponse.id",
        };
        let book = self.state.tools.lock().unwrap();
        let ids = turn
            .messages
            .iter()
            .rev()
            .take_while(|m| m.role == Role::Tool)
            .filter_map(|m| m.result.as_deref())
            .collect::<BTreeSet<_>>();
        let group = book.groups.iter().find(|g| {
            g.key == self.grant.id
                && g.run == self.grant.lease.tag()
                && g.model == turn.model
                && g.route == self.route
                && g.refs.iter().any(|(id, _)| ids.contains(id.as_str()))
        });
        let missing = group
            .map(|g| {
                g.refs
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, _))| !ids.contains(id.as_str()))
                    .map(|(i, (_, name))| json!({"index":i,"name":name}))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        value["error"]["mock_detail"] = json!({"expected":expected,"missing":missing});
        super::routes::json_reply(e.0, value)
    }

    pub fn pending(&self, turn: &Turn, trace: &mut Trace, refs: Vec<(String, String)>) {
        self.linked(turn, trace, None, refs)
    }
    fn linked(
        &self,
        turn: &Turn,
        trace: &mut Trace,
        batch: Option<Batch>,
        refs: Vec<(String, String)>,
    ) {
        let keys = self.state.keys.clone();
        let book = self.state.tools.clone();
        let world = self.state.toolbox.clone();
        let clock = self.state.clock.clone();
        let trace_id = trace.id;
        let pending = Pending {
            scope: batch.as_ref().map(|v| v.scope.clone()),
            run: self.grant.lease.tag(),
            key: self.grant.id,
            route: self.route,
            model: turn.model.clone(),
            refs,
            expires: self
                .grant
                .expires
                .min(Instant::now() + Duration::from_secs(300)),
        };
        trace.calls_pending.push(Box::new(move || {
            if !keys.lock().unwrap().is_live(pending.key) {
                return;
            }
            if let Some(batch) = batch
                && world
                    .lock()
                    .unwrap()
                    .provider(&batch.scope, batch.proposals, trace_id, clock.now(), true)
                    .is_err()
            {
                return;
            }
            let mut ledger = book.lock().unwrap();
            ledger.expire();
            if ledger.groups.len() >= 256 {
                ledger.groups.pop_front();
            }
            ledger.groups.push_back(pending);
        }));
    }
}
