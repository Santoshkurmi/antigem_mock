use super::{
    State,
    auth::{Grant, Provider, random_id},
    catalog::{Catalog, Lifecycle, Model},
};
use hyper::http::request::Parts;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

pub fn root(provider: Provider) -> &'static str {
    match provider {
        Provider::Openai => "/openai/v1/models",
        Provider::Anthropic => "/anthropic/v1/models",
        Provider::Gemini => "/gemini/v1beta/models",
    }
}

pub fn problem(provider: Provider, status: u16, code: &str) -> Value {
    let (kind, name) = match status {
        401 => ("authentication_error", "UNAUTHENTICATED"),
        403 => ("permission_error", "PERMISSION_DENIED"),
        404 => ("not_found_error", "NOT_FOUND"),
        529 => ("overloaded_error", "UNAVAILABLE"),
        503 => ("api_error", "UNAVAILABLE"),
        429 => ("rate_limit_error", "RESOURCE_EXHAUSTED"),
        504 => ("timeout_error", "DEADLINE_EXCEEDED"),
        500.. => ("api_error", "INTERNAL"),
        _ => ("invalid_request_error", "INVALID_ARGUMENT"),
    };
    match provider {
        Provider::Openai => json!({"error":{"message":code,"code":code,"type":kind,"param":null}}),
        Provider::Anthropic => {
            json!({"type":"error","error":{"type":kind,"message":code},"request_id":"req_mock"})
        }
        Provider::Gemini => json!({"error":{"code":status,"message":code,"status":name}}),
    }
}

pub(super) fn wire(model: &Model) -> Value {
    // Equal synthetic release dates deliberately exercise the ID tie-breaker.
    match model.provider {
        Provider::Openai => json!({"id":model.id,"object":"model","created":0,"owned_by":"mock"}),
        Provider::Anthropic => json!({"id":model.id,"display_name":model.id,"type":"model",
            "created_at":"1970-01-01T00:00:00Z","lifecycle":model.lifecycle,"max_input_tokens":model.context,
            "max_tokens":model.output,"capabilities":null}),
        Provider::Gemini => json!({"name":format!("models/{}",model.id),"displayName":model.id,
            "baseModelId":model.id,"version":"001","inputTokenLimit":model.context,
            "outputTokenLimit":model.output,"supportedGenerationMethods":if model.stream{vec!["generateContent","streamGenerateContent","countTokens"]}else{vec!["generateContent","countTokens"]}}),
    }
}

