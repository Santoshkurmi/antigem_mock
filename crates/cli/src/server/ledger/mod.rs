//! Synthetic accounting on the ordinary HTTP path. A recorded provider usage
//! fixture is independent of locally measured demand and virtual charges.
mod delivery;
mod storage;
use super::{
    State,
    auth::{Grant, Provider},
    routes::{Reply, error, json_reply},
};
use hyper::http::request::Parts;
use mock_core::{
    Diagnostic, Format, Result,
    billing::{Book, Limits, Outcome, Policy, Request, Ticket, Work},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex},
};

pub use delivery::Receipt;
const BAD: Diagnostic = Diagnostic("invalid_ledger_command");
const FAILED: Diagnostic = Diagnostic("ledger_storage");
#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
struct Prefix {
    account: String,
    key: u64,
    model: String,
    revision: u64,
    hash: String,
}
struct Admission {
    ticket: Ticket,
    prefix: Option<Prefix>,
    generation: u64,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Group {
        name: String,
        limits: Limits,
    },
    Account {
        name: String,
        policy: Policy,
        key_id: Option<u64>,
    },
    Update {
        account: String,
        policy: Policy,
    },
    Attach {
        account: String,
        key_id: u64,
    },
    Reset {
        account: String,
    },
    Invalidate {
        account: String,
    },
    Reconcile {
        id: u64,
        commit: bool,
    },
    Reserve {
        account: String,
        model: String,
        work: Work,
        estimate: u64,
    },
    Settle {
        id: u64,
        outcome: Outcome,
        body_bytes: u64,
    },
}
#[derive(Default)]
pub struct Ledger {
    base: u64,
    book: Book,
    bindings: BTreeMap<u64, String>,
    generation: BTreeMap<String, u64>,
    manual: BTreeSet<u64>,
    cache: BTreeMap<Prefix, u64>,
    store: Option<storage::Store>,
    failed: bool,
}
impl Ledger {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let (store, book) = storage::Store::open(path)?;
        Ok(Self {
            base: book.time,
            book,
            store: Some(store),
            ..Self::default()
        })
    }
    fn tick(&mut self, now: u64) {
        self.book.advance(self.base.saturating_add(now));
        self.cache.retain(|_, t| *t > self.book.time)
    }
    fn commit(&mut self, book: Book) -> Result<()> {
        if self.failed {
            return Err(FAILED);
        }
        if let Some(store) = &self.store {
            store.save(&book)?
        }
        self.book = book;
        Ok(())
    }
    pub fn retain(&mut self, live: impl Fn(u64) -> bool) {
        self.bindings.retain(|id, _| live(*id));
        self.cache.retain(|p, _| live(p.key));
    }
    pub(super) fn rotate(&mut self, old: u64, new: u64) {
        if let Some(account) = self.bindings.remove(&old) {
            self.bindings.insert(new, account);
        }
        self.cache.retain(|prefix, _| prefix.key != old);
    }
    pub fn account_exists(&self, account: &str) -> bool {
        self.book.accounts.contains_key(account)
    }
    pub fn attach(&mut self, key: u64, account: &str) -> Result<()> {
        if !self.account_exists(account) || self.bindings.contains_key(&key) {
            return Err(BAD);
        }
        self.bindings.insert(key, account.into());
        Ok(())
    }
    pub fn view(&mut self, now: u64) -> Value {
        self.tick(now);
        json!({"schema":"antigem.billing/v1","virtual":true,"storage_failed":self.failed,
          "bindings":self.bindings,"cache_entries":self.cache.len(),"ledger":self.book})
    }
    fn change(&mut self, mut input: Value, s: &State) -> Result<Value> {
        let expected = input
            .as_object_mut()
            .and_then(|m| m.remove("expected"))
            .and_then(|v| v.as_u64())
            .ok_or(BAD)?;
        if expected != self.book.revision {
            return Err(Diagnostic("stale_revision"));
        }
        let cmd: Command = serde_json::from_value(input).map_err(|_| BAD)?;
        let now = s.clock.now();
        self.tick(now);
        let mut next = self.book.clone();
        let mut bind = None;
        let mut clear = None;
        let mut manual = None;
        let mut finished = None;
        match cmd {
            Command::Group { name, limits } => next.add_group(&name, limits)?,
            Command::Account {
                name,
                policy,
                key_id,
            } => {
                next.add(&name, policy)?;
                if let Some(id) = key_id {
                    bind = Some((id, name))
                }
            }
            Command::Update { account, policy } => {
                next.update(&account, policy)?;
                clear = Some(account)
            }
            Command::Attach { account, key_id } => bind = Some((key_id, account)),
            Command::Reset { account } => {
                next.reset(&account)?;
                clear = Some(account)
            }
            Command::Invalidate { account } => {
                if !self.account_exists(&account) {
                    return Err(BAD);
                }
                clear = Some(account)
            }
            Command::Reconcile { id, commit } => {
                next.finish(
                    id,
                    if commit {
                        Outcome::RecoveredCommit
                    } else {
                        Outcome::RecoveredRelease
                    },
                    0,
                    None,
                )?;
            }
            Command::Reserve {
                account,
                model,
                work,
                estimate,
            } => {
                if !matches!(work, Work::Child | Work::Background) {
                    return Err(BAD);
                }
                manual = Some(
                    next.reserve(Request {
                        account,
                        model,
                        work,
                        attempt: 1,
                        stream: false,
                        estimate,
                        prefix_units: 0,
                        hit: false,
                    })?
                    .id,
                );
            }
            Command::Settle {
                id,
                outcome,
                body_bytes,
            } => {
                if !self.manual.contains(&id)
                    || !matches!(
                        outcome,
                        Outcome::Success | Outcome::Failure | Outcome::Canceled
                    )
                {
                    return Err(BAD);
                }
                let t = next.pending.get(&id).ok_or(BAD)?;
                if t.fixed_output.is_none() && body_bytes.div_ceil(4) > t.max_output {
                    return Err(Diagnostic("usage_limit"));
                }
                next.finish(id, outcome, body_bytes, None)?;
                finished = Some(id)
            }
        }
        if let Some((id, name)) = &bind
            && (!s.keys.lock().unwrap().is_live(*id)
                || self.bindings.contains_key(id)
                || !next.accounts.contains_key(name))
        {
            return Err(Diagnostic("invalid_binding"));
        }
        next.revision = next.revision.checked_add(1).ok_or(BAD)?;
        self.commit(next)?;
        if let Some(id) = manual {
            self.manual.insert(id);
        }
        if let Some(id) = finished {
            self.manual.remove(&id);
        }
        if let Some((id, name)) = bind {
            self.attach(id, &name)?
        }
        if let Some(account) = clear {
            self.cache.retain(|p, _| p.account != account);
            self.generation.insert(account, self.book.revision);
        }
        Ok(json!({"revision":self.book.revision,"reservation":manual}))
    }
    fn admit(
        &mut self,
        s: &State,
        g: &Grant,
        p: Provider,
        parts: &Parts,
        data: &[u8],
    ) -> Result<Option<Admission>> {
        if self.failed {
            return Err(FAILED);
        }
        let Some(account) = self.bindings.get(&g.id).cloned() else {
            return Ok(None);
        };
        self.tick(s.clock.now());
        let policy = &self.book.policies[&account];
        let value = mock_core::decode(data, Format::Json)?;
        let model = value["model"]
            .as_str()
            .or_else(|| parts.uri.path().split("/models/").nth(1)?.split(':').next())
            .ok_or(Diagnostic("missing_model"))?;
        let catalog = g
            .pinned
            .clone()
            .unwrap_or_else(|| s.registry.lock().unwrap().current.clone());
        let info = catalog
            .resolve(p, model)
            .filter(|m| g.allows(&m.id))
            .ok_or(Diagnostic("model_not_found"))?;
        let provider = match p {
            Provider::Openai => "openai",
            Provider::Anthropic => "anthropic",
            Provider::Gemini => "gemini",
        };
        let model = format!("{provider}/{}", info.id);
        let stream =
            value["stream"] == true || parts.uri.path().ends_with(":streamGenerateContent");
        let mut list = vec![];
        for k in ["messages", "contents", "input"] {
            if let Some(v) = value.get(k) {
                list = match v {
                    Value::Array(a) => a.clone(),
                    _ => vec![v.clone()],
                };
                break;
            }
        }
        let canonical = |messages: &[Value]| {
            json!([
                g.hints.route,
                value["system"],
                value["systemInstruction"],
                value["tools"],
                value["instructions"],
                value["previous_response_id"],
                value["previous_interaction_id"],
                messages
            ])
            .to_string()
        };
        let estimate = (canonical(&list).len() as u64).div_ceil(4);
        let mut prefix_units = 0;
        let mut prefix = None;
        if let Some(rule) = &policy.cache
            && list.len() >= rule.prefix_messages
        {
            let bytes = canonical(&list[..rule.prefix_messages]);
            prefix_units = (bytes.len() as u64).div_ceil(4);
            prefix = Some(Prefix {
                account: account.clone(),
                key: g.id,
                model: model.clone(),
                revision: catalog.revision,
                hash: format!("{:x}", Sha256::digest(bytes.as_bytes())),
            })
        }
        let hit = prefix.as_ref().is_some_and(|k| self.cache.contains_key(k));
        let work = match parts
            .headers
            .get("x-mock-work")
            .and_then(|v| v.to_str().ok())
        {
            Some("child") => Work::Child,
            Some("background") => Work::Background,
            Some(_) => return Err(Diagnostic("invalid_work")),
            None if g.hints.attempt > 1 => Work::Retry,
            None => Work::Request,
        };
        let generation = *self.generation.get(&account).unwrap_or(&0);
        let mut next = self.book.clone();
        let ticket = next.reserve(Request {
            account,
            model,
            stream,
            work,
            attempt: g.hints.attempt,
            estimate,
            prefix_units,
            hit,
        })?;
        self.commit(next)?;
        Ok(Some(Admission {
            ticket,
            prefix,
            generation,
        }))
    }
    fn settle(
        &mut self,
        a: Admission,
        outcome: Outcome,
        bytes: u64,
        fixture: Option<[u32; 2]>,
        now: u64,
    ) -> Result<()> {
        self.tick(now);
        let mut next = self.book.clone();
        let record = next.finish(a.ticket.id, outcome, bytes, fixture)?;
        self.commit(next)?;
        if record.write > 0
            && matches!(outcome, Outcome::Success | Outcome::LostAck)
            && let Some(prefix) = a.prefix
            && self.bindings.get(&prefix.key) == Some(&record.account)
            && self.generation.get(&record.account).copied().unwrap_or(0) == a.generation
            && let Some(c) = &self.book.policies[&record.account].cache
        {
            if self.cache.len() >= 512
                && let Some(key) = self
                    .cache
                    .iter()
                    .min_by_key(|(_, t)| *t)
                    .map(|(k, _)| k.clone())
            {
                self.cache.remove(&key);
            }
            self.cache
                .insert(prefix, self.book.time.saturating_add(c.ttl_ms));
        }
        Ok(())
    }
}
pub fn change(s: &State, bytes: &[u8]) -> Reply {
    let Ok(value) = mock_core::decode(bytes, Format::Json) else {
        return error(400, BAD.0);
    };
    let result = s.ledger.lock().unwrap().change(value, s);
    match result {
        Ok(v) => json_reply(200, v),
        Err(e) => error(
            match e.0 {
                "ledger_storage" => 503,
                "request_limit" | "budget_limit" | "stream_limit" | "token_limit" => 429,
                "pending_reservations"
                | "invalid_binding"
                | "reconciliation_required"
                | "stale_revision" => 409,
                _ => 400,
            },
            e.0,
        ),
    }
}
