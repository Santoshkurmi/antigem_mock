//! Requested format and authored data remain separate. A refusal is never
//! parsed as JSON. Stream and non-stream paths use the same prepared values.
use super::native::{Error, INVALID, Result, UNSUPPORTED};
use mock_core::{
    Format, decode,
    dialects::{Accounting, Output, OutputMode},
    input::Turn,
    rules::{Finish, Usage},
    schema::Schema,
};
use serde_json::{Value, json};

const INVALID_SCHEMA: Error = Error(400, "unsupported_schema");

pub fn requested(turn: &Turn) -> Result<Option<Schema>> {
    let b = &turn.native;
    let format = b
        .get("response_format")
        .or_else(|| b["text"].get("format"))
        .or_else(|| b["output_config"].get("format"));
    let cfg = &b["generationConfig"];
    let object = json!({"type":"object"});
    let source = if let Some(f) = format {
        match f["type"].as_str() {
            Some("text") => return Ok(None),
            Some("json_object") => &object,
            Some("json_schema") => f
                .get("schema")
                .or_else(|| f["json_schema"].get("schema"))
                .ok_or(INVALID_SCHEMA)?,
            _ => return Err(UNSUPPORTED),
        }
    } else if let Some(s) = cfg
        .get("responseJsonSchema")
        .or_else(|| cfg.get("responseSchema"))
    {
        if cfg["responseMimeType"] != "application/json" {
            return Err(INVALID_SCHEMA);
        }
        s
    } else if cfg["responseMimeType"] == "application/json" {
        &object
    } else {
        return Ok(None);
    };
    Schema::compile(source)
        .map(Some)
        .map_err(|_| INVALID_SCHEMA)
}

pub fn estimate(text: &str) -> u32 {
    u32::try_from(text.len().div_ceil(4)).unwrap_or(u32::MAX)
}

fn input_units(turn: &Turn) -> u32 {
    let mut bytes = 0usize;
    for m in &turn.messages {
        bytes += 4;
        for p in &m.parts {
            bytes += match p {
                mock_core::input::Part::Text(t) => t.len(),
                mock_core::input::Part::Image => 256,
                mock_core::input::Part::Function => 32,
            }
        }
    }
    for (name, schema) in &turn.tool_schemas {
        bytes += name.len() + schema.to_string().len()
    }
    bytes.div_ceil(4) as u32
}

pub fn check_context(turn: &Turn, context: u32) -> Result<()> {
    // This is a reproducible pressure model, not a provider tokenizer.
    let input = input_units(turn);
    if input.saturating_add(turn.max_output) > context {
        return Err(Error(400, "context_length_exceeded"));
    }
    Ok(())
}

pub fn prepare(
    turn: &Turn,
    settings: &Output,
    format: Option<&Schema>,
    parts: &mut Vec<String>,
    usage: &mut Option<Usage>,
    finish: &mut Finish,
) -> Result<()> {
    use OutputMode::*;
    if turn.native.get("logprobs").is_some_and(|v| !v.is_boolean()) {
        return Err(INVALID);
    }
    let n = choices(turn, settings)?;

    if settings.mode == Generate {
        let generated = format
            .ok_or(INVALID_SCHEMA)?
            .example()
            .map_err(|_| Error(400, "cannot_generate"))?;
        *parts = vec![generated.to_string()];
    } else if settings.mode == Incomplete {
        *finish = Finish::Length;
    }
    if matches!(settings.mode, Exact | Generate)
        && let Some(schema) = format
    {
        for text in std::iter::once(&parts.concat()).chain(settings.alternatives.iter().take(n - 1))
        {
            let value = decode(text.as_bytes(), Format::Json)
                .map_err(|_| Error(400, "invalid_structured_output"))?;
            if !schema.matches(&value) {
                return Err(Error(400, "schema_mismatch"));
            }
        }
    }
    if turn.native["logprobs"] == true
        && parts
            .iter()
            .chain(settings.alternatives.iter())
            .map(String::len)
            .sum::<usize>()
            > 8192
    {
        return Err(Error(413, "logprob_limit"));
    }
    match settings.accounting {
        Accounting::Estimate => {
            let output = std::iter::once(parts.concat())
                .chain(settings.alternatives.iter().take(n - 1).cloned())
                .map(|s| estimate(&s))
                .sum();
            *usage = Some(Usage {
                input: input_units(turn),
                output,
            })
        }
        Accounting::Omit => *usage = None,
        Accounting::Fault if usage.is_none() => return Err(Error(400, "missing_usage")),
        _ => {}
    }
    if let Some(counts) = usage
        && settings.accounting != Accounting::Fault
        && (settings.cached > counts.input
            || settings.audio_input > counts.input
            || settings.reasoning.saturating_add(settings.audio_output) > counts.output)
    {
        return Err(Error(400, "invalid_usage"));
    }
    Ok(())
}

pub fn choices(turn: &Turn, s: &Output) -> Result<usize> {
    let n = turn
        .native
        .get("n")
        .map(|v| v.as_u64().filter(|k| (1..=8).contains(k)).ok_or(INVALID))
        .transpose()?
        .unwrap_or(1);
    if n as usize > s.alternatives.len() + 1 {
        return Err(Error(400, "choice_not_configured"));
    }
    Ok(n as usize)
}

pub fn total(settings: &Output, usage: Usage) -> u64 {
    settings
        .faulty_total
        .map_or(u64::from(usage.input) + u64::from(usage.output), u64::from)
}

pub fn citation(settings: &Output, text: &str) -> Value {
    let Some(url) = &settings.citation else {
        return json!([]);
    };
    json!([{"type":"url_citation","url":url,"title":"Fixture source","start_index":0,"end_index":text.chars().count()}])
}

pub fn probabilities(text: &str, score: f64) -> Value {
    json!({"content":[{"token":text,"logprob":score,"bytes":text.as_bytes(),"top_logprobs":[]}],"refusal":null})
}
