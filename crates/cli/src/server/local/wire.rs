use super::*;

fn fields(v: &Value, keys: &[&str]) -> Result<()> {
    if !v
        .as_object()
        .is_some_and(|m| m.keys().all(|k| keys.contains(&k.as_str())))
    {
        return Err(Diagnostic("unsupported_local_option"));
    }
    Ok(())
}
fn bool_field(v: &Value, key: &str, default: bool) -> Result<bool> {
    v.get(key)
        .map(|b| b.as_bool().ok_or(BAD))
        .unwrap_or(Ok(default))
}
fn options(v: &Value) -> Result<()> {
    if let Some(value) = v.get("temperature")
        && !value.as_f64().is_some_and(|n| (0.0..=2.0).contains(&n))
    {
        return Err(BAD);
    }
    for key in ["top_k", "max_tokens", "num_predict", "n_predict"] {
        if let Some(value) = v.get(key)
            && !value.as_u64().is_some_and(|n| (1..=4096).contains(&n))
        {
            return Err(BAD);
        }
    }
    Ok(())
}
fn now(v: Value) -> Action {
    Action::Now(json_reply(200, v))
}
fn json(v: Value, work: Work) -> Action {
    Action::Later(Delivery {
        mime: "application/json",
        start: None,
        end: Bytes::from(v.to_string()),
        work,
    })
}
fn lines(first: Value, last: Value, work: Work) -> Action {
    Action::Later(Delivery {
        mime: "application/x-ndjson",
        start: Some(Bytes::from(format!("{first}\n"))),
        end: Bytes::from(format!("{last}\n")),
        work,
    })
}
fn stream(first: Value, last: Value, work: Work) -> Action {
    Action::Later(Delivery {
        mime: "text/event-stream",
        start: Some(Bytes::from(format!("data: {first}\n\n"))),
        end: Bytes::from(format!("data: {last}\n\ndata: [DONE]\n\n")),
        work,
    })
}
fn get(n: &Node, path: &str) -> Result<Action> {
    let installed = || n.models.iter().filter(|(_, m)| m.installed);
    let ollama = |(id, m): (&String, &Model)| json!({"name":id,"model":id,"size":m.size*1048576,"details":{"family":"mock"}});
    let compatible = || {
        now(
            json!({"object":"list","data":installed().map(|(name,_)|json!({"id":name,"owned_by":"mock","object":"model","created":0})).collect::<Vec<_>>()}),
        )
    };
    Ok(match path {
        "ollama/api/version" => now(json!({"version":"0.40.26"})),
        "ollama/api/tags" => now(json!({"models":installed().map(ollama).collect::<Vec<_>>()})),
        "ollama/api/ps" => now(
            json!({"models":installed().filter(|(_,m)|matches!(m.stage,Available|Busy)).map(ollama).collect::<Vec<_>>()}),
        ),
        "lmstudio/api/v1/models" => now(json!({"models":installed().map(|(id,m)|{
            let loaded=if m.instance!=0{vec![json!({"id":format!("loaded-{}",m.instance),"config":{"context_length":4096}})]}else{vec![]};
            json!({"key":id,"type":"llm","architecture":"mock","size_bytes":m.size*1048576,"loaded_instances":loaded})
        }).collect::<Vec<_>>()})),
        "vllm/v1/models" | "llama/v1/models" | "lmstudio/v1/models" => compatible(),
        "vllm/health" | "llama/health" => {
            if !n
                .models
                .values()
                .any(|m| matches!(m.stage, Available | Busy))
            {
                return Err(COLD);
            }
            now(json!({"status":"ok"}))
        }
        "llama/slots" => now(Value::Array(
            n.models
                .iter()
                .filter(|(_, m)| m.resident())
                .enumerate()
                .map(|(id, (_, m))| json!({"id":id,"is_processing":m.stage==Busy}))
                .collect(),
        )),
        "vllm/metrics" | "llama/metrics" if n.metrics => {
            let running = n.models.values().filter(|m| m.stage == Busy).count();
            let text = format!(
                "mock_running {running}\nmock_waiting {}\nmock_resident_units {}\n",
                n.queued,
                n.reserved()
            );
            Action::Now(
                Response::builder()
                    .status(200)
                    .header("content-type", "text/plain; version=0.0.4")
                    .header("cache-control", "no-store")
                    .body(full(Bytes::from(text)))
                    .unwrap(),
            )
        }
        _ => return Err(UNKNOWN),
    })
}
fn unload(n: &mut Node, id: &str, delete: bool) -> Result<()> {
    if matches!(n.models[id].stage, Loading | Busy) {
        return Err(BUSY);
    }
    n.retire(id, Unloaded);
    if delete {
        n.models.get_mut(id).unwrap().installed = false;
    }
    Ok(())
}
fn content(v: &Value, key: &str) -> Result<&'static str> {
    let value = if key == "messages" {
        let last = v[key].as_array().and_then(|a| a.last()).ok_or(BAD)?;
        if last["role"] != "user" {
            return Err(BAD);
        }
        &last["content"]
    } else {
        &v[key]
    };
    match value.as_str() {
        Some("remember red") => Ok("remember red"),
        Some("recall") => Ok("recall"),
        Some(s) if !s.is_empty() && s.len() <= 8192 => Ok("hello"),
        _ => Err(BAD),
    }
}
pub(super) fn admit(n: &mut Node, seq: u64, h: &Parts, v: &Value) -> Result<Action> {
    let path = h.uri.path().strip_prefix("/local/").ok_or(UNKNOWN)?;
    if h.method == "GET" {
        return get(n, path);
    }
    if h.method == "DELETE" && path == "ollama/api/delete" {
        fields(v, &["model"])?;
        let id = v["model"].as_str().ok_or(BAD)?;
        if !n.models.get(id).is_some_and(|m| m.installed) {
            return Err(UNKNOWN);
        }
        unload(n, id, true)?;
        return Ok(now(json!({})));
    }
    if h.method != "POST" {
        return Err(UNKNOWN);
    }
    if path == "lmstudio/api/v1/models/unload" {
        fields(v, &["instance_id"])?;
        let id = n
            .models
            .iter()
            .find(|(_, m)| m.instance > 0 && v["instance_id"] == format!("loaded-{}", m.instance))
            .map(|(id, _)| id.clone())
            .ok_or(UNKNOWN)?;
        unload(n, &id, false)?;
        return Ok(now(
            json!({"instance_id":v["instance_id"],"status":"unloaded"}),
        ));
    }
    let id = v["model"].as_str().ok_or(BAD)?;
    let m = n.models.get(id).ok_or(UNKNOWN)?;
    if path == "ollama/api/pull" {
        fields(v, &["model", "stream"])?;
        if matches!(m.stage, Loading | Busy) {
            return Err(BUSY);
        }
        let stream = bool_field(v, "stream", true)?;
        let last = json!({"status":"success"});
        if m.stage == Available {
            return Ok(if stream {
                Action::Now(
                    Response::builder()
                        .status(200)
                        .header("content-type", "application/x-ndjson")
                        .header("cache-control", "no-store")
                        .body(full(Bytes::from(format!("{last}\n"))))
                        .unwrap(),
                )
            } else {
                now(last)
            });
        }
        let work = Work::Load { install: true };
        return Ok(if stream {
            lines(
                json!({"status":"pulling manifest","total":m.size*1048576,"completed":0}),
                last,
                work,
            )
        } else {
            json(last, work)
        });
    }
    if !m.installed {
        return Err(UNKNOWN);
    }
    if path == "ollama/api/show" {
        fields(v, &["model"])?;
        return Ok(now(
            json!({"details":{"family":"mock"},"model_info":{"mock.context_length":4096},"capabilities":["completion","embedding"]}),
        ));
    }
    if matches!(m.stage, Loading | Busy) {
        return Err(BUSY);
    }
    if path == "lmstudio/api/v1/models/load" {
        fields(v, &["model", "context_length"])?;
        if v.get("context_length").is_some_and(|x| x != 4096) {
            return Err(BAD);
        }
        let result = json!({"type":"llm","instance_id":format!("loaded-{}",if m.instance!=0{m.instance}else{seq}),"load_time_seconds":0.1,"status":"loaded"});
        return Ok(if m.stage == Available {
            now(result)
        } else {
            json(result, Work::Load { install: false })
        });
    }
    if path == "ollama/api/generate" && v.get("prompt").is_none() {
        fields(v, &["model", "keep_alive"])?;
        if v["keep_alive"] == 0 {
            unload(n, id, false)?;
            return Ok(now(
                json!({"model":id,"done":true,"done_reason":"unload","response":""}),
            ));
        }
        if v.get("keep_alive").is_some() {
            return Err(BAD);
        }
        let result = json!({"model":id,"done":true,"done_reason":"load","response":""});
        return Ok(if m.stage == Available {
            now(result)
        } else {
            json(result, Work::Load { install: false })
        });
    }
    if m.stage != Available {
        return Err(COLD);
    }
    let work = Work::Generate { store: None };
    let text = "Local response";
    let streaming = bool_field(v, "stream", path.starts_with("ollama/"))?;
    let result = match path {
        "ollama/api/chat" | "ollama/api/generate" => {
            let chat = path.ends_with("/chat");
            let key = if chat { "messages" } else { "prompt" };
            fields(v, &["model", key, "stream", "options"])?;
            content(v, key)?;
            if let Some(params) = v.get("options") {
                fields(params, &["temperature", "top_k", "num_predict"])?;
                options(params)?
            }
            let row = |done: bool, value: &str| {
                let mut row = json!({"model":id,"created_at":"1970-01-01T00:00:00Z","done":done});
                if chat {
                    row["message"] = json!({"role":"assistant","content":value})
                } else {
                    row["response"] = value.into()
                }
                if done {
                    row["done_reason"] = "stop".into();
                    row["eval_count"] = 2.into();
                }
                row
            };
            if streaming {
                lines(row(false, text), row(true, ""), work)
            } else {
                json(row(true, text), work)
            }
        }
        "ollama/api/embed" => {
            fields(v, &["model", "input"])?;
            let values = match &v["input"] {
                Value::String(_) => vec![&v["input"]],
                Value::Array(a) if !a.is_empty() && a.len() <= 32 => a.iter().collect(),
                _ => return Err(BAD),
            };
            let mut embeddings = vec![];
            for value in values {
                let input = value
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 8192)
                    .ok_or(BAD)?;
                embeddings.push(if input.len() % 2 == 0 {
                    [1.0, 0.0]
                } else {
                    [0.0, 1.0]
                });
            }
            json(json!({"model":id,"embeddings":embeddings}), work)
        }
        "lmstudio/api/v1/chat" => {
            fields(
                v,
                &[
                    "model",
                    "input",
                    "store",
                    "previous_response_id",
                    "temperature",
                    "top_k",
                    "stream",
                ],
            )?;
            options(v)?;
            if streaming {
                return Err(BAD);
            }
            let input = content(v, "input")?;
            let previous = if let Some(prior) = v.get("previous_response_id") {
                n.sessions
                    .get(prior.as_str().ok_or(BAD)?)
                    .filter(|(name, instance, _)| name == id && *instance == m.instance)
                    .ok_or(STALE)?
                    .2
            } else {
                false
            };
            let reply = if input == "recall" && previous {
                "red"
            } else {
                text
            };
            let mut result = json!({"model_instance_id":format!("loaded-{}",m.instance),"output":[{"type":"message","content":reply}]});
            let store = if bool_field(v, "store", true)? {
                if n.sessions.len() >= 32 {
                    return Err(LIMIT);
                }
                let sid = format!("local-{seq}");
                result["response_id"] = json!(sid);
                Some((sid, previous || input == "remember red"))
            } else {
                None
            };
            json(result, Work::Generate { store })
        }
        "llama/completion" => {
            fields(
                v,
                &[
                    "model",
                    "prompt",
                    "n_predict",
                    "temperature",
                    "top_k",
                    "stream",
                ],
            )?;
            options(v)?;
            content(v, "prompt")?;
            if streaming {
                return Err(BAD);
            }
            json(
                json!({"content":text,"stop":true,"tokens_predicted":2,"model":id}),
                work,
            )
        }
        "lmstudio/v1/chat/completions"
        | "vllm/v1/chat/completions"
        | "llama/v1/chat/completions"
        | "vllm/v1/completions"
        | "llama/v1/completions" => {
            let chat = path.contains("/chat/");
            let key = if chat { "messages" } else { "prompt" };
            fields(
                v,
                &["model", key, "temperature", "max_tokens", "stream", "top_k"],
            )?;
            content(v, key)?;
            options(v)?;
            let row = |end: bool| {
                let mut choice =
                    json!({"index":0,"finish_reason":if end{json!("stop")}else{Value::Null}});
                let value = if end && streaming { "" } else { text };
                if chat {
                    choice[if streaming { "delta" } else { "message" }] =
                        json!({"role":"assistant","content":value});
                } else {
                    choice["text"] = value.into()
                }
                let kind = match (chat, streaming) {
                    (true, true) => "chat.completion.chunk",
                    (true, false) => "chat.completion",
                    _ => "text_completion",
                };
                json!({"id":format!("local-{seq}"),"model":id,"created":0,"object":kind,"choices":[choice]})
            };
            if streaming {
                stream(row(false), row(true), work)
            } else {
                json(row(true), work)
            }
        }
        _ => return Err(UNKNOWN),
    };
    Ok(result)
}
