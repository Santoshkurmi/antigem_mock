//! One Chat Completions choice. Hyper polls one paced event at a time.
//! Dropping the HTTP body cancels production, including any pending sleep.
use super::{
    State,
    auth::{Grant, Provider},
    discovery, inspect,
    native::{Events, Trace},
    output,
    routes::{Reply, json_reply},
    scenario,
};
use hyper::{body::Bytes, http::request::Parts};
use mock_core::{
    dialects::{Output, OutputMode},
    schedule::{Kind, Schedule},
};
use mock_core::{
    input::Mode,
    rules::{Finish, ResponsePlan, Usage},
};
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Instant};
fn problem(status: u16, code: &str) -> Reply {
    json_reply(status, discovery::problem(Provider::Openai, status, code))
}

pub fn complete(parts: &Parts, body: &[u8], grant: &Grant, state: &State) -> Reply {
    let request_head = parts;
    let parts_path = parts.uri.path();
    let start = Instant::now();
    let catalog = grant
        .pinned
        .clone()
        .unwrap_or_else(|| state.registry.lock().unwrap().current.clone());
    let mut view = json!({"method":"POST","route":"openai.chat","revision":catalog.revision,"key_id":grant.id,
        "policy":"strict","request_bytes":body.len(),"delivery":"pending"});
    if parts.uri.path() == "/openai/v1/generate" {
        view["route"] = "/v1/generate".into()
    }
    let mut selected = None;
    let mut exchange = None;
    let mut schedule = Schedule::default();
    let mut failure = None;
    let mut stream = false;
    let mut model = String::new();
    let mut include_usage = false;
    if parts.uri.query().is_some() {
        failure = Some(problem(400, "invalid_query"))
    } else {
        match inspect::normalize(body, &catalog, Some(grant), Mode::Strict) {
            Err((s, e)) => {
                view["issue"] = json!(e);
                failure = Some(inspect::invalid(s, &e))
            }
            Ok(turn) => {
                view["fields"] = turn.metadata();
                if let Some(m) = catalog.resolve(Provider::Openai, &turn.model)
                    && let Err(e) = output::check_context(&turn, m.context)
                {
                    return e.reply(Provider::Openai);
                }
                let schema = match output::requested(&turn) {
                    Ok(s) => s,
                    Err(e) => return e.reply(Provider::Openai),
                };
                stream = turn.stream;
                model = turn.model.clone();
                include_usage = turn.native["stream_options"]["include_usage"] == true;
                let unsupported = !turn.native["reasoning_effort"].is_null()
                    || turn.messages.iter().any(|m| {
                        m.result.is_none()
                            && m.parts
                                .iter()
                                .any(|p| matches!(p, mock_core::input::Part::Image))
                    });
                if unsupported {
                    failure = Some(problem(400, "unsupported_generation"))
                } else if stream && state.no_stream {
                    failure = Some(problem(400, "stream_disabled"))
                } else if let Some(mut decision) = scenario::choose(&turn, grant, state, true) {
                    if decision.wire.reasoning.is_some() {
                        failure = Some(problem(400, "reasoning_use_responses"));
                    }
                    selected = decision.plan.take();
                    schedule = decision.wire.schedule.clone();
                    if let Some(code) = decision.reason {
                        failure = Some(problem(409, code))
                    }
                    view["decision"] = json!(decision);
                    exchange = Some((turn, decision.wire, schema, decision.generator));
                } else {
                    failure = Some(problem(409, "scenario_missing"))
                }
            }
        }
    }
    if let Some(ResponsePlan::Error(e)) = &selected {
        let mut response = problem(e.status, &e.code);
        if let Some(seconds) = e.retry_after_seconds {
            response.headers_mut().insert("retry-after", seconds.into());
        }
        failure = Some(response)
    }
    if matches!(
        &selected,
        Some(ResponsePlan::Message {
            finish: Finish::Failed,
            ..
        })
    ) {
        failure = Some(problem(500, "scripted_failure"))
    }
    if !stream
        && matches!(
            &selected,
            Some(ResponsePlan::Message {
                finish: Finish::Interrupted,
                ..
            })
        )
    {
        failure = Some(problem(400, "interruption_requires_stream"))
    }
    view["status"] = failure.as_ref().map_or(200, |r| r.status().as_u16()).into();
    view["normalize_us"] = (start.elapsed().as_micros() as u64).into();
    let id = state.inspector.lock().unwrap().remember(view);
    let mut observation = Trace::new(id, state, start, schedule);
    observation.incident = grant.incident.clone();
    let mut reply = if let Some(error) = failure {
        observation.mark("rejected");
        error
    } else if let Some(ResponsePlan::Message {
        mut parts,
        mut finish,
        mut usage,
    }) = selected
    {
        let (turn, wire, schema, generator) = exchange.expect("matching turn");
        let ndjson = parts_path == "/openai/v1/generate";
        if let Some(program) = generator {
            return super::large::serve(
                state,
                grant,
                program,
                &turn,
                observation,
                if ndjson {
                    super::large::Format::Ndjson
                } else {
                    super::large::Format::Chat
                },
            );
        }
        if ndjson {
            observation.reject(400);
            return problem(400, "generator_required");
        }
        let req = super::native::Request {
            state,
            body,
            grant,
            provider: Provider::Openai,
            route: "openai.chat",
        };

        let settings = &wire.output;
        if let Err(e) = output::prepare(
            &turn,
            settings,
            schema.as_ref(),
            &mut parts,
            &mut usage,
            &mut finish,
        ) {
            observation.reject(e.0);
            return e.reply(Provider::Openai);
        }
        let n = output::choices(&turn, settings).expect("validated choices");
        if n > 1 && !wire.calls.is_empty() {
            observation.reject(400);
            return problem(400, "multi_choice_tools_unsupported");
        }
        let calls = match req.calls(&turn, &wire, &mut observation) {
            Ok(calls) => calls,
            Err(e) => {
                observation.reject(e.0);
                return req.tool_error(&turn, e);
            }
        };
        let data = Completion {
            id: format!("chatcmpl-mock-{id}"),
            model,
            parts: parts.into(),
            finish,
            usage,
            include_usage,
            settings: wire.output,
            choices: n,
            logprobs: turn.native["logprobs"] == true,
        };
        if stream {
            let mut events = Events::new();
            events.named(
                Kind::Start,
                data.chunk(json!({"role":"assistant","content":""}), None),
            );
            let mut first = true;
            for part in &data.parts {
                let mut deltas = vec![];
                for i in 0..data.choices {
                    let text = if i == 0 {
                        part
                    } else if first {
                        &data.settings.alternatives[i - 1]
                    } else {
                        continue;
                    };
                    let mut delta = match data.settings.mode {
                        OutputMode::Refusal => json!({"refusal":text}),
                        OutputMode::Filtered => continue,
                        _ => json!({"content":text}),
                    };
                    if data.settings.citation.is_some() {
                        delta["annotations"] = data.citations(text)
                    }
                    let mut choice = json!({"delta":delta,"index":i,"finish_reason":null});
                    if data.logprobs {
                        choice["logprobs"] =
                            output::probabilities(text, data.settings.logprob.unwrap_or(-0.1))
                    }
                    deltas.push(choice);
                }
                if !deltas.is_empty() {
                    events.named(Kind::Text, data.record(deltas.into()))
                }
                first = false;
            }
            for (i, call) in calls.iter().enumerate() {
                events.named(
                    Kind::Other,
                    data.chunk(
                        json!({"tool_calls":[{"index":i,"type":"function","id":call.id,
                    "function":{"name":call.name,"arguments":""}}]}),
                        None,
                    ),
                )
            }
            for frag in 0..calls.iter().map(|c| c.fragments.len()).max().unwrap_or(0) {
                for (i, call) in calls.iter().enumerate() {
                    if let Some(arg) = call.fragments.get(frag) {
                        events.named(
                            Kind::Arguments,
                            data.chunk(
                                json!({"tool_calls":[{"index":i,"function":{"arguments":arg}}]}),
                                None,
                            ),
                        )
                    }
                }
            }
            let status = if matches!(data.finish, Finish::Interrupted) {
                "interrupted"
            } else {
                events.named(
                    Kind::Stop,
                    data.chunk(
                        json!({}),
                        Some(if calls.is_empty() {
                            data.reason()
                        } else {
                            json!("tool_calls")
                        }),
                    ),
                );
                if data.include_usage && data.usage.is_some() {
                    events.named(Kind::Usage, data.chunk(Value::Null, None))
                }
                events.named(Kind::End, Bytes::from_static(b"data: [DONE]\n\n"));
                "completed"
            };
            events.reply(observation, status, "text/event-stream", None)
        } else {
            let mut value = data.plain();
            if !calls.is_empty() {
                value["choices"][0]["message"]["tool_calls"] = calls
                    .iter()
                    .map(super::tools::Call::chat)
                    .collect::<Vec<_>>()
                    .into();
                value["choices"][0]["finish_reason"] = "tool_calls".into();
            }
            super::presets::decorate(request_head, &mut value);
            let reply = json_reply(200, value);
            observation.mark("completed");
            reply
        }
    } else {
        observation.mark("rejected");
        problem(500, "missing_plan")
    };
    reply.headers_mut().insert("x-mock-request-id", id.into());
    reply
}

