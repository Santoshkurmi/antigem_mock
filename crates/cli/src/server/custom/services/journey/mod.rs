//! One declared application event links an order transaction to a room and
//! a local status model. No adapter can choose another project or destination.
use super::*;
use crate::server::auth::{self, Provider};
use mock_core::validation::Schema;
mod drive;
mod owner;
pub(in crate::server) use owner::control;
const INVALID_LINK: Diagnostic = Diagnostic("journey_invalid");
const DENIED: Diagnostic = Diagnostic("journey_scope");
const STALE: Diagnostic = Diagnostic("journey_conflict");
const CYCLE: Diagnostic = Diagnostic("journey_cycle");
const FAILED: Diagnostic = Diagnostic("journey_incomplete");
const DISABLED: Diagnostic = Diagnostic("journey_disabled");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: String,
    project: String,
    source: String,
    collection: String,
    event: String,
    contract: Value,
    socket: String,
    room: String,
    chat: String,
    model: String,
    fields: BTreeSet<String>,
    links: Vec<(String, String)>,
    fanout: usize,
}
pub(super) struct Link {
    config: Config,
    contract: Schema,
    auth: String,
    protocol: String,
    ws_path: String,
    pub(super) endpoint: String,
}
fn cycle(start: &str, at: &str, edges: &[(String, String)], seen: &mut BTreeSet<String>) -> bool {
    if !seen.insert(at.into()) {
        return false;
    }
    edges
        .iter()
        .filter(|(a, _)| a == at)
        .any(|(_, b)| b == start || cycle(start, b, edges, seen))
}
impl Link {
    pub(super) fn receipt_source(&self, id: &str) -> bool {
        self.config.source == id && self.config.collection == "orders"
    }
    pub(super) fn matches(&self, id: &str, path: &str, parts: &Parts) -> bool {
        self.config.source == id && path == self.endpoint && parts.method == "POST"
    }
    pub(super) fn compile(input: &Value, plan: &Plan) -> Result<Self> {
        let config: Config = serde_json::from_value(input.clone()).map_err(|_| INVALID_LINK)?;
        let c = &config;
        if c.schema != "antigem.journey/v1"
            || c.project != plan.source.id
            || !safe(&c.model)
            || !safe(&c.event)
            || c.fanout == 0
            || c.fanout > 8
            || c.links.len() > 12
        {
            return Err(INVALID_LINK);
        }
        if c.links
            .iter()
            .any(|(a, _)| cycle(a, a, &c.links, &mut BTreeSet::new()))
        {
            return Err(CYCLE);
        }
        if c.links.len() != 2
            || [&c.socket, &c.chat]
                .iter()
                .any(|id| !c.links.contains(&(c.source.clone(), (*id).clone())))
        {
            return Err(INVALID_LINK);
        }
        let Some(Service::Http {
            identity: None,
            workflows: Some(flow),
            ..
        }) = plan.lookup(&c.source)
        else {
            return Err(INVALID_LINK);
        };
        if !matches!(plan.lookup(&c.chat), Some(Service::Ai { .. })) {
            return Err(INVALID_LINK);
        }
        let model = plan.models.get(&c.source).ok_or(INVALID_LINK)?;
        let table = model.collections.get(&c.collection).ok_or(INVALID_LINK)?;
        let path = table.journey_path(&c.collection, &c.fields)?;
        let endpoint = format!("{}/{path}", model.mount);
        let producer = flow["routes"]
            .as_array()
            .and_then(|v| {
                v.iter()
                    .find(|r| r["collection"] == c.collection && r["operation"] == "create")
            })
            .ok_or(INVALID_LINK)?;
        let nodes = flow["functions"][producer["flow"].as_str().ok_or(INVALID_LINK)?]["nodes"]
            .as_object()
            .ok_or(INVALID_LINK)?;
        if !nodes
            .values()
            .any(|n| n["kind"] == "event" && n["name"] == c.event)
        {
            return Err(INVALID_LINK);
        }
        let (auth, protocol, ws_path) = plan
            .socket_profiles
            .get(&c.socket)
            .ok_or(INVALID_LINK)?
            .channel(&c.room)?;
        let contract = Schema::compile(&c.contract)?;
        if c.contract["type"] != "object" || c.contract["additionalProperties"] != false {
            return Err(INVALID_LINK);
        }
        Ok(Self {
            auth: auth.into(),
            protocol: protocol.into(),
            ws_path: ws_path.into(),
            endpoint,
            contract,
            config,
        })
    }
    fn view(&self) -> Value {
        let c = &self.config;
        json!({"project":c.project,"source":c.source,"collection":c.collection,"model":c.model,"socket":c.socket,
            "room":c.room,"chat":c.chat,"event":c.event,"fanout":c.fanout,"fields":c.fields,"links":c.links})
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    project: String,
    run: String,
    actor: String,
    tenant: String,
    order: Value,
    #[serde(default = "default_key")]
    key_id: u64,
    chat_key_id: Option<u64>,
    #[serde(default)]
    fault: String,
    #[serde(default)]
    paused: bool,
}
fn default_key() -> u64 {
    1
}
struct Run {
    start: Start,
    parent: Option<String>,
    correlation: String,
    paused: bool,
    revoked: bool,
    executing: bool,
    order: Option<String>,
    total: Option<u64>,
    event: Option<String>,
    state: String,
    notified: Vec<String>,
    acked: bool,
    chat: bool,
    message: Option<String>,
    missing: bool,
    history: VecDeque<Value>,
    serial: u64,
    changes: Vec<Value>,
    fault: String,
}
impl Run {
    fn record(&mut self, now: u64, adapter: &str, step: &str) {
        self.serial += 1;
        if self.history.len() >= 64 {
            self.history.pop_front();
        }
        self.history.push_back(
            json!({"id":self.serial,"parent":self.serial.checked_sub(1).filter(|n|*n>0),
            "at_ms":now,"adapter":adapter,"step":step,"correlation":self.correlation}),
        );
    }
    fn pending(&self) -> Vec<&'static str> {
        if self.revoked {
            return vec!["revoked"];
        }
        let mut effects = vec![];
        if self.order.is_none() {
            effects.push("checkout")
        }
        if self.missing {
            effects.push("missing_event")
        }
        if self.notified.is_empty() {
            effects.push("publish")
        } else if !self.acked {
            effects.push("acknowledge")
        }
        if !self.chat {
            effects.push("chat")
        }
        effects
    }
    fn summary(&self) -> Value {
        let pending = self.pending();
        json!({"run":self.start.run,"parent":self.parent,"project":self.start.project,"tenant":self.start.tenant,"actor":self.start.actor,
            "correlation":self.correlation,"paused":self.paused,"executing":self.executing,"revoked":self.revoked,"fault":self.fault,
            "order":self.order,"total_cents":self.total,"event_id":self.event,"status":self.state,"committed":self.order.is_some(),
            "recipients":self.notified.len(),"acknowledged":self.acked,"chat":self.chat,"message":self.message,"changes":self.changes,
            "passed":pending.is_empty(),"pending":pending,"timeline":self.history})
    }
    fn scope(&self, g: &Grant, chat: bool) -> bool {
        !self.revoked
            && g.id
                == if chat {
                    self.start.chat_key_id.unwrap_or(0)
                } else {
                    self.start.key_id
                }
            && g.hints.account.as_ref() == Some(&self.start.tenant)
            && g.hints.actor.as_ref() == Some(&self.start.actor)
    }
    fn publish(&mut self, link: &Link, hub: &mut socket::Hub, now: u64, disabled: bool) {
        if self.paused
            || self.revoked
            || self.missing
            || self.order.is_none()
            || !self.notified.is_empty()
        {
            return;
        }
        if disabled || matches!(self.fault.as_str(), "hold" | "socket") {
            self.record(
                now,
                "socket",
                if disabled {
                    "disabled"
                } else if self.fault == "hold" {
                    "held"
                } else {
                    "dropped"
                },
            );
            return;
        }
        let Some(event) = self.event.as_deref() else {
            return;
        };
        let c = &link.config;
        let data = json!({"order":self.order,"total_cents":self.total,"status":self.state,"correlation":self.correlation,"event_id":event});
        let result = hub.committed(
            socket::Publication {
                key: self.start.key_id,
                run: &self.start.run,
                actor: &self.start.actor,
                service: &c.socket,
                room: &c.room,
                event: &c.event,
                id: event,
                data,
                maximum: c.fanout,
            },
            now,
        );
        match result {
            Ok(ids) => {
                self.notified = ids;
                self.record(now, "socket", "enqueued")
            }
            Err(e) => self.record(
                now,
                "socket",
                if e == MISS {
                    "no_subscriber"
                } else {
                    "capacity"
                },
            ),
        }
    }
    fn observe(&mut self, hub: &socket::Hub, now: u64) {
        if !self.acked
            && !self.notified.is_empty()
            && self
                .event
                .as_deref()
                .is_some_and(|event| self.notified.iter().all(|id| hub.confirmed(id, event)))
        {
            self.acked = true;
            self.record(now, "socket", "acknowledged");
        }
    }
}
#[derive(Default)]
pub(super) struct Desk {
    runs: BTreeMap<String, Run>,
    disabled: BTreeSet<String>,
}
impl Desk {
    pub(super) fn holds(&self, tenant: &str, run: &str) -> bool {
        self.runs
            .get(run)
            .is_some_and(|r| !r.revoked && r.start.tenant == tenant)
    }
    pub(super) fn receipt(&self, g: &Grant) -> Option<&str> {
        let row = self.runs.get(g.hints.run.as_ref()?)?;
        if !row.scope(g, false) || row.paused {
            return None;
        }
        row.order.as_deref()
    }
    pub(super) fn can_read(&self, g: &Grant) -> bool {
        g.hints
            .run
            .as_ref()
            .and_then(|run| self.runs.get(run))
            .is_none_or(|row| row.scope(g, false))
    }
    pub(super) fn admitted(&self, run: &str, key: u64, correlation: &str) -> bool {
        self.runs.get(run).is_some_and(|r| {
            !r.revoked && !r.paused && r.start.key_id == key && r.correlation == correlation
        }) && !self.disabled.contains("http")
    }
    pub(super) fn admit(
        &mut self,
        link: &Link,
        g: &Grant,
        request: &Parts,
        raw: &[u8],
        now: u64,
    ) -> Result<Option<String>> {
        let Some(run) = g.hints.run.as_ref().and_then(|id| self.runs.get_mut(id)) else {
            return Ok(None);
        };
        if !run.scope(g, false) {
            return Err(DENIED);
        }
        let correlation = request
            .headers
            .get("x-fixture-correlation")
            .and_then(|v| v.to_str().ok());
        let key = request
            .headers
            .get("idempotency-key")
            .and_then(|v| v.to_str().ok());
        if request
            .headers
            .get_all("x-fixture-correlation")
            .iter()
            .count()
            != 1
            || correlation != Some(&run.correlation)
            || key != correlation
            || request.uri.query().is_some()
            || decode(raw, Format::Json)? != run.start.order
        {
            return Err(STALE);
        }
        if run.paused {
            return Err(STALE);
        }
        if self.disabled.contains("http") || run.fault == "http" {
            run.record(now, "http", "rejected");
            return Err(DISABLED);
        }
        if link.config.project != run.start.project {
            return Err(DENIED);
        }
        run.record(now, "http", "admitted");
        Ok(Some(run.correlation.clone()))
    }
    pub(super) fn reset(&mut self) {
        *self = Self::default()
    }
    pub(super) fn sweep(&mut self, hub: &mut socket::Hub, now: u64, live: &impl Fn(u64) -> bool) {
        for r in self.runs.values_mut() {
            if !r.revoked
                && (!live(r.start.key_id) || r.start.chat_key_id.is_some_and(|key| !live(key)))
            {
                r.revoked = true;
                hub.withdraw(&r.start.run, &r.start.actor, r.start.key_id);
                r.record(now, "host", "revoked");
            }
            r.observe(hub, now)
        }
    }
}

