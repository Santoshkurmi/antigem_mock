//! A bounded virtual-time scheduler for reviewed synthetic runs.
//! There is deliberately no callback capable of executing recorded effects.
mod replay;
use crate::{Diagnostic, Result, session::name};
pub use replay::{ARCHIVE_LIMIT, Archive, Diff, compare, fork};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const HORIZON: u64 = 365 * 24 * 60 * 60 * 1000;
const INVALID: Diagnostic = Diagnostic("invalid_timeline");

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Expiry,
    Deadline,
    Timer,
    Arrival,
    Retry,
    Completion,
    Lost,
    Manual,
    Fault,
    Effect,
    Output,
}

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub actor: String,
    pub kind: Kind,
    #[serde(default)]
    pub at_ms: u64,
    #[serde(default)]
    pub after_ms: u64,
    #[serde(default)]
    pub depends: Vec<String>,
    pub barrier: Option<String>,
    pub rule: Option<String>,
    pub state_revision: Option<u64>,
    #[serde(default)]
    pub draw: Value,
    pub intervention: Option<String>,
    pub fault: Option<String>,
    pub artifact: Option<String>,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub output: Value,
    /// Opaque UTF-8 data, including SSE framing. Otherwise serialize output as JSON.
    pub bytes: Option<String>,
    /// Prefix accepted by the application-facing sink. Zero means buffered only.
    pub committed: Option<usize>,
}
impl Event {
    fn payload(&self) -> Vec<u8> {
        if let Some(b) = &self.bytes {
            b.as_bytes().to_vec()
        } else if self.output.is_null() {
            vec![]
        } else {
            self.output.to_string().into_bytes()
        }
    }
    fn priority(&self) -> u8 {
        match self.kind {
            Kind::Expiry => 0,
            Kind::Deadline => 1,
            _ => 2,
        }
    }
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case", tag = "op", deny_unknown_fields)]
pub enum Command {
    Pause,
    Step,
    Advance { ms: u64 },
    Until { event: String },
    Idle,
}

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub revision: u64,
    pub data: String,
}

#[derive(Deserialize, Serialize, PartialEq, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema: String,
    pub id: String,
    pub profile: String,
    pub profile_revision: u64,
    pub scenario_revision: u64,
    pub seed: u64,
    pub step_limit: usize,
    #[serde(default)]
    pub barriers: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub artifacts: BTreeMap<String, Artifact>,
    #[serde(default)]
    pub volatile: Vec<String>,
    pub events: Vec<Event>,
    #[serde(default)]
    pub commands: Vec<Command>,
}
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub id: String,
    pub at_ms: u64,
    pub causes: Vec<String>,
    pub buffered: usize,
    pub committed: usize,
    pub sha256: String,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub now_ms: u64,
    pub steps: usize,
    pub pending: usize,
    pub paused: bool,
}
pub struct Timeline {
    pub(crate) plan: Recipe,
    edges: Vec<Vec<String>>,
    slots: BTreeMap<String, usize>,
    done: BTreeMap<String, u64>,
    lost: BTreeSet<String>,
    frames: Vec<Frame>,
    now: u64,
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Timeline {
    pub fn new(plan: Recipe) -> Result<Self> {
        if plan.schema != "antigem.timeline/v1" {
            return Err(Diagnostic("timeline_version"));
        }
        if !name(&plan.id)
            || !name(&plan.profile)
            || plan.profile_revision == 0
            || plan.scenario_revision == 0
            || !(1..=512).contains(&plan.events.len())
            || !(1..=512).contains(&plan.step_limit)
            || plan.commands.len() > 1024
            || plan.barriers.len() > 64
            || plan.artifacts.len() > 64
            || plan
                .artifacts
                .iter()
                .any(|(k, a)| !name(k) || a.revision == 0)
            || plan.volatile.len() > 32
            || plan.volatile.iter().any(|p| {
                p.len() > 256
                    || !(p.starts_with("/input/") || p.starts_with("/output/"))
                    || p.split('/').skip(1).any(|s| !name(s))
            })
            || plan.volatile.iter().collect::<BTreeSet<_>>().len() != plan.volatile.len()
        {
            return Err(INVALID);
        }
        let mut slots = BTreeMap::new();
        let mut actors = BTreeMap::new();
        let mut edges = vec![];
        for (i, e) in plan.events.iter().enumerate() {
            if !name(&e.id)
                || !name(&e.actor)
                || slots.insert(e.id.clone(), i).is_some()
                || e.at_ms > HORIZON
                || e.after_ms > HORIZON
                || e.depends.len() > 64
                || e.rule
                    .iter()
                    .chain(e.intervention.iter())
                    .chain(e.fault.iter())
                    .any(|s| !name(s))
                || e.committed.is_some_and(|n| n > e.payload().len())
                || e.kind == Kind::Effect && e.state_revision.is_none()
            {
                return Err(INVALID);
            }
            if e.artifact
                .as_ref()
                .is_some_and(|a| !plan.artifacts.contains_key(a))
            {
                return Err(Diagnostic("missing_artifact"));
            }
            let mut required = e.depends.clone();
            if let Some(barrier) = &e.barrier {
                let members = plan
                    .barriers
                    .get(barrier)
                    .ok_or(Diagnostic("missing_barrier"))?;
                if members.is_empty() || members.len() > 64 {
                    return Err(INVALID);
                }
                required.extend_from_slice(members)
            }
            if let Some(prev) = actors.insert(e.actor.clone(), e.id.clone()) {
                required.push(prev)
            }
            required.sort();
            required.dedup();
            edges.push(required)
        }
        for (label, members) in &plan.barriers {
            if !name(label)
                || members.is_empty()
                || members.len() > 64
                || members.iter().collect::<BTreeSet<_>>().len() != members.len()
            {
                return Err(INVALID);
            }
            if members.iter().any(|m| !slots.contains_key(m)) {
                return Err(Diagnostic("lost_participant"));
            }
        }
        if edges.iter().flatten().any(|id| !slots.contains_key(id)) {
            return Err(Diagnostic("unknown_dependency"));
        }
        Ok(Self {
            plan,
            slots,
            edges,
            done: BTreeMap::new(),
            lost: BTreeSet::new(),
            frames: vec![],
            now: 0,
        })
    }
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }
    pub fn event(&self, id: &str) -> Option<&Event> {
        self.slots.get(id).map(|i| &self.plan.events[*i])
    }
    pub fn status(&self) -> Snapshot {
        Snapshot {
            now_ms: self.now,
            steps: self.done.len(),
            pending: self.slots.len() - self.done.len(),
            paused: true,
        }
    }
    fn next(&self) -> Result<Option<(u64, usize)>> {
        if self.done.len() == self.slots.len() {
            return Ok(None);
        }
        let mut best = None;
        for (i, e) in self.plan.events.iter().enumerate() {
            if self.done.contains_key(&e.id) {
                continue;
            }
            if self.lost.contains(&e.actor) {
                return Err(Diagnostic("lost_participant"));
            }
            let deps = &self.edges[i];
            if !deps.iter().all(|d| self.done.contains_key(d)) {
                continue;
            }
            if deps
                .iter()
                .any(|d| self.plan.events[self.slots[d]].kind == Kind::Lost)
            {
                return Err(Diagnostic("lost_participant"));
            }
            let base = deps.iter().map(|d| self.done[d]).max().unwrap_or(0);
            let due = (base + e.after_ms).max(e.at_ms).max(self.now);
            if due > HORIZON {
                return Err(Diagnostic("time_limit"));
            }
            let candidate = (due, e.priority(), i);
            if best.is_none_or(|v| candidate < v) {
                best = Some(candidate)
            }
        }
        best.map(|(time, _, slot)| Some((time, slot)))
            .ok_or(Diagnostic("stalled_wait"))
    }

