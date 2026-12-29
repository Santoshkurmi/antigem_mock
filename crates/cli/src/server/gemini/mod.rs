mod content;
mod interactions;

use super::{
    State,
    auth::{Grant, Provider, random_id},
    catalog::valid_name,
    native::{Error, INVALID, Request, Result, UNSUPPORTED},
    routes::{Reply, json_reply},
};
use hyper::http::request::Parts;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const NOT_FOUND: Error = Error(404, "reference_not_found");
const BUDGET: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum Api {
    Stable,
    Beta,
    Both,
}
impl Api {
    pub fn permits(&self, path: &str) -> bool {
        (path.starts_with("/gemini/v1/") && !matches!(self, Self::Beta))
            || (path.starts_with("/gemini/v1beta/") && !matches!(self, Self::Stable))
    }
}

struct Entry {
    key: u64,
    name: String,
    expires: Instant,
    data: Vec<u8>,
}
pub struct Memory {
    ttl: Duration,
    items: VecDeque<Entry>,
}
impl Memory {
    pub fn new(seconds: u32) -> Self {
        Self {
            ttl: Duration::from_secs(seconds.into()),
            items: VecDeque::new(),
        }
    }
    pub fn expire(&mut self) {
        self.items.retain(|e| e.expires > Instant::now())
    }
    pub fn revoke(&mut self, key: u64) {
        self.items.retain(|e| e.key != key)
    }
    fn get(&mut self, name: &str, key: u64, remove: bool) -> Result<Value> {
        self.expire();
        let pos = self
            .items
            .iter()
            .position(|item| item.key == key && item.name == name)
            .ok_or(NOT_FOUND)?;
        let value = serde_json::from_slice(&self.items[pos].data).map_err(|_| INVALID)?;
        if remove {
            self.items.remove(pos);
        }
        Ok(value)
    }
    fn prepare(
        &self,
        grant: &Grant,
        name: String,
        data: Value,
        duration: Option<Duration>,
    ) -> Result<Entry> {
        if self.ttl.is_zero() {
            return Err(UNSUPPORTED);
        }
        let bytes = serde_json::to_vec(&data).map_err(|_| INVALID)?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(Error(413, "reference_limit"));
        }
        let expires = grant
            .expires
            .min(Instant::now() + duration.unwrap_or(self.ttl).min(self.ttl));
        Ok(Entry {
            key: grant.id,
            name,
            data: bytes,
            expires,
        })
    }
    fn insert(&mut self, entry: Entry) {
        self.expire();
        let mut size: usize = self.items.iter().map(|e| e.data.len()).sum();
        while self.items.len() >= 64 || size + entry.data.len() > BUDGET {
            if let Some(item) = self.items.pop_front() {
                size -= item.data.len()
            } else {
                return;
            }
        }
        self.items.push_back(entry);
    }
}

fn name(raw: &str) -> Result<String> {
    let bytes = raw.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw.get(i + 1..i + 3).ok_or(INVALID)?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| INVALID)? as char);
            i += 3;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    if !valid_name(&out) {
        return Err(INVALID);
    }
    Ok(out)
}

fn route(head: &Parts, req: &Request) -> Result<Reply> {
    let beta = head.uri.path().starts_with("/gemini/v1beta/");
    let suffix = head.uri.path().splitn(4, '/').nth(3).ok_or(INVALID)?;
    let mut sse = false;
    for (k, v) in form_urlencoded::parse(head.uri.query().unwrap_or("").as_bytes()) {
        match (&*k, &*v) {
            ("key", _) => {}
            ("stream", "false") if head.method == "GET" && suffix.starts_with("interactions/") => {}
            ("alt", "sse") if !sse => sse = true,
            _ => return Err(INVALID),
        }
    }
    if let Some(model) = suffix.strip_prefix("models/") {
        let (id, operation) = model.split_once(':').ok_or(INVALID)?;
        if head.method != "POST" {
            return Err(UNSUPPORTED);
        }
        let model = name(id)?;
        return content::serve(req, &model, operation, sse, beta);
    }
    if sse {
        return Err(INVALID);
    }
    if !beta {
        return Err(UNSUPPORTED);
    }
    if suffix == "interactions" && head.method == "POST" {
        return interactions::serve(req, head);
    }
    if suffix == "cachedContents" && head.method == "POST" {
        return content::cache(req);
    }
    if matches!(head.method.as_str(), "GET" | "DELETE")
        && (suffix.starts_with("interactions/") || suffix.starts_with("cachedContents/"))
    {
        let delete = head.method == "DELETE";
        let value = req
            .state
            .google
            .lock()
            .unwrap()
            .get(suffix, req.grant.id, delete)?;
        return Ok(json_reply(
            200,
            if delete {
                json!({})
            } else {
                value["public"].clone()
            },
        ));
    }
    Err(UNSUPPORTED)
}

pub fn handle(head: &Parts, body: &[u8], grant: &Grant, state: &State) -> Reply {
    let req = Request {
        state,
        body,
        grant,
        provider: Provider::Gemini,
        route: if head.uri.path().ends_with("/interactions") {
            "/v1beta/interactions"
        } else {
            "/models/:generateContent"
        },
    };
    route(head, &req).unwrap_or_else(|e| {
        if head.uri.path().starts_with("/gemini/v1beta/interactions") {
            json_reply(e.0, json!({"error":{"code":e.1,"message":e.1}}))
        } else {
            e.reply(Provider::Gemini)
        }
    })
}

fn new_id(prefix: &str) -> Result<String> {
    random_id(prefix).map_err(|_| Error(503, "entropy_unavailable"))
}
