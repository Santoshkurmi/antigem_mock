//! Synthetic retrieval services. No file paths, URL loading or inference.
mod decisions;
mod index;
use super::{
    State,
    auth::{Grant, Scope},
    routes::{Reply, error, json_reply},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use mock_core::{Diagnostic, Format, Result, decode, session::name};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const BAD: Diagnostic = Diagnostic("invalid_service_input");
const MISSING: Diagnostic = Diagnostic("missing_source");
const STALE: Diagnostic = Diagnostic("stale_source");
const DIM: Diagnostic = Diagnostic("dimension_mismatch");
const LIMIT: Diagnostic = Diagnostic("service_limit");
const FOREIGN: Diagnostic = Diagnostic("service_scope");
const UNSUPPORTED: Diagnostic = Diagnostic("unsupported_service");
const OPEN: &str = "/openai/v1/embeddings";
const MOD: &str = "/openai/v1/moderations";
const DECIDE: &str = "/openai/v1/decisions";
const GEM: &str = "/gemini/v1beta/decisions";
const ONE: &str = "/systemone/v1/systemone";
const EMBED: &str = "/gemini/v1beta/models/gemini-embedding-2:embedContent";
const CONTEXT: &str = "/perplexity/v1/contextualizedembeddings";
const OCR: &str = "/mistral/v1/ocr";

pub(super) fn matches(path: &str) -> bool {
    matches!(
        path,
        OPEN | MOD | DECIDE | GEM | ONE | EMBED | CONTEXT | OCR
    ) || path.starts_with("/retrieval/v1/")
        || path.starts_with("/vertex/v1beta1/projects/")
}
fn fields(v: &Value, allowed: &[&str]) -> Result<()> {
    if v.as_object()
        .is_none_or(|m| m.keys().any(|k| !allowed.contains(&k.as_str())))
    {
        return Err(BAD);
    }
    Ok(())
}
fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 2048)
        .ok_or(BAD)
}
fn safe(id: &str) -> bool {
    name(id) && !mock_core::pack::sensitive(id)
}
fn key(v: &Value) -> Result<&str> {
    v.as_str().filter(|id| safe(id)).ok_or(BAD)
}
fn array(v: &Value, max: usize) -> Result<&Vec<Value>> {
    v.as_array()
        .filter(|a| !a.is_empty() && a.len() <= max)
        .ok_or(BAD)
}
fn dim(v: &Value, k: &str) -> Result<usize> {
    match v.get(k) {
        Some(n) => n
            .as_u64()
            .filter(|v| (2..=64).contains(v))
            .map(|v| v as usize)
            .ok_or(DIM),
        None => Ok(2),
    }
}
fn vector(s: &str, n: usize) -> Vec<f64> {
    let mut result = vec![0.0; n];
    for word in s.split_whitespace() {
        match word {
            "red" => result[0] += 1.0,
            "blue" => result[1] += 1.0,
            "purple" => {
                result[0] += 1.0;
                result[1] += 1.0
            }
            _ => {}
        }
    }
    if result.iter().all(|x| *x == 0.0) {
        result[Sha256::digest(s.as_bytes())[0] as usize % n] = 1.0
    }
    result
}
fn encode(row: Vec<f64>, format: &str) -> Result<Value> {
    match format {
        "float" => Ok(json!(row)),
        "base64" => Ok(Value::String(
            STANDARD.encode(
                row.iter()
                    .flat_map(|x| (*x as f32).to_le_bytes())
                    .collect::<Vec<_>>(),
            ),
        )),
        _ => Err(BAD),
    }
}
fn embedding(v: &Value, context: bool) -> Result<Value> {
    fields(v, &["model", "input", "dimensions", "encoding_format"])?;
    let model = if context {
        "pplx-embed-context-v1-0.6b"
    } else {
        "text-embedding-3-small"
    };
    if v["model"] != model {
        return Err(MISSING);
    }
    let n = dim(v, "dimensions")?;
    let encoding = match v.get("encoding_format") {
        Some(f) => text(f)?,
        None => "float",
    };
    let mut count = 0;
    let mut group = |chunks: &[Value], nested: bool| -> Result<Vec<Value>> {
        count += chunks.len();
        if count > 64 {
            return Err(LIMIT);
        }
        let mut rows = chunks
            .iter()
            .map(|s| Ok(vector(text(s)?, n)))
            .collect::<Result<Vec<_>>>()?;
        if nested {
            let mut sums = vec![0.0; n];
            for row in &rows {
                for (sum, x) in sums.iter_mut().zip(row) {
                    *sum += x
                }
            }
            for row in &mut rows {
                for (x, sum) in row.iter_mut().zip(&sums) {
                    *x += sum * 0.25
                }
            }
        }
        rows.into_iter()
            .enumerate()
            .map(|(i, r)| {
                Ok(json!({"index":i,"object":"embedding","embedding":encode(r,encoding)?}))
            })
            .collect()
    };
    let input = &v["input"];
    let data = if context {
        array(input, 16)?
            .iter()
            .enumerate()
            .map(|(i, s)| Ok(json!({"object":"list","index":i,"data":group(array(s,16)?,true)?})))
            .collect::<Result<Vec<_>>>()?
    } else if input.is_string() {
        group(std::slice::from_ref(input), false)?
    } else {
        group(array(input, 64)?, false)?
    };
    Ok(
        json!({"object":"list","model":model,"data":data,"usage":{"prompt_tokens":count,"total_tokens":count}}),
    )
}
fn multimodal(v: &Value) -> Result<Value> {
    fields(v, &["content", "outputDimensionality", "model"])?;
    if v.get("model")
        .is_some_and(|m| m != "models/gemini-embedding-2")
    {
        return Err(MISSING);
    }
    let n = dim(v, "outputDimensionality")?;
    let mut row = vec![0.0; n];
    for part in array(&v["content"]["parts"], 8)? {
        let weights = if let Some(t) = part.get("text") {
            fields(part, &["text"])?;
            vector(text(t)?, n)
        } else {
            fields(part, &["inlineData"])?;
            let inline = &part["inlineData"];
            fields(inline, &["mimeType", "data"])?;
            let bytes = STANDARD.decode(text(&inline["data"])?).map_err(|_| BAD)?;
            if inline["mimeType"] != "image/png"
                || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                || bytes.len() < 32
            {
                return Err(BAD);
            }
            vector("blue", n)
        };
        for (x, w) in row.iter_mut().zip(weights) {
            *x += w
        }
    }
    Ok(json!({"embedding":{"values":row}}))
}
fn moderate(v: &Value) -> Result<Value> {
    fields(v, &["model", "input"])?;
    if v["model"] != "omni-moderation-latest" {
        return Err(MISSING);
    }
    let input = &v["input"];
    let inputs = if input.is_string() {
        std::slice::from_ref(input)
    } else {
        array(input, 32)?.as_slice()
    };
    let mut results = vec![];
    for x in inputs {
        let flagged = text(x)? == "fixture-reject";
        results.push(json!({"flagged":flagged,"categories":{"violence":flagged},
            "category_scores":{"violence":if flagged{0.95}else{0.01}},"category_applied_input_types":{"violence":["text"]}}))
    }
    Ok(json!({"id":"modr-mock","model":v["model"],"results":results}))
}
fn ocr(v: &Value) -> Result<Value> {
    fields(v, &["model", "document", "pages", "table_format"])?;
    if v["model"] != "mistral-ocr-latest"
        || v["document"] != json!({"type":"file","file_id":"invoice"})
    {
        return Err(MISSING);
    }
    if v.get("table_format").is_some_and(|f| f != "markdown") {
        return Err(BAD);
    }
    let pages = match v.get("pages") {
        None => vec![json!(0), json!(1)],
        Some(p) => array(p, 2)?.clone(),
    };
    if pages.len() == 2 && pages[0] == pages[1] {
        return Err(BAD);
    }
    let mut output = vec![];
    let mut failures = vec![];
    for page in pages {
        match page.as_u64(){
            Some(0)=>output.push(json!({"index":0,"markdown":"Invoice\n\n| Item | Qty |\n| --- | --- |\n| Apple | 2 |",
                "dimensions":{"width":600,"height":800,"dpi":96},"images":[],
                "tables":[{"id":"table-0","content":"| Item | Qty |\n| --- | --- |\n| Apple | 2 |",
                    "top_left_x":30,"top_left_y":100,"bottom_right_x":540,"bottom_right_y":180}]})),
            Some(1)=>failures.push(json!({"index":1,"code":"corrupt_page"})),
            _=>return Err(MISSING),
        }
    }
    Ok(
        json!({"model":v["model"],"pages":output,"errors":failures,"usage_info":{"pages_processed":output.len()}}),
    )
}