    fn apply_next(&mut self, through: u64) -> Result<bool> {
        let Some((time, i)) = self.next()? else {
            return Ok(false);
        };
        if time > through {
            return Ok(false);
        }
        if self.frames.len() == self.plan.step_limit {
            return Err(Diagnostic("step_limit"));
        }
        let e = &self.plan.events[i];
        let data = e.payload();
        let committed = e.committed.unwrap_or(data.len());
        self.frames.push(Frame {
            id: e.id.clone(),
            at_ms: time,
            causes: self.edges[i].clone(),
            buffered: data.len(),
            committed,
            sha256: digest(&data[..committed]),
        });
        self.now = time;
        self.done.insert(e.id.clone(), time);
        if e.kind == Kind::Lost {
            self.lost.insert(e.actor.clone());
        }
        Ok(true)
    }
    /// Each instruction stops at its boundary. No host time or network is consulted.
    pub fn command(&mut self, action: &Command) -> Result<Snapshot> {
        match action {
            Command::Pause => {}
            Command::Step => {
                if !self.apply_next(HORIZON)? {
                    return Err(Diagnostic("clock_idle"));
                }
            }
            Command::Advance { ms } => {
                let to = self
                    .now
                    .checked_add(*ms)
                    .filter(|t| *t <= HORIZON)
                    .ok_or(Diagnostic("time_limit"))?;
                while self.apply_next(to)? {}
                self.now = to;
            }
            Command::Idle => while self.apply_next(HORIZON)? {},
            Command::Until { event } => {
                if !self.slots.contains_key(event) {
                    return Err(Diagnostic("unknown_event"));
                }
                while !self.done.contains_key(event) {
                    self.apply_next(HORIZON)?;
                }
            }
        };
        Ok(self.status())
    }
    fn run(&mut self) -> Result<()> {
        if self.plan.commands.is_empty() {
            self.command(&Command::Idle)?;
        }
        for c in self.plan.commands.clone() {
            self.command(&c)?;
        }
        Ok(())
    }
    pub fn diagnostics(&self) -> Value {
        serde_json::json!({"schema":"antigem.diagnostics/v1","clock":self.status(),
           "events":self.frames.iter().map(|f| {
              let e=&self.plan.events[self.slots[&f.id]];
              serde_json::json!({"id":f.id,"actor":e.actor,"kind":e.kind,"at_ms":f.at_ms,"buffered":f.buffered,"committed":f.committed})
           }).collect::<Vec<_>>()})
    }
}
