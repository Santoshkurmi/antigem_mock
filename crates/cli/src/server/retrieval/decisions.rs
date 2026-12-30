use super::*;

// The scenario draw selects the preferred label. Returned probabilities
// describe the synthetic answer and never participate in that draw.
fn question(q: &Value, input: &str, alternate: bool, open: bool) -> Result<Value> {
    text(&q["instructions"])?;
    let mut result = match text(&q["type"])? {
        "predicate" if open => {
            fields(q, &["type", "name", "instructions"])?;
            json!({"type":"predicate","probability":if alternate{0.2}else{0.8}})
        }
        "noul" if !open => {
            fields(q, &["type", "instructions"])?;
            json!({"type":"noul","noul":if alternate{0.2}else{0.8},"confidence":0.8})
        }
        "score" => {
            let levels = if open {
                fields(q, &["name", "type", "levels", "instructions"])?;
                array(&q["levels"], 10)?
                    .iter()
                    .map(|x| text(&x["label"]))
                    .collect::<Result<Vec<_>>>()?
            } else {
                fields(q, &["type", "criteria", "instructions"])?;
                array(&q["criteria"], 10)?
                    .iter()
                    .map(text)
                    .collect::<Result<Vec<_>>>()?
            };
            if levels.len() < 2 {
                return Err(BAD);
            }
            let best = if alternate { 0 } else { levels.len() - 1 };
            let mut probabilities = vec![];
            let mut legend = json!({});
            let mut values = json!({});
            let mut score = 0.0;
            for (i, label) in levels.iter().enumerate() {
                let p = if i == best {
                    0.8
                } else {
                    0.2 / (levels.len() - 1) as f64
                };
                score += i as f64 * p;
                probabilities.push(json!({"label":label,"value":i,"probability":p}));
                values[i.to_string()] = p.into();
                legend[i.to_string()] = json!(label)
            }
            if open {
                json!({"type":"score","score":score,"probabilities":probabilities,"confidence":0.8})
            } else {
                json!({"type":"score","score":score,"probabilities":values,"legend":legend,"confidence":0.8})
            }
        }
        "choice" => {
            let mut values = vec![];
            if open {
                fields(q, &["name", "type", "choices", "instructions"])?;
                for row in array(&q["choices"], 16)? {
                    fields(row, &["value", "description"])?;
                    let v = &row["value"];
                    if !v.is_boolean() {
                        key(v)?;
                    }
                    if values.contains(&v) {
                        return Err(BAD);
                    }
                    values.push(v)
                }
            }
            let named;
            if !open {
                fields(q, &["type", "instructions", "criteria"])?;
                let map = q["criteria"].as_object().ok_or(BAD)?;
                if map.len() > 16 || map.iter().any(|(k, v)| !safe(k) || text(v).is_err()) {
                    return Err(BAD);
                }
                named = map.keys().map(|k| json!(k)).collect::<Vec<_>>();
                values = named.iter().collect()
            }
            if values.len() < 2 {
                return Err(BAD);
            }
            let best = values
                .iter()
                .position(|v| v.as_str() == Some(input))
                .unwrap_or(0);
            let selected = (best + usize::from(alternate)) % values.len();
            let mut probabilities = vec![];
            let mut entries = json!({});
            for (i, value) in values.iter().enumerate() {
                let p = if i == selected {
                    0.8
                } else {
                    0.2 / (values.len() - 1) as f64
                };
                if open {
                    probabilities.push(json!({"value":value,"probability":p}))
                } else {
                    entries[value.as_str().ok_or(BAD)?] = p.into()
                }
            }
            json!({"type":"choice","choice":values[selected],"confidence":0.8,
                "probabilities":if open{Value::Array(probabilities)}else{entries}})
        }
        _ => return Err(BAD),
    };
    if open {
        if input == "fixture-refuse" {
            result = json!({"type":"refusal"})
        }
        result["name"] = q["name"].clone();
    }
    Ok(result)
}
pub(super) fn answer(path: &str, v: &Value, alternate: bool) -> Result<Value> {
    if path == "/retrieval/v1/classify" || path == "/retrieval/v1/score" {
        fields(v, &["input", "question"])?;
        let expected = if path.ends_with("classify") {
            "choice"
        } else {
            "score"
        };
        if v["question"]["type"] != expected {
            return Err(BAD);
        }
        return Ok(
            json!({"synthetic":true,"result":question(&v["question"],text(&v["input"])?,alternate,false)?}),
        );
    }
    let model = text(&v["model"])?;
    let mut total = 0;
    if path == DECIDE {
        fields(v, &["input", "questions", "model"])?;
        if model != "gpt-6-luna" {
            return Err(MISSING);
        }
        let input = text(&v["input"])?;
        let mut names = std::collections::BTreeSet::new();
        let mut answers = vec![];
        for q in array(&v["questions"], 16)? {
            if let Some(name) = q.get("name")
                && !names.insert(key(name)?)
            {
                return Err(BAD);
            }
            total += 1;
            answers.push(question(q, input, alternate, true)?)
        }
        return Ok(
            json!({"model":model,"answers":answers,"usage":{"input_tokens":total,"output_tokens":0,"total_tokens":total,
            "input_tokens_details":{"cache_write_tokens":0,"cached_tokens":0},"output_tokens_details":{"reasoning_tokens":0}}}),
        );
    }
    let field = if path == ONE { "state" } else { "input" };
    fields(v, &["questions", "model", field])?;
    if path == ONE && model != "systemone-fixture"
        || path == GEM && !matches!(model, "gemini-decision-1" | "gemini-decision-2")
    {
        return Err(MISSING);
    }
    let input = text(&v[field])?;
    let map = v["questions"]
        .as_object()
        .filter(|m| !m.is_empty() && m.len() <= 16)
        .ok_or(BAD)?;
    let mut answers = json!({});
    for (k, q) in map {
        if !safe(k) {
            return Err(BAD);
        }
        let mut a = question(q, input, alternate, false)?;
        if path == ONE {
            if a["type"] == "noul" {
                a.as_object_mut().unwrap().remove("confidence");
            } else {
                a["confidence"] = 0.6.into()
            }
        }
        answers[k] = a;
        total += 1;
    }
    if path == ONE {
        Ok(
            json!({"model":model,"answers":answers,"usage":{"input_tokens":total,"output_tokens":0}}),
        )
    } else {
        Ok(
            json!({"answers":answers,"usage":{"total_input_tokens":total,"total_output_tokens":0,
        "input_tokens_by_modality":[{"modality":"text","tokens":total}]}}),
        )
    }
}
