use super::{
    State,
    auth::{self, Channel, Provider},
    catalog::{Change, Rollback},
    discovery,
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    header,
    http::request::Parts,
};
use mock_core::{Format, parse};
use serde_json::{Value, json};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::time::timeout;

pub(super) type Reply = Response<http_body_util::combinators::BoxBody<Bytes, std::io::Error>>;
pub(super) fn full(data: Bytes) -> http_body_util::combinators::BoxBody<Bytes, std::io::Error> {
    Full::new(data).map_err(|never| match never {}).boxed()
}

pub(super) fn json_reply(status: u16, value: Value) -> Reply {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .body(full(Bytes::from(value.to_string())))
        .expect("fixed headers")
}

pub(super) fn error(status: u16, code: &str) -> Reply {
    json_reply(status, json!({"error":{"code":code}}))
}

pub(super) async fn dispatch(
    request: Request<Incoming>,
    state: Arc<State>,
    channel: Channel,
    host: String,
) -> std::io::Result<Reply> {
    let (mut parts, body) = request.into_parts();
    let receipt = super::ledger::Receipt::default();
    parts.extensions.insert(receipt.clone());
    let lease = super::sessions::Lease::default();
    parts.extensions.insert(lease.clone());
    let delay = Arc::new(std::sync::atomic::AtomicU64::new(0));
    parts.extensions.insert(delay.clone());
    state.metrics.accepted.fetch_add(1, Ordering::Relaxed);
    let response = handle(&parts, body, &state, channel, &host).await;
    let response = lease.wrap(receipt.wrap(response), &state.clock).await;
    let ms = delay.load(Ordering::Relaxed);
    if ms > 0 {
        state.clock.delay(ms).await;
    }
    if matches!(response.status().as_u16(), 401 | 403) {
        state.metrics.denied.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(hint) = response
        .extensions()
        .get::<super::transport::Headers>()
        .copied()
    {
        if hint.ms > 0 {
            state.clock.delay(hint.ms.into()).await
        }
        if hint.close {
            return Err(std::io::Error::from(std::io::ErrorKind::ConnectionAborted));
        }
    }
    if let Some(key) = response.extensions().get::<super::faults::Key>().cloned() {
        return super::faults::lose_ack(&state, key, response).await;
    }
    if let Some(w) = parts.extensions.get::<super::transport::Writes>()
        && let Some(id) = response
            .headers()
            .get("x-mock-request-id")
            .and_then(|v| v.to_str().ok()?.parse().ok())
    {
        w.released(id)
    }
    if let Some(flush) = parts.extensions.get::<super::transport::Flush>() {
        return Ok(flush.guard(response));
    }
    Ok(response)
}

fn valid_origin(parts: &Parts, host: &str) -> bool {
    let mut hosts = parts.headers.get_all(header::HOST).iter();
    if parts.uri.authority().is_some()
        || hosts.next().and_then(|v| v.to_str().ok()) != Some(host)
        || hosts.next().is_some()
    {
        return false;
    }
    let mut origins = parts.headers.get_all(header::ORIGIN).iter();
    if let Some(origin) = origins.next()
        && (origin != format!("http://{host}").as_str() || origins.next().is_some())
    {
        return false;
    }
    !parts.headers.contains_key("x-http-method-override")
}

fn json_type(parts: &Parts) -> bool {
    let mut values = parts.headers.get_all(header::CONTENT_TYPE).iter();
    let media = values
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next());
    media.is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
        && values.next().is_none()
        && !parts.headers.contains_key(header::CONTENT_ENCODING)
}

async fn read(parts: &Parts, body: Incoming, max: usize) -> Result<Bytes, Reply> {
    if parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|n| n > max as u64)
    {
        return Err(error(413, "body_limit"));
    }
    if parts.uri.path().starts_with("/services/v1/")
        && let Some(mime) = parts
            .headers
            .get("content-type")
            .and_then(|m| m.to_str().ok())
        && mime
            .split(';')
            .next()
            .is_some_and(|m| m.trim().eq_ignore_ascii_case("multipart/form-data"))
    {
        return super::services::uploads::read(body, mime).await;
    }
    let data = timeout(Duration::from_secs(3), Limited::new(body, max).collect()).await;
    match data {
        Ok(Ok(c)) if c.trailers().is_none() => Ok(c.to_bytes()),
        Ok(Ok(_)) => Err(error(400, "trailers_unsupported")),
        Ok(Err(e)) if e.is::<http_body_util::LengthLimitError>() => Err(error(413, "body_limit")),
        Ok(Err(_)) => Err(error(400, "invalid_body")),
        Err(_) => Err(error(408, "body_timeout")),
    }
}