#[derive(Clone)]
pub(super) struct Notice {
    pub correlation: String,
    pub body: Value,
    pub changes: Vec<Value>,
    pub events: Vec<Value>,
    pub replay: bool,
}
pub(super) fn committed(
    book: &mut Registry,
    run: &str,
    notice: Notice,
    reply: &mut Reply,
    now: u64,
) {
    let Some(link) = book.active.as_ref().and_then(|p| p.link.as_ref()) else {
        return;
    };
    let Some(r) = book
        .journeys
        .runs
        .get_mut(run)
        .filter(|r| r.correlation == notice.correlation)
    else {
        return;
    };
    if notice.replay {
        r.record(now, "http", "receipt_replay")
    } else {
        r.order = notice.body["id"].as_str().map(String::from);
        r.total = notice.body["total_cents"].as_u64();
        r.changes = notice.changes;
        r.record(now, "database", "committed");
        let events = notice
            .events
            .iter()
            .filter(|e| e["name"] == link.config.event)
            .collect::<Vec<_>>();
        if events.len() != 1
            || !link
                .contract
                .validate(&events[0]["data"], "", 1)
                .is_ok_and(|v| v.is_empty())
            || events[0]["data"]["order"] != notice.body["id"]
            || events[0]["data"]["total_cents"] != notice.body["total_cents"]
        {
            r.missing = true;
            r.record(now, "database", "missing_effect")
        } else {
            r.event = Some(format!(
                "evt-{}",
                &hash(
                    json!([r.start.project, r.correlation, r.order])
                        .to_string()
                        .as_bytes()
                )[..24]
            ));
            r.record(now, "database", "typed_event");
            r.publish(
                link,
                &mut book.sockets,
                now,
                book.journeys.disabled.contains("socket"),
            )
        }
    }
    if let Some(id) = &r.event
        && let Ok(value) = id.parse()
    {
        reply.headers_mut().insert("x-service-event", value);
    }
    if let Ok(value) = r.correlation.parse() {
        reply.headers_mut().insert("x-service-correlation", value);
    }
}

