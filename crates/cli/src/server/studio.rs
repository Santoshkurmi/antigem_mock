use super::routes::{Reply, full};
use hyper::{Response, body::Bytes};

pub fn asset(path: &str) -> Option<Reply> {
    let (mime, asset): (&str, &'static [u8]) = include!(concat!(env!("OUT_DIR"), "/assets.rs"));
    Some(Response::builder().header("content-type",mime)
        .header("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
        .header("referrer-policy","no-referrer")
        .header("cache-control","no-store")
        .header("x-content-type-options","nosniff")
        .body(full(Bytes::from_static(asset))).expect("static headers"))
}

use super::{
    State,
    auth::random_id,
    routes::{error, json_reply},
};
use hyper::http::request::Parts;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Personal mode trusts the local machine. Use --require-key on shared hosts.
/// The browser gets a session confined to this instance, never the CLI owner key.
pub(super) struct Access {
    session: Option<String>,
    allow_new: AtomicBool,
    locked: AtomicBool,
    requests: Arc<tokio::sync::Semaphore>,
}
impl Access {
    pub fn new(enabled: bool) -> mock_core::Result<Self> {
        Ok(Self {
            session: enabled.then(|| random_id("mock-studio-")).transpose()?,
            allow_new: AtomicBool::new(enabled),
            locked: AtomicBool::new(false),
            requests: Arc::new(tokio::sync::Semaphore::new(4)),
        })
    }
    pub fn stop_automatic(&self) {
        self.allow_new.store(false, Ordering::Release);
    }
    pub fn lock(&self) {
        self.stop_automatic();
        self.locked.store(true, Ordering::Release);
    }
    pub fn accepts(&self, key: &str, parts: &Parts) -> bool {
        !self.locked.load(Ordering::Acquire)
            && self.session.as_deref() == Some(key)
            && same_site(parts)
    }
    pub fn connect(&self, parts: &Parts, host: &str) -> Reply {
        // valid_origin has already verified the unique, literal Host and Origin.
        if parts.method != "POST"
            || parts.uri.query().is_some()
            || !same_site(parts)
            || !parts
                .headers
                .get("origin")
                .is_some_and(|origin| origin == format!("http://{host}").as_str())
            || !parts
                .headers
                .get("x-antigem-studio")
                .is_some_and(|s| s == "connect")
            || [
                "authorization",
                "cookie",
                "x-api-key",
                "x-goog-api-key",
                "transfer-encoding",
            ]
            .iter()
            .any(|h| parts.headers.contains_key(*h))
            || parts
                .headers
                .get("content-length")
                .is_some_and(|v| v != "0")
        {
            return error(403, "local_studio_only");
        }
        if self.allow_new.load(Ordering::Acquire) {
            json_reply(200, json!({"session":self.session}))
        } else {
            json_reply(200, Value::Null)
        }
    }
}
fn same_site(parts: &Parts) -> bool {
    let mut values = parts.headers.get_all("sec-fetch-site").iter();
    values.next().is_some_and(|v| v == "same-origin") && values.next().is_none()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Chat {
    model: String,
    key_id: u64,
    prompt: String,
}

/// Send an actual request through the bound data listener. The browser supplies
/// only a grant ID, model and message. No caller-selected URL, tokens or headers.
pub(super) async fn try_chat(state: &State, body: &[u8]) -> Reply {
    let Ok(chat) = mock_core::parse::<Chat>(body, mock_core::Format::Json) else {
        return error(400, "invalid_chat_request");
    };
    if !super::catalog::valid_name(&chat.model)
        || chat.prompt.trim().is_empty()
        || chat.prompt.len() > 4096
    {
        return error(400, "invalid_model_or_prompt");
    }
    let Some(token) = state.keys.lock().unwrap().token_for_test(chat.key_id) else {
        return error(400, "test_key_expired_or_revoked");
    };
    let Some(base) = state.endpoint.get() else {
        return error(409, "no_data_listener");
    };
    let url = format!("{base}/openai/v1/chat/completions");
    let Ok(permit) = state.studio.requests.clone().try_acquire_owned() else {
        return error(429, "studio_busy");
    };
    let response = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let client: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .build()
            .into();
        let data = json!({"model":chat.model,"messages":[{"role":"user","content":chat.prompt}]});
        let mut reply = client
            .post(url)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .send(data.to_string().as_bytes())
            .ok()?;
        let status = reply.status().as_u16();
        let bytes = reply
            .body_mut()
            .with_config()
            .limit(1 << 20)
            .read_to_vec()
            .ok()?;
        let doc: Value = serde_json::from_slice(&bytes).ok()?;
        let first = &doc["choices"][0];
        Some(
            json!({"status":status,"text":first["message"]["content"].as_str(),
          "finish":first["finish_reason"].as_str(),"problem":doc["error"]["code"].as_str()}),
        )
    })
    .await;
    match response {
        Ok(Some(v)) => json_reply(200, v),
        _ => error(502, "local_reply_interrupted_or_too_large"),
    }
}
