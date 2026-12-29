//! A virtual ledger. Every number is a count of integer fixture units.
//! No currency rates, customer identities, bearer tokens or raw prompts.
use crate::{Diagnostic, Result, session::name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

const BAD: Diagnostic = Diagnostic("invalid_account_policy");
const OVER: Diagnostic = Diagnostic("billing_overflow");
const ABSENT: Diagnostic = Diagnostic("unpriced_model");
const BILLION: u64 = 1_000_000_000;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub window_ms: u64,
    pub requests: Option<u64>,
    pub tokens: Option<u64>,
    pub streams: Option<u64>,
    pub budget: Option<u64>,
    pub refill: Option<Refill>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Refill {
    pub every_ms: u64,
    pub credits: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cache {
    pub prefix_messages: usize,
    pub ttl_ms: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub input: u64,
    pub output: u64,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Usage {
    Fixed {
        input: u64,
        output: u64,
        reserve_output: Option<u64>,
    },
    WireV1 {
        reserve_output: u64,
    },
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Charge {
    #[default]
    None,
    Input,
    Partial,
    Full,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub limits: Limits,
    pub group: Option<String>,
    pub usage: Usage,
    pub prices: BTreeMap<String, Price>,
    pub cache: Option<Cache>,
    #[serde(default)]
    pub on_failure: Charge,
    #[serde(default)]
    pub on_cancel: Charge,
}
impl Policy {
    pub fn validate(&self) -> Result<()> {
        self.limits.validate()?;
        let bad = match self.usage {
            Usage::Fixed {
                input,
                output,
                reserve_output,
            } => input > BILLION || !(output..=BILLION).contains(&reserve_output.unwrap_or(output)),
            Usage::WireV1 { reserve_output } => !(1..=BILLION).contains(&reserve_output),
        };
        if bad
            || self.group.as_ref().is_some_and(|v| !name(v))
            || self.cache.as_ref().is_some_and(|c| {
                !(1..=256).contains(&c.prefix_messages) || !(1..=86_400_000).contains(&c.ttl_ms)
            })
            || self.prices.len() > 128
            || self.prices.iter().any(|(k, p)| {
                k.is_empty()
                    || k.len() > 200
                    || !k
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
                    || [Some(p.input), Some(p.output), p.cache_read, p.cache_write]
                        .into_iter()
                        .flatten()
                        .any(|n| n > BILLION)
            })
        {
            return Err(BAD);
        }
        Ok(())
    }
}
impl Limits {
    fn validate(&self) -> Result<()> {
        if !(1..=86_400_000).contains(&self.window_ms)
            || self.refill.as_ref().is_some_and(|r| {
                self.budget.is_none() || r.credits == 0 || !(1..=86_400_000).contains(&r.every_ms)
            })
        {
            return Err(BAD);
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Wallet {
    pub limits: Limits,
    pub balance: Option<u64>,
    pub held: u64,
    pub spent: u64,
    pub outstanding: u64,
    pub open_streams: u64,
    pub window_start: u64,
    pub requests: u64,
    pub tokens: u64,
    pub last_refill: u64,
}
impl Wallet {
    pub fn new(limits: Limits, now: u64) -> Result<Self> {
        limits.validate()?;
        Ok(Self {
            balance: limits.budget,
            limits,
            held: 0,
            spent: 0,
            outstanding: 0,
            open_streams: 0,
            window_start: now,
            requests: 0,
            tokens: 0,
            last_refill: now,
        })
    }
    pub fn advance(&mut self, now: u64) {
        let since = now.saturating_sub(self.window_start);
        if since >= self.limits.window_ms {
            self.requests = 0;
            self.tokens = 0;
            self.window_start = now - since % self.limits.window_ms;
        }
        if let (Some(r), Some(total), Some(left)) =
            (&self.limits.refill, self.limits.budget, &mut self.balance)
        {
            let ticks = now.saturating_sub(self.last_refill) / r.every_ms;
            self.last_refill += ticks * r.every_ms;
            *left = total.min(left.saturating_add(ticks.saturating_mul(r.credits)));
        }
    }
    fn take(&mut self, time: u64, tokens: u64, amount: u64, stream: bool) -> Result<u64> {
        self.advance(time);
        if self.limits.requests.is_some_and(|n| self.requests >= n) {
            return Err(Diagnostic("request_limit"));
        }
        if self
            .limits
            .tokens
            .is_some_and(|n| tokens > n.saturating_sub(self.tokens))
        {
            return Err(Diagnostic("token_limit"));
        }
        if stream && self.limits.streams.is_some_and(|n| self.open_streams >= n) {
            return Err(Diagnostic("stream_limit"));
        }
        if self
            .balance
            .is_some_and(|n| amount > n.saturating_sub(self.held))
        {
            return Err(Diagnostic("budget_limit"));
        }
        self.held = self.held.checked_add(amount).ok_or(OVER)?;
        self.spent.checked_add(self.held).ok_or(OVER)?;
        self.requests = self.requests.checked_add(1).ok_or(OVER)?;
        self.tokens = self.tokens.checked_add(tokens).ok_or(OVER)?;
        self.outstanding += 1;
        self.open_streams += u64::from(stream);
        Ok(self.window_start)
    }
    fn give_back(&mut self, t: &Ticket, window: u64, amount: u64, used: u64) -> Result<()> {
        self.held = self.held.checked_sub(t.reserved).ok_or(OVER)?;
        self.spent = self.spent.checked_add(amount).ok_or(OVER)?;
        self.outstanding = self.outstanding.checked_sub(1).ok_or(OVER)?;
        self.open_streams = self
            .open_streams
            .checked_sub(u64::from(t.request.stream))
            .ok_or(OVER)?;
        if let Some(left) = &mut self.balance {
            *left = left.checked_sub(amount).ok_or(OVER)?;
        }
        if self.window_start == window {
            self.tokens = self
                .tokens
                .checked_sub(t.input + t.max_output - used)
                .ok_or(OVER)?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Request {
    pub account: String,
    pub model: String,
    pub work: Work,
    pub attempt: u32,
    pub stream: bool,
    pub estimate: u64,
    pub prefix_units: u64,
    pub hit: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    #[default]
    Request,
    Retry,
    Child,
    Background,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Ticket {
    pub id: u64,
    pub request: Request,
    pub group: Option<String>,
    pub input: u64,
    pub max_output: u64,
    pub fixed_output: Option<u64>,
    pub cached: u64,
    pub writing: u64,
    pub reserved: u64,
    pub opened: u64,
    pub unknown: bool,
    price: Price,
    on_failure: Charge,
    on_cancel: Charge,
    window: u64,
    shared_window: u64,
}
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Failure,
    Canceled,
    Expired,
    LostAck,
    RecoveredCommit,
    RecoveredRelease,
    OutputLimit,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Transaction {
    pub id: u64,
    pub account: String,
    pub group: Option<String>,
    pub model: String,
    pub work: Work,
    pub attempt: u32,
    pub outcome: Outcome,
    pub charge: Charge,
    pub input: u64,
    pub output: u64,
    pub read: u64,
    pub write: u64,
    pub body_bytes: u64,
    pub reserved: u64,
    pub cost: u64,
    pub released: u64,
    pub started_ms: u64,
    pub settled_ms: u64,
    pub fixture_usage: Option<[u32; 2]>,
}
impl Ticket {
    fn price(&self, input: u64, output: u64) -> Result<u64> {
        let mut n = output.checked_mul(self.price.output).ok_or(OVER)?;
        if input > 0 {
            for (units, rate) in [
                (input - self.cached - self.writing, Some(self.price.input)),
                (self.cached, self.price.cache_read),
                (self.writing, self.price.cache_write),
            ] {
                if units > 0 {
                    n = n
                        .checked_add(units.checked_mul(rate.ok_or(ABSENT)?).ok_or(OVER)?)
                        .ok_or(OVER)?
                }
            }
        }
        Ok(n)
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Book {
    pub revision: u64,
    pub time: u64,
    pub seq: u64,
    pub accounts: BTreeMap<String, Wallet>,
    pub policies: BTreeMap<String, Policy>,
    pub groups: BTreeMap<String, Wallet>,
    pub pending: BTreeMap<u64, Ticket>,
    pub transactions: VecDeque<Transaction>,
    pub evicted: u64,
}
impl Book {
    pub fn add_group(&mut self, id: &str, limits: Limits) -> Result<()> {
        if !name(id) || self.groups.contains_key(id) || self.groups.len() >= 64 {
            return Err(BAD);
        }
        self.groups
            .insert(id.into(), Wallet::new(limits, self.time)?);
        Ok(())
    }
    pub fn add(&mut self, id: &str, policy: Policy) -> Result<()> {
        policy.validate()?;
        if !name(id)
            || self.accounts.contains_key(id)
            || self.accounts.len() >= 128
            || policy
                .group
                .as_ref()
                .is_some_and(|g| !self.groups.contains_key(g))
        {
            return Err(BAD);
        }
        self.accounts
            .insert(id.into(), Wallet::new(policy.limits.clone(), self.time)?);
        self.policies.insert(id.into(), policy);
        Ok(())
    }
    pub fn update(&mut self, id: &str, policy: Policy) -> Result<()> {
        policy.validate()?;
        if policy
            .group
            .as_ref()
            .is_some_and(|g| !self.groups.contains_key(g))
        {
            return Err(BAD);
        }
        let w = self.accounts.get_mut(id).ok_or(BAD)?;
        if w.outstanding != 0 {
            return Err(Diagnostic("pending_reservations"));
        }
        let used = match (w.limits.budget, w.balance) {
            (Some(cap), Some(left)) => cap.saturating_sub(left),
            _ => w.spent,
        };
        w.balance = policy.limits.budget.map(|n| n.saturating_sub(used));
        w.limits = policy.limits.clone();
        w.last_refill = self.time;
        self.policies.insert(id.into(), policy);
        Ok(())
    }
    pub fn reset(&mut self, id: &str) -> Result<()> {
        let original = self.accounts.get_mut(id).ok_or(BAD)?;
        if original.outstanding != 0 {
            return Err(Diagnostic("pending_reservations"));
        }
        *original = Wallet::new(original.limits.clone(), self.time)?;
        self.transactions.retain(|t| t.account != id);
        Ok(())
    }
    pub fn advance(&mut self, now: u64) {
        self.time = self.time.max(now);
        for w in self.accounts.values_mut().chain(self.groups.values_mut()) {
            w.advance(self.time)
        }
    }
    /// Admission is atomic across the individual and shared limits.
    pub fn reserve(&mut self, r: Request) -> Result<Ticket> {
        if self.pending.len() >= 256 || r.estimate > BILLION {
            return Err(Diagnostic("reservation_limit"));
        }
        let p = self.policies.get(&r.account).ok_or(BAD)?;
        let price = p.prices.get(&r.model).cloned().ok_or(ABSENT)?;
        let (input, max_output, fixed_output) = match p.usage {
            Usage::Fixed {
                input,
                output,
                reserve_output,
            } => (input, reserve_output.unwrap_or(output), Some(output)),
            Usage::WireV1 { reserve_output } => (r.estimate, reserve_output, None),
        };
        let reusable = if p.cache.is_some() {
            input.min(r.prefix_units)
        } else {
            0
        };
        let (cached, writing) = if r.hit { (reusable, 0) } else { (0, reusable) };
        let id = self.seq.checked_add(1).ok_or(OVER)?;
        let mut ticket = Ticket {
            id,
            price,
            input,
            max_output,
            fixed_output,
            cached,
            writing,
            reserved: 0,
            request: r,
            group: p.group.clone(),
            on_failure: p.on_failure,
            on_cancel: p.on_cancel,
            opened: self.time,
            unknown: false,
            window: 0,
            shared_window: 0,
        };
        let cost = ticket.price(input, max_output)?;
        ticket.reserved = cost;
        let mut account = self
            .accounts
            .get(&ticket.request.account)
            .ok_or(BAD)?
            .clone();
        let take =
            |w: &mut Wallet| w.take(self.time, input + max_output, cost, ticket.request.stream);
        ticket.window = take(&mut account)?;
        if let Some(group) = &ticket.group {
            let mut shared = self.groups.get(group).ok_or(BAD)?.clone();
            ticket.shared_window = take(&mut shared)?;
            self.groups.insert(group.clone(), shared);
        }
        self.accounts
            .insert(ticket.request.account.clone(), account);
        self.seq = id;
        self.pending.insert(id, ticket.clone());
        Ok(ticket)
    }
    pub fn finish(
        &mut self,
        id: u64,
        outcome: Outcome,
        bytes: u64,
        fixture: Option<[u32; 2]>,
    ) -> Result<Transaction> {
        let t = self
            .pending
            .get(&id)
            .ok_or(Diagnostic("unknown_reservation"))?;
        if t.unknown
            != matches!(
                outcome,
                Outcome::RecoveredCommit | Outcome::RecoveredRelease
            )
        {
            return Err(Diagnostic("reconciliation_required"));
        }
        let mode = match outcome {
            Outcome::Success | Outcome::LostAck | Outcome::RecoveredCommit => Charge::Full,
            Outcome::Failure => t.on_failure,
            Outcome::RecoveredRelease => Charge::None,
            _ => t.on_cancel,
        };
        let actual = bytes.div_ceil(4).min(t.max_output);
        let (input, output) = match mode {
            Charge::None => (0, 0),
            Charge::Input => (t.input, 0),
            Charge::Partial => (t.input, actual.min(t.fixed_output.unwrap_or(t.max_output))),
            Charge::Full => (
                t.input,
                t.fixed_output.unwrap_or(
                    if matches!(outcome, Outcome::Success | Outcome::LostAck) {
                        actual
                    } else {
                        t.max_output
                    },
                ),
            ),
        };
        let cost = t.price(input, output)?;
        let mut account = self.accounts.get(&t.request.account).ok_or(BAD)?.clone();
        account.give_back(t, t.window, cost, input + output)?;
        if let Some(group) = &t.group {
            let mut shared = self.groups.get(group).ok_or(BAD)?.clone();
            shared.give_back(t, t.shared_window, cost, input + output)?;
            self.groups.insert(group.clone(), shared);
        }
        self.accounts.insert(t.request.account.clone(), account);
        let tx = Transaction {
            id,
            account: t.request.account.clone(),
            model: t.request.model.clone(),
            group: t.group.clone(),
            work: t.request.work,
            attempt: t.request.attempt,
            outcome,
            charge: mode,
            input,
            output,
            read: if input == 0 { 0 } else { t.cached },
            write: if input == 0 { 0 } else { t.writing },
            body_bytes: bytes,
            reserved: t.reserved,
            cost,
            released: t.reserved - cost,
            started_ms: t.opened,
            settled_ms: self.time,
            fixture_usage: fixture,
        };
        self.pending.remove(&id);
        if self.transactions.len() >= 256 {
            self.transactions.pop_front();
            self.evicted += 1
        }
        self.transactions.push_back(tx.clone());
        Ok(tx)
    }
}
