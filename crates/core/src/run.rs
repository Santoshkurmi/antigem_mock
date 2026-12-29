use crate::{
    Action, Capability, Diagnostic, Event, Fault, Format, MAX_ACTIONS, MAX_OUTPUT, MAX_TEXT,
    MAX_VIRTUAL_MS, Outcome, Receipt, RequestId, Result, RunId, Script, Version, parse,
};
use std::ops::ControlFlow;

pub trait Clock {
    fn now_ms(&self) -> u64;
    fn advance(&mut self, ms: u64) -> Result<()>;
}

#[derive(Default)]
pub struct VirtualClock(u64);
impl Clock for VirtualClock {
    fn now_ms(&self) -> u64 {
        self.0
    }
    fn advance(&mut self, ms: u64) -> Result<()> {
        self.0 = self.0.checked_add(ms).ok_or(Diagnostic("clock_overflow"))?;
        Ok(())
    }
}
pub trait Identity {
    fn run(&self) -> &RunId;
    fn request(&self) -> &RequestId;
}
impl Identity for Script {
    fn run(&self) -> &RunId {
        &self.run
    }
    fn request(&self) -> &RequestId {
        &self.request.id
    }
}

pub trait Sink {
    /// Break refuses this event and cancels the producer before the next action.
    fn send(&mut self, event: &Event) -> Result<ControlFlow<()>>;
}

pub const SUPPORTED: &[Capability] = &[Capability::Text, Capability::Delay, Capability::Fault];

/// Only constructible through validation. Replacing an active plan is atomic.
#[derive(Debug)]
pub struct Plan(Script);

impl Plan {
    pub fn from_bytes(bytes: &[u8], format: Format) -> Result<Self> {
        Self::compile(parse(bytes, format)?, SUPPORTED)
    }
    pub fn compile(script: Script, supported: &[Capability]) -> Result<Self> {
        if script
            .requires
            .iter()
            .any(|c| !supported.contains(c) || !SUPPORTED.contains(c))
        {
            return Err(Diagnostic("unsupported_capability"));
        }
        for (i, cap) in script.requires.iter().enumerate() {
            if script.requires[..i].contains(cap) {
                return Err(Diagnostic("duplicate_capability"));
            }
        }
        if script.request.model.is_empty()
            || script.request.model.len() > 256
            || script.request.input.len() > MAX_TEXT
        {
            return Err(Diagnostic("invalid_request"));
        }
        let count = script.actions.len();
        if count == 0 || count > MAX_ACTIONS {
            return Err(Diagnostic("action_limit"));
        }
        let (mut duration, mut output) = (0u64, 0usize);
        for (index, action) in script.actions.iter().enumerate() {
            let terminal = matches!(action, Action::Finish {} | Action::Fail { .. });
            if terminal != (index + 1 == count) {
                return Err(Diagnostic("invalid_terminal"));
            }
            let cap = match action {
                Action::Text { value } => {
                    if value.len() > MAX_TEXT {
                        return Err(Diagnostic("scalar_limit"));
                    }
                    output += value.len();
                    if output > MAX_OUTPUT {
                        return Err(Diagnostic("output_limit"));
                    }
                    Capability::Text
                }
                Action::Wait { ms } => {
                    duration = duration
                        .checked_add(*ms)
                        .filter(|d| *d <= MAX_VIRTUAL_MS)
                        .ok_or(Diagnostic("duration_limit"))?;
                    Capability::Delay
                }
                Action::Fail { .. } => Capability::Fault,
                Action::Finish {} => continue,
            };
            if !script.requires.contains(&cap) {
                return Err(Diagnostic("undeclared_capability"));
            }
        }
        Ok(Self(script))
    }

    pub fn replace(&mut self, input: &[u8], format: Format) -> Result<()> {
        *self = Self::from_bytes(input, format)?;
        Ok(())
    }

    pub fn script(&self) -> &Script {
        &self.0
    }

    pub fn execute(&self, clock: &mut impl Clock, sink: &mut impl Sink) -> Result<Receipt> {
        let s = &self.0;
        let mut receipt = Receipt {
            schema: Version::V1,
            run: s.run().clone(),
            request: s.request().clone(),
            outcome: Outcome::Canceled,
            accepted_events: 0,
            virtual_ms: clock.now_ms(),
        };
        for action in &s.actions {
            if let Action::Wait { ms } = action {
                clock.advance(*ms)?
            }
            receipt.virtual_ms = clock.now_ms();
            let e = Event {
                schema: Version::V1,
                run: receipt.run.clone(),
                request: receipt.request.clone(),
                sequence: receipt.accepted_events,
                virtual_ms: receipt.virtual_ms,
                action: action.clone(),
            };
            if sink.send(&e)?.is_break() {
                return Ok(receipt);
            }
            receipt.accepted_events += 1;
            match action {
                Action::Finish {} => receipt.outcome = Outcome::Completed,
                Action::Fail {
                    fault: Fault::Interrupted,
                } => receipt.outcome = Outcome::Interrupted,
                Action::Fail { .. } => receipt.outcome = Outcome::Failed,
                _ => {}
            }
        }
        Ok(receipt)
    }
}
