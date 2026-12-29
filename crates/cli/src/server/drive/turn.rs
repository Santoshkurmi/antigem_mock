use super::*;
use mock_core::conversation::Request;
use reader::Reader;

pub struct Turn<'a> {
    pub args: &'a Args,
    pub scenario: &'a Scenario,
    pub driver: &'a Driver,
    pub peer: &'a Peer,
}
const TOOL: Diagnostic = Diagnostic("driver_tool");
const OBSERVE: Diagnostic = Diagnostic("missing_observation");
impl Turn<'_> {
    fn body(&self, actor: &Actor, req: &Request, stream: bool) -> Value {
        let d = self.driver;
        let reference = d.history.strategy == Strategy::Reference;
        let mut body = if reference {
            let mut body = json!({"model":d.model,"input":req.messages,"store":true});
            if let Some(id) = &actor.memory.previous_id {
                body["previous_response_id"] = json!(id)
            }
            body
        } else {
            json!({"model":d.model,"messages":req.messages,"stream":stream})
        };
        if let Some(n) = d.max_output {
            body[if reference {
                "max_output_tokens"
            } else {
                "max_completion_tokens"
            }] = json!(n);
        }
        if !d.tools.is_empty() {
            body["tools"]=Value::Array(d.tools.keys().map(|name|json!({
                "type":"function","function":{"name":name,"parameters":{"type":"object"}}
            })).collect())
        }
        body
    }
    fn tools(
        &self,
        body: &mut Value,
        proposal: Value,
        p: &mut Pending,
        used: &mut Vec<String>,
        journal: &Journal,
    ) -> Result<()> {
        let calls = proposal["tool_calls"].as_array().ok_or(TOOL)?;
        if calls.is_empty() || calls.len() + used.len() > 16 {
            return Err(TOOL);
        }
        let rows = body["messages"].as_array_mut().ok_or(TOOL)?;
        rows.push(proposal.clone());
        for call in calls {
            let id = call["id"].as_str().ok_or(TOOL)?;
            let name = call["function"]["name"].as_str().ok_or(TOOL)?;
            let data: Value =
                serde_json::from_str(call["function"]["arguments"].as_str().ok_or(TOOL)?)
                    .map_err(|_| TOOL)?;
            let text = self.driver.tools.get(name).ok_or(TOOL)?;
            let fingerprint = digest(json!([&p.input, name, data, text]).to_string());
            if used.contains(&fingerprint) {
                return Err(Diagnostic("repeated_pending_call"));
            }
            if let Some(saved) = p.effects.get(used.len()) {
                if saved != &fingerprint {
                    return Err(Diagnostic("effect_conflict"));
                }
            } else {
                // This commit *is* the synthetic effect. No external executable,
                // real file, or shell is reachable. Results remain pinned.
                p.effects.push(fingerprint.clone());
                journal.mark(p)?;
                self.args.breakpoint(p.turn, "effect")?;
            }
            used.push(fingerprint);
            rows.push(json!({"role":"tool","tool_call_id":id,"content":text}))
        }
        Ok(())
    }
    pub async fn advance(
        &self,
        state: &mut Snapshot,
        journal: &mut Journal,
        restore: Option<Pending>,
    ) -> Result<bool> {
        let n = state.turn + 1;
        let d = self.driver;
        let who = d.actor(n)?;
        let reference = d.history.strategy == Strategy::Reference;
        let stream = d.stream_every > 0 && n.is_multiple_of(d.stream_every);
        let report = stream && self.scenario.expect.per_report.is_some();
        let other: Vec<_> = state
            .actors
            .iter()
            .filter(|(name, _)| name.as_str() != who)
            .flat_map(|(_, a)| {
                a.memory
                    .facts
                    .iter()
                    .filter(|(_, f)| f.value.is_some())
                    .map(|(k, f)| f.marker(k))
            })
            .collect();
        let actor = state.actors.entry(who.into()).or_default();
        let req = d.request(
            &mut actor.memory,
            n,
            self.scenario.seed,
            self.args.choices.get(&n).copied(),
        )?;
        let mut body = self.body(actor, &req, stream);
        let input =
            digest(json!([n, &req.actor, &req.messages, &state.digest, req.choice]).to_string());
        let mut pending = restore.unwrap_or_else(|| Pending {
            turn: n,
            input: input.clone(),
            ..Default::default()
        });
        if pending.input != input || pending.turn != n {
            return Err(Diagnostic("input_diverged"));
        }
        journal.mark(&pending)?;
        self.args.breakpoint(n, "reserved")?;
        self.peer.state.clock.delay(d.think_ms).await;
        let counts = &mut state.totals;
        let mut decisions = vec![];
        let mut used = vec![];
        let mut observation = None;
        let mut wire = 0;
        let answer = loop {
            let response = self.peer.send(who, n, &body, reference).await?;
            let mut reader = Reader {
                args: self.args,
                pending: &mut pending,
                journal,
                stream,
                report,
                reference,
            };
            let answer = reader.read(response).await?;
            let record = self
                .peer
                .state
                .inspector
                .lock()
                .unwrap()
                .record(answer.id)
                .ok_or(OBSERVE)?;
            let decision = &record["decision"];
            let id = decision["winner"].as_str().ok_or(OBSERVE)?;
            if record["delivery"] != "completed" {
                return Err(OBSERVE);
            }
            *counts.hits.entry(id.to_string()).or_default() += 1;
            counts.requests += 1;
            wire += answer.wire;
            decisions.push(json!({"rule":id,"revision":decision["revision"],"draw":decision["draw"],"slot":decision["slot"]}));
            if observation.is_none() {
                let actual = std::mem::take(
                    &mut *self
                        .peer
                        .state
                        .observed
                        .as_ref()
                        .ok_or(OBSERVE)?
                        .lock()
                        .unwrap(),
                );
                if actual.is_empty()
                    || !reference
                        && actual
                            .iter()
                            .map(String::as_str)
                            .ne(req.messages.iter().map(|m| m.content.as_str()))
                {
                    return Err(Diagnostic("forwarded_context_mismatch"));
                }
                observation = Some(actual);
            }
            if let Some(msg) = answer.message {
                self.tools(&mut body, msg, &mut pending, &mut used, journal)?;
                continue;
            }
            break answer;
        };
        if used != pending.effects {
            return Err(Diagnostic("missing_effect_receipt"));
        }
        if req
            .expected
            .as_ref()
            .is_some_and(|s| answer.text != *s || s.len() as u64 != answer.bytes)
        {
            return Err(Diagnostic("reply_assertion"));
        }
        if report {
            let target = self.scenario.expect.per_report.as_ref().unwrap();
            if target.chapter_headers != answer.headers
                || target.rows != answer.rows
                || answer.markers != answer.headers
                || target.last_marker != answer.last_marker
            {
                return Err(MISMATCH);
            }
            counts.reports += 1;
        }
        let observation = observation.ok_or(OBSERVE)?;
        let mut probe = Value::Null;
        if let Some(key) = &req.probe {
            let fact = actor
                .memory
                .facts
                .get(key)
                .ok_or(Diagnostic("unknown_fact"))?;
            let contains = |x: &str| observation.iter().any(|s| s.contains(x));
            let included = contains(&fact.marker(key));
            let stale = fact
                .prior
                .iter()
                .filter(|v| **v != fact.marker(key))
                .any(|v| contains(v));
            let foreign = other
                .iter()
                .any(|x| !actor.memory.facts.iter().any(|(k, f)| f.marker(k) == *x) && contains(x));
            let recalled = fact.value.as_ref().is_some_and(|v| answer.text.contains(v));
            probe = json!({"key":key,"revision":fact.revision,"source_turn":fact.turn,
                         "included":included,"stale":stale,"foreign":foreign,"apparent_recall":recalled});
            counts.probes += 1;
            counts.included += u64::from(included);
            counts.recalled += u64::from(recalled);
            counts.stale += u64::from(stale);
            counts.foreign += u64::from(foreign);
            if req.expect_included.is_some_and(|v| v != included)
                || foreign
                || stale && matches!(d.history.strategy, Strategy::Summary | Strategy::Retrieval)
            {
                return Err(Diagnostic("context_assertion"));
            }
        }
        let key = self.peer.actor_keys[who].1;
        if reference {
            let id = answer.reply_id.as_ref().ok_or(OBSERVE)?;
            actor.memory.previous_id = Some(id.clone());
            actor.reference = self
                .peer
                .state
                .responses
                .lock()
                .unwrap()
                .snapshot(key, id)
                .ok_or(Diagnostic("missing_reference"))?;
        }
        actor.position = self.peer.state.scenario.lock().unwrap().position(key, who);
        d.remember(&mut actor.memory, &req, &answer.text, answer.bytes);
        counts.generated_bytes += answer.bytes;
        counts.wire_bytes += wire;
        counts.tool_effects += used.len() as u64;
        counts.chapters += answer.headers;
        counts.rows += answer.rows;
        counts.markers += answer.markers;
        counts.chunks += answer.chunks;
        counts.max_messages = counts.max_messages.max(req.messages.len());
        counts.window.add(&req.units);
        state.time_ms = self.peer.state.clock.now();
        if state.time_ms > self.scenario.limits.virtual_ms {
            return Err(Diagnostic("driver_time_limit"));
        }
        state.turn = n;
        let mut receipt = json!({"id":format!("{who}-{n}"),"turn":n,"actor":who,"decisions":decisions,
            "time_ms":state.time_ms,"input_sha256":pending.input,"output_sha256":answer.digest(),
            "bytes":answer.bytes,"chunks":answer.chunks,"headers":answer.headers,"rows":answer.rows,
            "markers":answer.markers,"messages":req.messages.len(),"normalized_messages":observation.len(),
            "units":req.units,"choice":req.choice,"probe":probe,"effects":used});
        state.digest = digest(receipt.to_string());
        receipt["digest"] = json!(state.digest);
        receipt["wire_bytes"] = json!(wire);
        journal.complete(state, &receipt, d)?;
        Ok(d.stop_if_reply
            .as_ref()
            .is_some_and(|v| v == &answer.text && v.len() as u64 == answer.bytes))
    }
}