#[derive(Default)]
pub(super) struct Service {
    tenants: BTreeMap<u64, index::Tenant>,
}
impl Service {
    pub(super) fn retain(&mut self, f: impl Fn(u64) -> bool) {
        self.tenants.retain(|k, _| f(*k))
    }
}
pub(super) fn dispatch(s: &State, g: &Grant, method: &str, path: &str, data: &[u8]) -> Reply {
    let execute = || -> Result<Value> {
        if !g
            .scopes
            .as_ref()
            .is_some_and(|ss| ss.contains(&Scope::Retrieval))
        {
            return Err(FOREIGN);
        }
        if method != "POST" || data.len() > 131072 {
            return Err(BAD);
        }
        let v = decode(data, Format::Json)?;
        if g.models.is_some() {
            let model = if path == EMBED {
                "gemini-embedding-2"
            } else {
                v["model"].as_str().ok_or(FOREIGN)?
            };
            if !g.allows(model) {
                return Err(FOREIGN);
            }
        }
        let path = if let Some(rest) = path.strip_prefix("/vertex/v1beta1/projects/") {
            let (project, suffix) = rest.split_once("/locations/").ok_or(MISSING)?;
            if Some(project) != g.hints.account.as_deref() {
                return Err(FOREIGN);
            }
            if !matches!(suffix, "global/decisions" | "us/decisions" | "eu/decisions")
                || v["model"] != "gemini-decision-2"
            {
                return Err(MISSING);
            }
            GEM
        } else {
            path
        };
        match path {
            OPEN | CONTEXT => embedding(&v, path == CONTEXT),
            EMBED => multimodal(&v),
            MOD => moderate(&v),
            OCR => ocr(&v),
            DECIDE | GEM | ONE | "/retrieval/v1/classify" | "/retrieval/v1/score" => {
                let draw = g
                    .hints
                    .seed
                    .unwrap_or(0)
                    .wrapping_add(g.hints.event.unwrap_or(0))
                    % 4;
                decisions::answer(path, &v, draw == 3)
            }
            "/retrieval/v1/rerank" => index::rerank(&v),
            "/retrieval/v1/index" => {
                let mut hub = s.retrieval.lock().unwrap();
                if !hub.tenants.contains_key(&g.id) && hub.tenants.len() >= 32 {
                    return Err(LIMIT);
                }
                hub.tenants.entry(g.id).or_default().apply(g.id, v)
            }
            _ => Err(UNSUPPORTED),
        }
    };
    match execute() {
        Ok(v) => json_reply(200, v),
        Err(e) => error(
            match e {
                MISSING | UNSUPPORTED => 404,
                FOREIGN => 403,
                STALE => 409,
                LIMIT => 429,
                _ => 400,
            },
            e.0,
        ),
    }
}