async fn handle(
    parts: &Parts,
    body: Incoming,
    state: &Arc<State>,
    channel: Channel,
    host: &str,
) -> Reply {
    // Hyper's read buffer can grow by a final read. Limit parsed fields too.
    let head = parts.uri.to_string().len()
        + parts.method.as_str().len()
        + 14
        + parts
            .headers
            .iter()
            .map(|(name, value)| name.as_str().len() + value.len() + 4)
            .sum::<usize>();
    if head > 16384 {
        return error(431, "head_limit");
    }
    if !valid_origin(parts, host) {
        return error(403, "origin_denied");
    }
    if state.stopping.load(Ordering::Acquire) {
        return error(503, "stopping");
    }
    if channel == Channel::Data && !super::services::allows(state, parts.uri.path()) {
        return error(404, "unknown_route");
    }
    // LAN clients may reach the AI providers and the readiness probe only.
    // In particular, keep OAuth simulation and other non-provider tools local.
    if channel == Channel::Data
        && state.lan
        && !host.starts_with("127.0.0.1:")
        && parts.uri.path() != "/health"
        && Provider::from_path(parts.uri.path()).is_none()
    {
        return error(404, "unknown_route");
    }
    #[cfg(feature = "realtime")]
    if channel == Channel::Data && super::realtime::matches(parts.uri.path()) {
        if state.services.is_some() {
            return error(404, "unknown_route");
        }
        return super::realtime::open(state, parts, body);
    }
    #[cfg(feature = "realtime")]
    if channel == Channel::Data
        && parts.uri.path().starts_with("/services/v1/")
        && parts.headers.contains_key(header::UPGRADE)
    {
        if super::services::socketio::matches(state, parts.uri.path()) {
            return super::services::socketio::open(state, parts);
        }
        return super::services::socket::open(state, parts);
    }
    if parts.headers.contains_key(header::UPGRADE) {
        return error(400, "upgrade_unsupported");
    }
    let path = parts.uri.path();
    let method = parts.method.as_str();
    if method == "GET" && path == "/health" && parts.uri.query().is_none() {
        return json_reply(200, json!({"ready":true,"instance":state.id}));
    }
    #[cfg(feature = "studio")]
    if channel == Channel::Owner
        && method == "GET"
        && parts.uri.query().is_none()
        && let Some(asset) = super::studio::asset(path)
    {
        return asset;
    }
    if channel == Channel::Data
        && (path.starts_with("/oauth/") || path == "/.well-known/oauth-authorization-server")
    {
        if parts.uri.query().is_some()
            || [
                "authorization",
                "x-api-key",
                "x-goog-api-key",
                "cookie",
                "content-encoding",
            ]
            .iter()
            .any(|k| parts.headers.contains_key(*k))
        {
            return error(400, "invalid_oauth_request");
        }
        if method == "POST" {
            let mut media = parts.headers.get_all(header::CONTENT_TYPE).iter();
            if !media
                .next()
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                .is_some_and(|v| {
                    v.trim()
                        .eq_ignore_ascii_case("application/x-www-form-urlencoded")
                })
                || media.next().is_some()
            {
                return error(415, "form_required");
            }
        }
        let bytes = match read(parts, body, 8192).await {
            Ok(data) => data,
            Err(r) => return r,
        };
        if method != "POST" && !bytes.is_empty() {
            return error(400, "unexpected_body");
        }
        return state
            .oauth
            .lock()
            .unwrap()
            .handle(state, path, host, method, &bytes);
    }
    #[cfg(feature = "studio")]
    if channel == Channel::Owner && path == "/control/v1/local-session" {
        return state.studio.connect(parts, host);
    }
    let provider = Provider::from_path(path);
    let reject = |status, code| match (channel, provider) {
        (Channel::Data, Some(p)) => json_reply(status, discovery::problem(p, status, code)),
        _ => error(status, code),
    };
    let Some(key) = auth::credential(parts, channel, provider, state.allow_query) else {
        return reject(401, "invalid_credentials");
    };
    let mut viewer = None;
    if channel == Channel::Owner {
        let owner = state.keys.lock().unwrap().owner(&key);
        #[cfg(feature = "studio")]
        let owner = owner || state.studio.accepts(&key, parts);
        if !owner {
            viewer = state.live.lock().unwrap().lookup(&key);
            if viewer.is_none() {
                return reject(401, "invalid_credentials");
            }
            if method != "GET" {
                return reject(403, "read_only");
            }
        }
        if parts.uri.query().is_some() {
            return error(400, "invalid_query");
        }
    } else {
        let grant = state.keys.lock().unwrap().lookup(&key);
        let Some(grant) = grant else {
            return reject(401, "invalid_credentials");
        };
        if grant.provider.is_some() && grant.provider != provider || !grant.permits(parts) {
            return reject(403, "scope_denied");
        }
    }
    let service_input = channel == Channel::Data
        && path.starts_with("/services/v1/")
        && matches!(method, "POST" | "PUT" | "PATCH" | "DELETE");
    let json_input = method == "POST"
        || (channel == Channel::Data
            && matches!(method, "PUT" | "PATCH")
            && (path.starts_with("/custom/v1/") || path.starts_with("/services/v1/")))
        || (channel == Channel::Data && method == "DELETE" && path == "/local/ollama/api/delete");
    if json_input
        && !service_input
        && !json_type(parts)
        && !(channel == Channel::Data && method == "POST" && super::media::multipart(parts))
    {
        return reject(415, "json_required");
    }
    let maximum = if channel == Channel::Owner
        && !path.starts_with("/control/v1/catalog/")
        && path != "/control/v1/scenario"
        && path != "/control/v1/faults"
        && path != "/control/v1/ledger"
        && path != "/control/v1/profiles/preview"
        && path != "/control/v1/manual"
        && path != "/control/v1/editor"
        && path != "/control/v1/graph"
        && path != "/control/v1/services"
        && path != "/control/v1/service-journeys"
        && path != "/control/v1/service-jobs"
        && path != "/control/v1/service-mqtt"
        && path != "/control/v1/service-graphql"
        && path != "/control/v1/service-grpc"
        && path != "/control/v1/service-documents"
        && path != "/control/v1/service-compat"
        && path != "/control/v1/service-peers"
        && path != "/control/v1/service-io"
        && path != "/control/v1/service-traces"
        && path != "/control/v1/service-actions"
        && path != "/control/v1/service-scripts"
        && path != "/control/v1/service-client"
        && path != "/control/v1/service-operators"
        && path != "/control/v1/service-files"
        && path != "/control/v1/custom"
        && path != "/control/v1/runner"
        && path != "/control/v1/streams"
        && path != "/control/v1/packs"
        && path != "/control/v1/toolbox"
        && path != "/control/v1/projects"
        && path != "/control/v1/presets"
    {
        8192
    } else {
        mock_core::MAX_INPUT
    };
    let window = super::recordings::window(state, parts);
    let bytes = match read(parts, body, maximum).await {
        Ok(data) => data,
        Err(r) if matches!(path, "/openai/v1/inspect" | "/openai/v1/chat/completions") => {
            return reject(r.status().as_u16(), "invalid_upload");
        }
        Err(r) => return r,
    };
    if state.stopping.load(Ordering::Acquire) {
        return error(503, "stopping");
    }
    if !service_input && !json_input && !bytes.is_empty() {
        return error(400, "unexpected_body");
    }
    if channel == Channel::Owner {
        if let Some(ref reader) = viewer
            && state
                .live
                .lock()
                .unwrap()
                .lookup(&key)
                .is_none_or(|v| reader.id != v.id)
        {
            return error(401, "expired_viewer");
        }
        if let Some(reply) = super::live::read(parts, state, viewer.clone()) {
            return reply;
        }
        if viewer.is_some() {
            return error(403, "read_only");
        }
        #[cfg(feature = "studio")]
        if path == "/control/v1/try-chat" && method == "POST" {
            return super::studio::try_chat(state, &bytes).await;
        }
        #[cfg(feature = "studio")]
        if path == "/control/v1/lock-studio" && method == "POST" {
            state.studio.lock();
            return json_reply(200, json!({"locked":true}));
        }
        if path == "/control/v1/updates" {
            #[cfg(feature = "updates")]
            return update_control(method, &bytes).await;
            #[cfg(not(feature = "updates"))]
            return json_reply(200, Value::Null);
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-journeys" && method == "POST" {
            return super::services::journey::control(state, &bytes).await;
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-mqtt" && method == "POST" {
            return super::services::mqtt::manage(state, &bytes, true).await;
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-graphql" && method == "POST" {
            return super::services::graphql::manage(state, &bytes, true);
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-grpc" && method == "POST" {
            return super::services::grpc::manage(state, &bytes, true).await;
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-documents" && method == "POST" {
            return super::services::documents::manage(state, &bytes, true);
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-compat" && method == "POST" {
            return super::services::compat::manage(state, &bytes, true).await;
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-peers" && method == "POST" {
            return super::services::peers::manage(state, &bytes, true).await;
        }
        #[cfg(feature = "realtime")]
        if path == "/control/v1/service-io" && method == "POST" {
            return super::services::socketio::manage(state, &bytes).await;
        }
        if path == "/control/v1/service-traces" && method == "POST" {
            return super::services::traces::manage(state, &bytes, true);
        }
        if path == "/control/v1/service-actions" && method == "POST" {
            return super::services::actions::manage(state, &bytes, true, "owner", None);
        }
        if path == "/control/v1/service-scripts" && method == "POST" {
            return super::services::scripts::manage(state, &bytes, true);
        }
        if path == "/control/v1/service-jobs" && method == "POST" {
            return super::services::scheduler::manage(state, &state.client, &bytes);
        }
        if path == "/control/v1/service-client" && method == "POST" {
            return super::client::control(state, &state.client, &bytes);
        }
        if path == "/control/v1/service-operators" && method == "POST" {
            return super::services::operators::control(state, &bytes).await;
        }
        if path == "/control/v1/service-files" && method == "POST" {
            return super::services::files::control(state, bytes.to_vec()).await;
        }
        if path == "/control/v1/runner" {
            return super::runner::handle(state, method, &bytes).await;
        }
        if path == "/control/v1/team" {
            return state.team.control(state, method, &bytes).await;
        }
        if path == "/control/v1/manual" && method == "POST" {
            return super::manual::command(state, &bytes).await;
        }
        if path == "/control/v1/editor" && method == "POST" {
            return super::editor::edit(state, &bytes).await;
        }
        if path == "/control/v1/streams" && method == "POST" {
            return super::streams::command(state, &bytes).await;
        }
        return control(parts, &bytes, state);
    }
    // A revocation or expiration may have raced a slow body.
    let Some(mut grant) = state.keys.lock().unwrap().lookup(&key) else {
        return reject(401, "invalid_credentials");
    };
    let hint = |name: &str| {
        parts
            .headers
            .get(name)?
            .to_str()
            .ok()
            .filter(|s| super::catalog::valid_name(s))
            .map(str::to_owned)
    };
    for name in [
        "x-mock-run",
        "x-mock-actor",
        "x-mock-operation",
        "x-mock-version",
    ] {
        if parts.headers.get_all(name).iter().count() > 1
            || parts.headers.contains_key(name)
                && hint(name).is_none_or(|v| !mock_core::session::name(&v))
        {
            return reject(400, "invalid_identity");
        }
    }
    grant.lease = parts
        .extensions
        .get::<super::sessions::Lease>()
        .cloned()
        .unwrap_or_default();
    grant.delay = parts
        .extensions
        .get::<Arc<std::sync::atomic::AtomicU64>>()
        .cloned()
        .unwrap_or_default();
    grant.operation = hint("x-mock-operation");
    for field in [
        "x-mock-force",
        "x-mock-attempt",
        "x-mock-load",
        "x-mock-time-ms",
        "x-mock-draw-group",
        "x-mock-event",
        "x-mock-seed",
        "x-mock-region",
    ] {
        if parts.headers.get_all(field).iter().count() > 1
            || parts.headers.contains_key(field) && hint(field).is_none()
        {
            return reject(400, "invalid_draw_header");
        }
    }
    let number = |name: &str| hint(name).map(|t| t.parse::<u64>()).transpose();
    let (Ok(attempt), Ok(load), Ok(t), Ok(event), Ok(seed)) = (
        number("x-mock-attempt"),
        number("x-mock-load"),
        number("x-mock-time-ms"),
        number("x-mock-event"),
        number("x-mock-seed"),
    ) else {
        return reject(400, "invalid_draw_header");
    };
    if attempt == Some(0) || attempt.unwrap_or(1) > 1_000_000 || load.unwrap_or(0) > 1_000_000 {
        return reject(400, "invalid_draw_header");
    }
    grant.hints.attempt = attempt.unwrap_or(1) as u32;
    grant.hints.load = load.unwrap_or_else(|| state.metrics.active.load(Ordering::Relaxed)) as u32;
    grant.hints.event = event;
    grant.hints.seed = seed;
    grant.hints.force = hint("x-mock-force");
    grant.hints.group = hint("x-mock-draw-group").or_else(|| grant.operation.clone());
    grant.hints.region = hint("x-mock-region");
    grant.hints.time_ms = t.unwrap_or_else(|| state.clock.now());
    grant.expected = match hint("x-mock-version").map(|s| s.parse::<u64>()).transpose() {
        Ok(v) => v,
        Err(_) => return reject(400, "invalid_version"),
    };
    grant.hints.actor = hint("x-mock-actor");
    grant.hints.run = hint("x-mock-run");
    if parts.headers.contains_key("x-mock-tool-offer") {
        let Ok(Some(id)) = number("x-mock-tool-offer") else {
            return reject(400, "invalid_tool_offer");
        };
        if provider.is_none()
            || !super::faults::enabled(parts)
            || id == 0
            || parts.headers.get_all("x-mock-tool-offer").iter().count() != 1
            || super::toolbox::scope(&grant).is_err()
        {
            return reject(400, "invalid_tool_offer");
        }
        grant.tool_offer = Some(id);
    }
    if path.starts_with("/services/v1/") {
        #[cfg(feature = "realtime")]
        if let Some(reply) = super::services::documents::route(state, &grant, parts, &bytes) {
            return reply;
        }
        #[cfg(feature = "realtime")]
        if let Some(reply) = super::services::graphql::route(state, &grant, parts, &bytes) {
            return reply;
        }
        #[cfg(feature = "realtime")]
        if super::services::socketio::matches(state, path) {
            return super::services::socketio::poll(state, &grant, parts, &bytes).await;
        }
        if let Some(reply) = super::services::actions::route(state, &grant, parts, &bytes).await {
            return reply;
        }
        if let Some(reply) = super::services::scheduler::route(state, &grant, parts, &bytes) {
            return reply;
        }
        let measure = parts
            .headers
            .get("x-mock-measure")
            .filter(|v| *v == "1")
            .map(|_| std::time::Instant::now());
        let reply = super::services::dispatch(state, &grant, parts, &bytes);
        let mut reply = super::services::deliver(state, &grant, reply).await;
        let stamp = reply
            .extensions_mut()
            .remove::<super::services::traces::Stamp>();
        let mut reply = super::services::behavior::schedule(state, grant.id, reply).await;
        if let Some(start) = measure {
            let elapsed = start.elapsed().as_micros() as u64;
            reply
                .headers_mut()
                .insert("x-service-dispatch-us", elapsed.into());
        }
        return super::services::traces::observe(reply, stamp);
    }
    if let Some(reply) = state.team.data(state, &grant, parts, &bytes).await {
        return reply;
    }
    if path.starts_with("/custom/v1/") {
        return super::custom::dispatch(state, &grant, parts, &bytes).await;
    }
    if super::media::matches(path) {
        return super::media::dispatch(state, &grant, parts, &bytes);
    }
    if super::retrieval::matches(path) {
        if parts.uri.query().is_some() {
            return error(400, "invalid_query");
        }
        return super::retrieval::dispatch(state, &grant, method, path, &bytes);
    }
    if path.starts_with("/local/") {
        return super::local::dispatch(state, &grant, parts, &bytes).await;
    }
    if path.starts_with("/cloud/") {
        return super::cloud::dispatch(state, &grant, parts, &bytes);
    }
    if super::agents::matches(path) {
        return super::agents::dispatch(state, &grant, parts, &bytes);
    }
    if path == "/mcp" {
        return super::mcp::http(state, parts, &grant, &bytes);
    }
    if path == "/tools/v1/project" && method == "POST" {
        if parts.uri.query().is_some() {
            return reject(400, "invalid_query");
        }
        return super::projects::dispatch(state, &grant, &bytes);
    }
    if path == "/tools/v1/dispatch" && method == "POST" {
        if parts.uri.query().is_some() {
            return reject(400, "invalid_query");
        }
        return super::toolbox::dispatch(state, &grant, &bytes);
    }
    let (mapped, bytes) = if path.starts_with("/compatible/") {
        match super::presets::route(state, &grant, parts, &bytes) {
            super::presets::Route::Chat(head, body) => (Some(head), body),
            super::presets::Route::Discovery(reply) => return reply,
        }
    } else {
        (None, bytes)
    };
    let parts = mapped.as_deref().unwrap_or(parts);
    let path = parts.uri.path();
    grant.cancel = parts.extensions.get::<Arc<tokio::sync::Notify>>().cloned();
    grant.hints.language = hint("x-mock-language");
    grant.hints.client = hint("x-mock-client");
    grant.hints.route = Some(
        match path {
            "/openai/v1/generate"
            | "/openai/v1/explain"
            | "/openai/v1/simulate"
            | "/openai/v1/chat/completions" => "chat",
            "/openai/v1/responses" | "/openresponses/v1/responses" => "responses",
            "/anthropic/v1/messages"
            | "/anthropic-gateway/v1/messages"
            | "/anthropic/v1/messages/count_tokens" => "messages",
            "/gemini/v1beta/interactions" => "interactions",
            _ if provider == Some(Provider::Gemini) => "generate_content",
            _ => "other",
        }
        .into(),
    );
    if let Some(p) = provider {
        grant.receipt = parts
            .extensions
            .get::<super::ledger::Receipt>()
            .cloned()
            .unwrap_or_default();
        if let Some(reply) = grant.receipt.begin(state, &grant, p, parts, &bytes) {
            return reply;
        }
        match super::faults::select(parts, &bytes, p, &grant, state) {
            Ok(Some(incident)) => {
                let early = incident.early();
                grant.incident = Some(Arc::new(incident));
                if let Some(mut reply) = early {
                    let mut journal = state.inspector.lock().unwrap();
                    let route = if grant.hints.route.as_deref() == Some("chat") {
                        "openai.chat"
                    } else {
                        grant.hints.route.as_deref().unwrap_or("other")
                    };
                    let id=journal.remember(json!({"route":route,"method":"POST","key_id":grant.id,
                        "status":reply.status().as_u16(),"request_bytes":bytes.len(),"delivery":"faulted"}));
                    journal.annotate(id, parts, &bytes, &grant);
                    reply.headers_mut().insert("x-mock-request-id", id.into());
                    return reply;
                }
            }
            Ok(None) => {}
            Err(r) => return *r,
        }
    }
    if let Some(p) = provider
        && super::faults::enabled(parts)
        && let Some(reply) = super::manual::offer(state, parts, &bytes, p, &mut grant).await
    {
        return super::recordings::capture(window, state, parts, &bytes, &grant, p, reply);
    }
    let reply = provider_reply(parts, bytes.clone(), provider, &grant, state);
    if state.observed.is_none()
        && let Some(id) = reply
            .headers()
            .get("x-mock-request-id")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
    {
        grant.lease.observe(id, state.inspector.clone());
        state
            .inspector
            .lock()
            .unwrap()
            .annotate(id, parts, &bytes, &grant);
    }
    let reply = match &grant.incident {
        Some(incident) => incident.after(state, reply),
        None => reply,
    };
    match provider {
        Some(p) => super::recordings::capture(window, state, parts, &bytes, &grant, p, reply),
        None => reply,
    }
}
pub(super) fn provider_reply(
    parts: &Parts,
    bytes: Bytes,
    provider: Option<Provider>,
    grant: &super::auth::Grant,
    state: &State,
) -> Reply {
    let method = parts.method.as_str();
    let path = parts.uri.path();
    #[cfg(feature = "realtime")]
    if let Some(response) = super::services::journey::provider(state, grant, parts, &bytes) {
        return response;
    }
    if provider == Some(Provider::Gemini) && path != "/gemini/v1beta/check" {
        if !state.google_api.permits(path) {
            return json_reply(
                404,
                discovery::problem(Provider::Gemini, 404, "disabled_version"),
            );
        }
        if method != "GET"
            || !(path.starts_with("/gemini/v1beta/models") || path.starts_with("/gemini/v1/models"))
        {
            return super::gemini::handle(parts, &bytes, grant, state);
        }
    }
    if let Some(p) = provider
        && method == "GET"
        && (path.starts_with(discovery::root(p)) || path.starts_with("/gemini/v1/models"))
    {
        let catalog = grant
            .pinned
            .clone()
            .unwrap_or_else(|| state.registry.lock().unwrap().current.clone());
        let mut response = match discovery::lookup(parts, p, &catalog, grant, state) {
            Ok(value) => json_reply(200, value),
            Err((status, code)) => json_reply(status, discovery::problem(p, status, code)),
        };
        response
            .headers_mut()
            .insert("x-mock-revision", catalog.revision.into());
        return response;
    }
    if matches!(
        path,
        "/anthropic/v1/messages"
            | "/anthropic/v1/messages/count_tokens"
            | "/anthropic-gateway/v1/messages"
    ) && method == "POST"
    {
        return super::messages::handle(parts, &bytes, grant, state);
    }
    if path.starts_with("/openai/v1/responses") || path.starts_with("/openresponses/v1/responses") {
        return super::responses::handle(parts, &bytes, grant, state);
    }
    match (method, path) {
        ("POST", "/openai/v1/explain" | "/openai/v1/simulate") => {
            super::scenario::evaluate(parts, &bytes, grant, state)
        }
        ("POST", "/openai/v1/chat/completions" | "/openai/v1/generate") => {
            super::chat::complete(parts, &bytes, grant, state)
        }
        ("POST", "/openai/v1/inspect") => super::inspect::inspect(parts, &bytes, grant, state),
        ("GET", "/openai/v1/check" | "/anthropic/v1/check" | "/gemini/v1beta/check") => {
            json_reply(200, json!({"key_id":grant.id,"provider":provider}))
        }
        _ => error(404, "unsupported_route"),
    }
}