type Failure = (u16, &'static str);
type Result<T> = std::result::Result<T, Failure>;
const CURSOR: Failure = (400, "invalid_cursor");
const QUERY: Failure = (400, "invalid_query");

#[derive(PartialEq, Eq, Clone, Copy)]
struct Context {
    stable: bool,
    revision: u64,
    grant: u64,
    size: usize,
}

struct Cursor {
    context: Context,
    offset: usize,
    expires: Instant,
    token: String,
}

#[derive(Default)]
pub struct Pages(VecDeque<Cursor>);
impl Pages {
    fn offset(&self, token: &str, context: Context) -> Result<usize> {
        self.0
            .iter()
            .find(|c| c.context == context && c.token == token && c.expires > Instant::now())
            .map(|c| c.offset)
            .ok_or(CURSOR)
    }

    fn token(&mut self, context: Context, offset: usize) -> Result<String> {
        let now = Instant::now();
        self.0.retain(|c| c.expires > now);
        if let Some(found) = self
            .0
            .iter()
            .find(|c| c.context == context && c.offset == offset)
        {
            return Ok(found.token.clone());
        }
        let token = random_id("page-").map_err(|_| (503, "page_unavailable"))?;
        if self.0.len() >= 1024 {
            self.0.pop_front();
        }
        self.0.push_back(Cursor {
            context,
            offset,
            expires: now + Duration::from_secs(300),
            token: token.clone(),
        });
        Ok(token)
    }
}

fn size(value: Option<String>, default: usize, max: usize) -> Result<usize> {
    let Some(raw) = value else { return Ok(default) };
    if !raw.bytes().all(|c| c.is_ascii_digit()) {
        return Err(QUERY);
    }
    raw.parse::<usize>()
        .ok()
        .filter(|n| *n > 0 && *n <= max)
        .ok_or(QUERY)
}

pub fn lookup(
    parts: &Parts,
    provider: Provider,
    catalog: &Catalog,
    grant: &Grant,
    state: &State,
) -> Result<Value> {
    let path = parts.uri.path();
    let base = if provider == Provider::Gemini && path.starts_with("/gemini/v1/") {
        "/gemini/v1/models"
    } else {
        root(provider)
    };
    if provider == Provider::Anthropic {
        let mut versions = parts.headers.get_all("anthropic-version").iter();
        if versions.next().is_none_or(|v| v != "2026-10-21") || versions.next().is_some() {
            return Err((400, "unsupported_version"));
        }
    }
    let mut q = BTreeMap::new();
    let mut stages = vec![];
    for (key, value) in form_urlencoded::parse(parts.uri.query().unwrap_or("").as_bytes()) {
        match key.as_ref() {
            "key" if provider == Provider::Gemini => continue,
            "lifecycle" | "lifecycle[]" if provider == Provider::Anthropic => {
                if !matches!(value.as_ref(), "active" | "deprecated" | "retired")
                    || stages.len() >= 3
                {
                    return Err(QUERY);
                }
                stages.push(value.into_owned());
            }
            _ => {
                if q.insert(key.into_owned(), value.into_owned()).is_some() {
                    return Err(QUERY);
                }
            }
        }
    }
    if path != base {
        if !q.is_empty() || !stages.is_empty() {
            return Err(QUERY);
        }
        let id = path
            .strip_prefix(base)
            .and_then(|p| p.strip_prefix('/'))
            .ok_or((404, "not_found"))?;
        return catalog
            .resolve(provider, id)
            .filter(|m| grant.allows(&m.id))
            .map(wire)
            .ok_or((404, "model_not_found"));
    }
    let mut rows: Vec<_> = catalog
        .snapshot
        .models
        .iter()
        .filter(|m| {
            if m.provider != provider || !grant.allows(&m.id) {
                return false;
            }
            if provider != Provider::Anthropic || stages.is_empty() {
                return m.lifecycle != Lifecycle::Retired;
            }
            let lifecycle = match m.lifecycle {
                Lifecycle::Active => "active",
                Lifecycle::Deprecated => "deprecated",
                Lifecycle::Retired => "retired",
            };
            stages.iter().any(|s| s == lifecycle)
        })
        .collect();
    rows.sort_unstable_by_key(|m| &m.id);
    if provider == Provider::Gemini {
        let n = size(q.remove("pageSize"), 50, usize::MAX)?.min(1000);
        let context = Context {
            stable: base == "/gemini/v1/models",
            revision: catalog.revision,
            grant: grant.id,
            size: n,
        };
        let mut pages = state.pages.lock().unwrap();
        let start = match q.remove("pageToken") {
            Some(t) => pages.offset(&t, context)?,
            None => 0,
        };
        if !q.is_empty() {
            return Err(QUERY);
        }
        let end = rows.len().min(start + n);
        let page = rows.get(start..end).ok_or(CURSOR)?;
        let mut result = json!({"models":page.iter().map(|m|wire(m)).collect::<Vec<_>>()});
        if end < rows.len() {
            result["nextPageToken"] = pages.token(context, end)?.into()
        }
        return Ok(result);
    }
    let (n, after, before) = if provider == Provider::Openai {
        match q.remove("order").as_deref() {
            None | Some("desc") => rows.reverse(),
            Some("asc") => {}
            _ => return Err(QUERY),
        }
        (
            size(q.remove("limit"), 10000, 10000)?,
            q.remove("after"),
            None,
        )
    } else {
        rows.reverse();
        (
            size(q.remove("limit"), 20, 1000)?,
            q.remove("after_id"),
            q.remove("before_id"),
        )
    };
    if !q.is_empty() || (after.is_some() && before.is_some()) {
        return Err(QUERY);
    }
    let index = |id: &str| rows.iter().position(|m| m.id == id).ok_or(CURSOR);
    let (start, end, more) = if let Some(id) = before {
        let end = index(&id)?;
        (end.saturating_sub(n), end, end > n)
    } else {
        let start = match after {
            Some(id) => index(&id)? + 1,
            None => 0,
        };
        let end = (start + n).min(rows.len());
        (start, end, end < rows.len())
    };
    let page = &rows[start..end];
    let mut result = json!({"data":page.iter().map(|m|wire(m)).collect::<Vec<_>>(),
        "first_id":page.first().map(|m|&m.id),"last_id":page.last().map(|m|&m.id),"has_more":more});
    if provider == Provider::Openai {
        result["object"] = "list".into()
    }
    Ok(result)
}