struct Completion {
    id: String,
    model: String,
    parts: VecDeque<String>,
    finish: Finish,
    usage: Option<Usage>,
    include_usage: bool,
    settings: Output,
    choices: usize,
    logprobs: bool,
}
impl Completion {
    fn usage(&self) -> Value {
        let Some(u) = self.usage else {
            return Value::Null;
        };
        let s = &self.settings;
        let mut v = json!({"prompt_tokens":u.input,"completion_tokens":u.output,"total_tokens":output::total(s,u)});
        if s.cached != 0 || s.audio_input != 0 {
            v["prompt_tokens_details"] =
                json!({"cached_tokens":s.cached,"audio_tokens":s.audio_input})
        }
        if s.reasoning != 0 || s.audio_output != 0 {
            v["completion_tokens_details"] =
                json!({"reasoning_tokens":s.reasoning,"audio_tokens":s.audio_output})
        }
        v
    }
    fn reason(&self) -> Value {
        if self.settings.mode == OutputMode::Filtered {
            json!("content_filter")
        } else {
            json!(self.finish)
        }
    }
    fn citations(&self, text: &str) -> Value {
        let Some(url) = &self.settings.citation else {
            return json!([]);
        };
        json!([{"type":"url_citation","url_citation":{"url":url,"title":"Fixture source","start_index":0,"end_index":text.chars().count()}}])
    }
    fn plain(&self) -> Value {
        let content: String = self.parts.iter().map(String::as_str).collect();
        let mut choices = vec![];
        for i in 0..self.choices {
            let text = if i == 0 {
                &content
            } else {
                &self.settings.alternatives[i - 1]
            };
            let mut msg = json!({"role":"assistant","content":text});
            if self.settings.mode == OutputMode::Refusal {
                msg["refusal"] = text.clone().into();
                msg["content"] = Value::Null
            }
            if self.settings.mode == OutputMode::Filtered {
                msg["content"] = Value::Null
            }
            if self.settings.citation.is_some() {
                msg["annotations"] = self.citations(text)
            }
            let mut c = json!({"index":i,"message":msg,"finish_reason":self.reason()});
            if self.logprobs && !msg["content"].is_null() {
                c["logprobs"] = output::probabilities(text, self.settings.logprob.unwrap_or(-0.1))
            }
            choices.push(c)
        }
        let mut out = json!({"id":self.id,"object":"chat.completion","created":0,"model":self.model,"choices":choices});
        if self.usage.is_some() {
            out["usage"] = self.usage()
        }
        out
    }
    fn chunk(&self, delta: Value, finish: Option<Value>) -> Bytes {
        let usage = delta.is_null();
        let choices = if usage {
            json!([])
        } else {
            (0..self.choices)
                .map(|index| json!({"index":index,"delta":delta,"finish_reason":finish}))
                .collect::<Vec<_>>()
                .into()
        };
        self.record(choices)
    }
    fn record(&self, choices: Value) -> Bytes {
        let usage = choices.as_array().unwrap().is_empty();
        let mut record = json!({"id":self.id,"object":"chat.completion.chunk","created":0,
            "model":self.model,"choices":choices});
        if self.include_usage {
            record["usage"] = if usage { self.usage() } else { Value::Null }
        }
        Bytes::from(format!("data: {record}\n\n"))
    }
}