fn chat_inner(
    book: &mut Registry,
    g: &Grant,
    parts: &Parts,
    body: &Value,
    provider: bool,
    now: u64,
) -> Result<Reply> {
    let plan = book.active.as_ref().ok_or(MISS)?;
    let link = plan.link.as_ref().ok_or(MISS)?;
    let run = g.hints.run.as_deref().ok_or(DENIED)?;
    let row = book.journeys.runs.get_mut(run).ok_or(DENIED)?;
    let c = &link.config;
    if parts
        .headers
        .get_all("x-fixture-correlation")
        .iter()
        .count()
        != 1
        || !row.scope(g, provider)
        || body["model"] != c.model
        || parts
            .headers
            .get("x-fixture-correlation")
            .and_then(|h| h.to_str().ok())
            != Some(&row.correlation)
        || parts.method != "POST"
        || parts.uri.query().is_some()
    {
        return Err(DENIED);
    }
    if provider
        && (!g.allows(&c.model)
            || g.provider != Some(Provider::Openai)
            || g.scopes != Some([Scope::Generate].into()))
    {
        return Err(DENIED);
    }
    if !body.as_object().is_some_and(|o| {
        o.keys()
            .all(|k| matches!(k.as_str(), "model" | "messages" | "stream"))
    }) || body.get("stream").is_some_and(|v| v != false)
        || body["messages"] != json!([{"role":"user","content":"status"}])
    {
        return Err(BAD);
    }
    if row.paused || row.fault == "hold" {
        return Err(STALE);
    }
    if book.journeys.disabled.contains("chat") || row.fault == "chat" {
        row.record(now, "chat", "unavailable");
        return Err(DISABLED);
    }
    let id = row.order.as_deref().ok_or(FAILED)?;
    let event = row.event.as_ref().ok_or(FAILED)?;
    let op = serde_json::from_value(
        json!({"service":c.source,"tenant":row.start.tenant,"run":run,"actor":row.start.actor,
        "method":"GET","path":format!("/{}/{id}",link.endpoint),"preview":true}),
    )
    .map_err(|_| INVALID_LINK)?;
    let stored = book.database.call(plan, op, now)?;
    let record = &stored["body"];
    if record["id"] != id || record["total_cents"] != row.total.ok_or(FAILED)? {
        return Err(FAILED);
    }
    let text = format!(
        "Order {id} is {}. Total {} cents. Event {event}.",
        row.state, record["total_cents"]
    );
    let response = json!({"id":format!("chatcmpl-{}",row.correlation),"object":"chat.completion","model":c.model,"created":0,
        "choices":[{"index":0,"message":{"role":"assistant","content":text},"finish_reason":"stop"}],
        "journey":{"correlation":row.correlation,"event_id":event,"status":row.state,"order":id,"total_cents":row.total}});
    row.message = Some(text);
    row.chat = true;
    row.record(now, "chat", "resolved");
    Ok(json_reply(200, response))
}
pub(super) fn for_service(
    book: &mut Registry,
    g: &Grant,
    parts: &Parts,
    bytes: &[u8],
    now: u64,
) -> Option<Reply> {
    let link = book.active.as_ref()?.link.as_ref()?;
    if parts.uri.path() != format!("{PREFIX}{}/chat/completions", link.config.chat) {
        return None;
    }
    Some(
        decode(bytes, Format::Json)
            .and_then(|v| chat_inner(book, g, parts, &v, false, now))
            .unwrap_or_else(failure),
    )
}
pub(in crate::server) fn provider(
    s: &State,
    g: &Grant,
    parts: &Parts,
    bytes: &[u8],
) -> Option<Reply> {
    if parts.uri.path() != "/openai/v1/chat/completions" {
        return None;
    }
    let services = s.services.as_ref()?;
    let mut keys = s.keys.lock().unwrap();
    keys.expire();
    let mut book = services.lock().unwrap();
    let link = book.active.as_ref()?.link.as_ref()?;
    let value = decode(bytes, Format::Json).ok()?;
    if value["model"] != link.config.model {
        return None;
    }
    let valid = g
        .hints
        .run
        .as_ref()
        .and_then(|run| book.journeys.runs.get(run))
        .is_some_and(|r| keys.is_live(r.start.key_id));
    if !valid {
        return Some(error(403, DENIED.0));
    }
    Some(chat_inner(&mut book, g, parts, &value, true, s.clock.now()).unwrap_or_else(failure))
}
pub(super) fn failure(d: Diagnostic) -> Reply {
    error(
        match d {
            DENIED => 403,
            STALE | FAILED => 409,
            DISABLED => 503,
            MISS => 404,
            LIMIT => 413,
            _ => 400,
        },
        d.0,
    )
}
