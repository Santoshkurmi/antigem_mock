//! Deterministic scheduling in milliseconds. Protocol renderers label events.
//! No runtime, wall clock, data buffers or socket access in this module.
use crate::{Clock, Diagnostic, Result, VirtualClock};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Start,
    Text,
    Thought,
    Arguments,
    Usage,
    Stop,
    End,
    Other,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Duplicate,
    Drop,
    Swap,
    Unknown,
    Malformed,
    InvalidJson,
    AbortAfter,
    CutBytes,
    PartialArguments,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Injection {
    pub at: Kind,
    #[serde(default = "one")]
    pub occurrence: u16,
    pub effect: Fault,
    pub bytes: Option<usize>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pause {
    pub before: Kind,
    #[serde(default = "one")]
    pub occurrence: u16,
    pub ms: u32,
}
fn one() -> u16 {
    1
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Schedule {
    pub headers_ms: u32,
    pub first_text_ms: u32,
    pub interval_ms: u32,
    pub burst: u16,
    pub jitter_ms: u32,
    pub seed: u64,
    pub heartbeat_ms: u32,
    pub usage_ms: u32,
    pub close_ms: u32,
    pub pauses: Vec<Pause>,
    pub slice_bytes: usize,
    pub split_utf8: bool,
    pub before_headers_close: bool,
    pub fault: Option<Injection>,
}
impl Default for Schedule {
    fn default() -> Self {
        Self {
            headers_ms: 0,
            first_text_ms: 0,
            interval_ms: 20,
            burst: 1,
            jitter_ms: 0,
            seed: 1,
            heartbeat_ms: 0,
            usage_ms: 0,
            close_ms: 0,
            pauses: vec![],
            slice_bytes: 16384,
            split_utf8: true,
            before_headers_close: false,
            fault: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Send {
    Record(usize),
    Heartbeat,
    InvalidJson,
    Unknown,
    Malformed,
    Cut(usize, usize),
    Abort,
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    pub at_ms: u64,
    pub action: Send,
}

impl Schedule {
    pub fn validate(&self) -> Result<()> {
        let invalid = Diagnostic("invalid_schedule");
        if !(1..=65536).contains(&self.slice_bytes)
            || !(1..=512).contains(&self.burst)
            || self.jitter_ms > 10000
            || self.pauses.len() > 64
            || self
                .pauses
                .iter()
                .any(|p| p.occurrence == 0 || p.ms > 45000)
            || (self.heartbeat_ms != 0 && self.heartbeat_ms < 10)
            || [
                self.interval_ms,
                self.headers_ms,
                self.first_text_ms,
                self.usage_ms,
                self.close_ms,
                self.heartbeat_ms,
            ]
            .iter()
            .any(|v| *v > 45000)
        {
            return Err(invalid);
        }
        if let Some(f) = self.fault
            && (f.occurrence == 0
                || (f.effect == Fault::CutBytes) != f.bytes.is_some()
                || f.bytes == Some(0)
                || (f.effect == Fault::PartialArguments && f.at != Kind::Arguments)
                || self.before_headers_close)
        {
            return Err(invalid);
        }
        Ok(())
    }

    /// Pure plan with absolute offsets relative to response headers. Jitter
    /// is an indexed, non-cryptographic pattern independent of other streams.
    pub fn compile(&self, kinds: &[Kind], sse: bool) -> Result<Vec<Tick>> {
        self.validate()?;
        if kinds.is_empty() || kinds.len() > 2048 {
            return Err(Diagnostic("event_limit"));
        }
        if !sse && self.heartbeat_ms != 0 {
            return Err(Diagnostic("heartbeat_requires_sse"));
        }
        let find = |kind: Kind, occ: u16| {
            kinds
                .iter()
                .enumerate()
                .filter(|(_, k)| **k == kind)
                .nth(usize::from(occ) - 1)
                .map(|p| p.0)
                .ok_or(Diagnostic("missing_boundary"))
        };
        let mut extra = vec![0u64; kinds.len()];
        for p in &self.pauses {
            extra[find(p.before, p.occurrence)?] += u64::from(p.ms);
        }
        let mut order = (0..kinds.len()).map(Send::Record).collect::<Vec<_>>();
        if let Some(f) = self.fault {
            let i = find(f.at, f.occurrence)?;
            match f.effect {
                Fault::Drop => {
                    order.remove(i);
                }
                Fault::Swap if i + 1 < order.len() => order.swap(i, i + 1),
                Fault::Swap => return Err(Diagnostic("missing_boundary")),
                Fault::Duplicate => order.insert(i, Send::Record(i)),
                Fault::Unknown => order[i] = Send::Unknown,
                Fault::Malformed => order[i] = Send::Malformed,
                Fault::InvalidJson => order[i] = Send::InvalidJson,
                Fault::AbortAfter | Fault::CutBytes | Fault::PartialArguments => {
                    if matches!(f.effect, Fault::CutBytes | Fault::PartialArguments) {
                        order[i] = Send::Cut(i, f.bytes.unwrap_or_default())
                    }
                    order.truncate(i + 1);
                    order.push(Send::Abort)
                }
            }
        }
        let mut timeline = vec![];
        let mut clock = VirtualClock::default();
        let mut first = true;
        order.push(Send::Close);
        for (index, action) in order.into_iter().enumerate() {
            let mut wait = if action == Send::Close {
                u64::from(self.close_ms)
            } else if index.is_multiple_of(usize::from(self.burst)) && index > 0 {
                let v = self
                    .seed
                    .wrapping_add(index as u64)
                    .wrapping_mul(6364136223846793005)
                    .rotate_right(13);
                u64::from(self.interval_ms) + v % (u64::from(self.jitter_ms) + 1)
            } else {
                0
            };
            if let Send::Record(i) | Send::Cut(i, _) = action {
                wait += extra[i];
                if first && kinds[i] == Kind::Text {
                    wait = wait.max(u64::from(self.first_text_ms).saturating_sub(clock.now_ms()));
                    first = false;
                }
                if kinds[i] == Kind::Usage {
                    wait += u64::from(self.usage_ms)
                }
            }
            if clock.now_ms() + wait + u64::from(self.headers_ms) > 55000 {
                return Err(Diagnostic("schedule_limit"));
            }
            let period = u64::from(self.heartbeat_ms);
            while period > 0 && wait > period && action != Send::Close {
                clock.advance(period)?;
                timeline.push(Tick {
                    at_ms: clock.now_ms(),
                    action: Send::Heartbeat,
                });
                wait -= period;
            }
            clock.advance(wait)?;
            timeline.push(Tick {
                at_ms: clock.now_ms(),
                action,
            });
            if timeline.len() > 8192 {
                return Err(Diagnostic("event_limit"));
            }
            if action == Send::Abort {
                break;
            }
        }
        Ok(timeline)
    }
}