#[cfg(feature = "updates")]
async fn update_control(method: &str, body: &[u8]) -> Reply {
    use crate::updates;
    if method == "GET" {
        return json_reply(200, updates::status());
    }
    if method != "POST" {
        return error(405, "unsupported_method");
    }
    if updates::disabled() {
        return error(403, "updates_disabled");
    }
    let action = serde_json::from_slice::<Value>(body).unwrap_or_default();
    // Only a local CLI invocation can opt in to installing executables.
    let job = if action == json!({"action":"check"}) {
        tokio::task::spawn_blocking(|| updates::refresh(false, false))
    } else if action == json!({"action":"off"}) || action == json!({"action":"notify"}) {
        tokio::task::spawn_blocking(move || {
            updates::set_mode(action["action"].as_str().unwrap())?;
            Ok(updates::status())
        })
    } else {
        return error(400, "invalid_update_action");
    };
    match job.await {
        Ok(Ok(state)) => json_reply(200, state),
        Ok(Err(d)) => error(409, d.0),
        Err(_) => error(500, "update_worker_failed"),
    }
}
fn control(parts: &Parts, body: &[u8], state: &State) -> Reply {
    let path = parts.uri.path();
    match (parts.method.as_str(), path) {
        #[cfg(feature = "realtime")]
        ("GET" | "POST", "/control/v1/realtime") => {
            super::realtime::control(state, parts.method.as_str(), body)
        }
        ("POST", "/control/v1/service-identities") => {
            super::services::identity::control(state, body)
        }
        ("GET" | "POST", "/control/v1/services") => {
            super::services::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/custom") => {
            super::custom::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/media") => {
            super::media::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/local") => {
            super::local::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/cloud") => {
            super::cloud::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/presets") => {
            super::presets::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/agents") => {
            super::agents::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/mcp") => {
            super::mcp::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/projects") => {
            super::projects::control(state, parts.method.as_str(), body)
        }
        ("GET" | "POST", "/control/v1/toolbox") => {
            super::toolbox::control(state, parts.method.as_str(), body)
        }
        ("GET", "/control/v1/packs") => json_reply(200, state.recordings.lock().unwrap().status()),
        ("POST", "/control/v1/packs") => super::recordings::command(state, body),
        ("GET", "/control/v1/manual") => json_reply(200, state.manual.lock().unwrap().status()),
        ("GET", "/control/v1/oauth") => json_reply(200, state.oauth.lock().unwrap().status()),
        ("POST", "/control/v1/oauth") => state.oauth.lock().unwrap().owner(state, body),
        ("POST", "/control/v1/profiles/preview") => super::profiles::preview(state, body),
        ("POST", "/control/v1/keys/rotate") => super::profiles::rotate(state, body),
        ("GET", "/control/v1/keys") => json_reply(200, state.keys.lock().unwrap().inventory()),
        ("GET", "/control/v1/ledger") => {
            json_reply(200, state.ledger.lock().unwrap().view(state.clock.now()))
        }
        ("POST", "/control/v1/ledger") => super::ledger::change(state, body),
        ("GET", "/control/v1/faults") => json_reply(200, state.faults.lock().unwrap().status()),
        ("POST", "/control/v1/faults") => state.faults.lock().unwrap().change(body),
        ("GET", "/control/v1/clock") => json_reply(200, state.clock.status()),
        ("POST", "/control/v1/clock") => state.clock.command(body),
        ("GET", "/control/v1/generators") => {
            json_reply(200, state.generators.lock().unwrap().list())
        }
        ("POST", "/control/v1/generators") => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Operation {
                id: u64,
                command: String,
            }
            let Ok(op) = parse::<Operation>(body, Format::Json) else {
                return error(400, "invalid_generator_command");
            };
            state.generators.lock().unwrap().command(op.id, &op.command)
        }
        ("GET", "/control/v1/sessions") => json_reply(200, state.sessions.lock().unwrap().list()),
        ("POST", "/control/v1/sessions") => super::sessions::command(state, body),
        ("GET", "/control/v1/graph") => json_reply(200, state.graph.lock().unwrap().view()),
        ("POST", "/control/v1/graph") => super::graph::control(state, body),
        ("GET", "/control/v1/scenario/source") => super::editor::source(state),
        ("GET", "/control/v1/scenario") => json_reply(200, state.scenario.lock().unwrap().status()),
        ("POST", "/control/v1/scenario") => super::scenario::replace(body, state),
        ("POST", "/control/v1/inspect/synthetic") => super::inspect::synthetic(body, state),
        ("POST", "/control/v1/viewers") => {
            let response = state.live.lock().unwrap().manage(body);
            #[cfg(feature = "studio")]
            if response.status() == 201 {
                state.studio.stop_automatic();
            }
            response
        }
        ("GET", "/control/v1/captures") => {
            json_reply(200, state.inspector.lock().unwrap().capture_status())
        }
        ("POST", "/control/v1/captures") => state.inspector.lock().unwrap().capture_command(body),
        ("POST", "/control/v1/requests/diff") => {
            let Ok(pair) = parse::<super::inspect::Diff>(body, Format::Json) else {
                return error(400, "invalid_diff");
            };
            match state.inspector.lock().unwrap().diff(pair.left, pair.right) {
                Some(value) => json_reply(200, value),
                None => error(404, "request_evicted_or_unknown"),
            }
        }
        ("GET", "/control/v1/capabilities") => json_reply(
            200,
            json!({"instance":state.id,"offline":!state.targets.external(),"client_targets":state.targets.configured(),"studio":cfg!(feature="studio"),"streaming":!state.no_stream,
            "features":["manual","live_metadata","mock_oauth","virtual_billing","faults","virtual_clock","test_keys","health","metrics","shutdown","model_discovery","catalog_revisions","request_inspection","scenario_rules","chat_completions","responses","openresponses","messages","generate_content","gemini_interactions"],"query_keys":state.allow_query}),
        ),
        ("GET", "/control/v1/catalog") => {
            json_reply(200, state.registry.lock().unwrap().current.export())
        }
        (
            "POST",
            "/control/v1/catalog/preview"
            | "/control/v1/catalog/activate"
            | "/control/v1/catalog/rollback",
        ) => {
            let (version, replacement) = if path.ends_with("/rollback") {
                let Ok(r) = parse::<Rollback>(body, Format::Json) else {
                    return error(400, "invalid_rollback");
                };
                (r.expected, None)
            } else {
                let Ok(c) = parse::<Change>(body, Format::Json) else {
                    return error(400, "invalid_catalog");
                };
                (c.expected, Some(c.catalog))
            };
            match state.registry.lock().unwrap().update(
                version,
                replacement,
                path.ends_with("/preview"),
            ) {
                Ok(diff) => json_reply(200, diff),
                Err(e) => error(
                    if matches!(e.0, "stale_revision" | "nothing_to_restore") {
                        409
                    } else {
                        400
                    },
                    e.0,
                ),
            }
        }
        ("GET", "/control/v1/metrics") => {
            let m = &state.metrics;
            json_reply(
                200,
                json!({"requests":m.accepted.load(Ordering::Relaxed),
                "denied":m.denied.load(Ordering::Relaxed),"stream_body_bytes_offered":m.offered.load(Ordering::Relaxed),
                "data_http_bytes_written":m.written.load(Ordering::Relaxed),"connection_timeouts":m.timed_out.load(Ordering::Relaxed)}),
            )
        }
        ("POST", "/control/v1/keys") => {
            let Ok(opts) = parse::<auth::Options>(body, Format::Json) else {
                return error(400, "invalid_key_options");
            };
            state.keys.lock().unwrap().expire();
            let pinned = if opts.pin_catalog {
                match state.registry.lock().unwrap().pin() {
                    Ok(c) => Some(c),
                    Err(e) => return error(409, e.0),
                }
            } else {
                None
            };
            match state.keys.lock().unwrap().issue(opts, pinned) {
                Ok((token, id)) => json_reply(201, json!({"id":id,"test":token})),
                Err(e) => error(
                    if matches!(e.0, "invalid_label" | "invalid_ttl" | "invalid_model_scope") {
                        400
                    } else {
                        503
                    },
                    e.0,
                ),
            }
        }
        ("DELETE", p) if p.starts_with("/control/v1/keys/") => {
            let Some(id) = p.rsplit('/').next().and_then(|s| s.parse::<u64>().ok()) else {
                return error(400, "invalid_id");
            };
            if path != format!("/control/v1/keys/{id}") {
                return error(400, "invalid_id");
            }
            if state.keys.lock().unwrap().revoke(id) {
                super::profiles::clear(state, id);
                json_reply(200, json!({"revoked":id}))
            } else {
                error(404, "unknown_key")
            }
        }
        ("POST", "/control/v1/shutdown") => {
            if !matches!(mock_core::decode(body,Format::Json),Ok(Value::Object(obj)) if obj.is_empty())
            {
                return error(400, "expected_empty_object");
            }
            state.shutdown();
            json_reply(202, json!({"stopping":true}))
        }
        _ => error(404, "unknown_control"),
    }
}
