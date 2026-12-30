//! Bounded repair fixture. All actors execute against synthetic data. The
//! transport authenticates callers, while this state machine owns permissions.
use crate::{Diagnostic, Result};
use Role::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const STALE: Diagnostic = Diagnostic("stale_actor");
const DENIED: Diagnostic = Diagnostic("team_permission");
const WAIT: Diagnostic = Diagnostic("team_barrier");
const BUDGET: Diagnostic = Diagnostic("team_budget");
const ORIGINAL: &str = "export const sum = (a,b) => a-b;\n";
const CONCURRENT: &str = "// public API\nexport const sum = (a,b) => a-b;\n";
const FIXED: &str = "// public API\nexport const sum = (a,b) => a+b;\n";
const ROLES: [Role; 5] = [Coordinator, Researcher, Coder, Reviewer, Tester];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Coordinator,
    Researcher,
    Coder,
    Reviewer,
    Tester,
}

impl Role {
    fn parent(self) -> Option<Self> {
        match self {
            Coordinator => None,
            Tester => Some(Reviewer),
            _ => Some(Coordinator),
        }
    }
    fn budget(self) -> u16 {
        match self {
            Coordinator | Reviewer => 20,
            Researcher => 15,
            Coder => 35,
            Tester => 10,
        }
    }
    fn tools(self) -> &'static [&'static str] {
        match self {
            Coordinator => &["delegate", "join", "publish", "probe"],
            Researcher => &["public_notes"],
            Coder => &["read_source", "propose"],
            Reviewer => &["review", "request_test"],
            Tester => &["simulated_check"],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Waiting,
    Running,
    Accepted,
    Failed,
    Canceled,
    Expired,
}

#[derive(Clone, Debug, Serialize)]
struct Task {
    parent: Option<Role>,
    root: Role,
    role: Role,
    model: &'static str,
    tools: &'static [&'static str],
    budget: u16,
    spent: u16,
    reserved: u16,
    depth: u8,
    generation: u32,
    snapshot: u8,
    deadline: u32,
    status: Status,
    history: Vec<Value>,
}

impl Task {
    fn record(&mut self, event: &'static str) {
        self.history
            .push(json!({"generation":self.generation,"event":event}));
    }
    fn finish(&mut self, status: Status, event: &'static str) {
        self.status = status;
        self.reserved = 0;
        self.record(event);
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    Dispatch { child: Role, ttl: u32 },
    Read {},
    Propose { base: u8 },
    Decline {},
    BeginCheck {},
    EndCheck {},
    Approve {},
    Return {},
    Join {},
    BeginWrite {},
    Write {},
    Probe {},
    Fail {},
    Cancel {},
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub actor: Role,
    pub generation: u32,
    pub command: Op,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    Step { step: Step },
    Bind { actor: Role, generation: u32 },
    Model { actor: Role, generation: u32 },
    Advance { ms: u32 },
    Recover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Effect {
    Idle,
    Pending,
    Unknown,
    Verified,
    Absent,
}

#[derive(Clone, Debug, Serialize)]
pub struct Team {
    tasks: BTreeMap<Role, Task>,
    capacity: u16,
    now: u32,
    source: &'static str,
    revision: u8,
    proposal: u8,
    read: u8,
    conflicts: u16,
    checking: bool,
    checks: Vec<bool>,
    approved: bool,
    joined: bool,
    effect: Effect,
    writes: u8,
    accepted: Vec<(Role, u32)>,
    canceled: u16,
}

impl Team {
    pub fn new(capacity: u16) -> Result<Self> {
        if !(30..=100).contains(&capacity) {
            return Err(BUDGET);
        }
        let tasks = ROLES
            .into_iter()
            .map(|role| {
                (
                    role,
                    Task {
                        parent: role.parent(),
                        root: Coordinator,
                        role,
                        model: "demo-a",
                        tools: role.tools(),
                        budget: role.budget(),
                        spent: 0,
                        reserved: 0,
                        depth: match role {
                            Coordinator => 0,
                            Tester => 2,
                            _ => 1,
                        },
                        generation: 0,
                        snapshot: 0,
                        deadline: 0,
                        status: Status::Waiting,
                        history: vec![],
                    },
                )
            })
            .collect();
        let mut team = Self {
            tasks,
            capacity,
            now: 0,
            source: ORIGINAL,
            revision: 1,
            proposal: 0,
            read: 0,
            conflicts: 0,
            checking: false,
            checks: vec![],
            approved: false,
            joined: false,
            effect: Effect::Idle,
            writes: 0,
            accepted: vec![],
            canceled: 0,
        };
        team.start(Coordinator, 60000)?;
        Ok(team)
    }
    fn task(&mut self, actor: Role) -> &mut Task {
        self.tasks.get_mut(&actor).expect("fixed roster")
    }
    fn active(&self) -> usize {
        self.tasks
            .values()
            .filter(|t| t.role != Coordinator && t.status == Status::Running)
            .count()
    }
    fn totals(&self) -> (u16, u16) {
        self.tasks
            .values()
            .fold((0, 0), |(s, r), t| (s + t.spent, r + t.reserved))
    }
    pub fn generation(&self, actor: Role) -> u32 {
        self.tasks[&actor].generation
    }
    pub fn live(&self, actor: Role, generation: u32) -> Result<()> {
        let task = &self.tasks[&actor];
        if task.status != Status::Running || task.generation != generation {
            return Err(STALE);
        }
        Ok(())
    }
    fn charge(&mut self, actor: Role, event: &'static str) -> Result<()> {
        let task = self.task(actor);
        task.reserved = task.reserved.checked_sub(1).ok_or(BUDGET)?;
        task.spent += 1;
        task.record(event);
        Ok(())
    }
    fn start(&mut self, actor: Role, ttl: u32) -> Result<()> {
        let task = &self.tasks[&actor];
        if !matches!(
            task.status,
            Status::Waiting | Status::Failed | Status::Expired
        ) {
            return Err(STALE);
        }
        if self.active() >= 3 {
            return Err(Diagnostic("team_slots"));
        }
        let deadline = self
            .now
            .checked_add(ttl)
            .filter(|d| ttl > 0 && *d <= 60000)
            .ok_or(Diagnostic("team_deadline"))?;
        if let Some(parent) = task.parent {
            let manager = &self.tasks[&parent];
            if manager.status != Status::Running
                || deadline > manager.deadline
                || manager.depth + 1 != task.depth
                || task.depth > 2
            {
                return Err(DENIED);
            }
        }
        // Protect the tester's separate ten units even before handoff.
        let (spent, reserved) = self.totals();
        let test = &self.tasks[&Tester];
        let held = if actor == Tester {
            0
        } else {
            test.budget - test.spent - test.reserved
        };
        let remaining = task.budget - task.spent;
        if remaining == 0 || spent + reserved + remaining + held > self.capacity {
            return Err(BUDGET);
        }
        let snapshot = self.revision;
        let task = self.task(actor);
        task.generation += 1;
        task.snapshot = snapshot;
        task.deadline = deadline;
        task.reserved = remaining;
        task.status = Status::Running;
        self.charge(actor, "dispatched")
    }
    fn notify_parent(&mut self, child: Role, event: &'static str) {
        if let Some(parent) = child.parent() {
            let generation = self.generation(parent);
            let child_generation = self.generation(child);
            self.task(parent)
                .history
                .push(json!({"generation":generation,"event":event,
                "child":child,"child_generation":child_generation}));
        }
    }
    fn stop(&mut self, actor: Role, status: Status) {
        for child in ROLES {
            if child.parent() == Some(actor) && self.tasks[&child].status == Status::Running {
                self.stop(child, status);
            }
        }
        if actor == Tester {
            self.checking = false
        }
        if actor == Coordinator && self.effect == Effect::Pending {
            self.effect = Effect::Unknown
        }
        if status == Status::Canceled {
            self.canceled += 1
        }
        self.notify_parent(actor, "child_stopped");
        self.task(actor).finish(
            status,
            match status {
                Status::Failed => "failed",
                Status::Expired => "deadline",
                _ => "canceled",
            },
        );
    }
    pub fn apply(&mut self, event: Event) -> Result<()> {
        let mut next = self.clone();
        next.transition(event)?;
        *self = next;
        Ok(())
    }
    fn transition(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Bind { actor, generation } => {
                self.live(actor, generation)?;
                self.task(actor).record("key_bound");
                Ok(())
            }
            Event::Model { actor, generation } => {
                self.live(actor, generation)?;
                if actor == Reviewer && self.tasks[&Tester].status == Status::Running {
                    return Err(WAIT);
                }
                self.charge(actor, "model_request")
            }
            Event::Recover => {
                if !self.running() {
                    return Err(STALE);
                }
                for task in self
                    .tasks
                    .values_mut()
                    .filter(|t| t.status == Status::Running)
                {
                    task.record("detached");
                    task.generation += 1;
                    task.record("resumed");
                }
                if self.effect == Effect::Pending {
                    self.effect = Effect::Unknown
                }
                Ok(())
            }
            Event::Advance { ms } => {
                self.now = self
                    .now
                    .checked_add(ms)
                    .filter(|v| ms > 0 && *v <= 60000)
                    .ok_or(Diagnostic("team_deadline"))?;
                for role in ROLES {
                    let t = &self.tasks[&role];
                    if t.status == Status::Running && t.deadline <= self.now {
                        self.stop(role, Status::Expired);
                    }
                }
                Ok(())
            }
            Event::Step { step } => self.step(step),
        }
    }
    fn step(
        &mut self,
        Step {
            actor,
            generation,
            command,
        }: Step,
    ) -> Result<()> {
        use Op::*;
        if matches!(command, Probe {})
            && actor == Coordinator
            && self.generation(actor) == generation
            && matches!(self.effect, Effect::Pending | Effect::Unknown)
        {
            // Independent readback remains available after a cancellation.
            if self.source == FIXED && self.revision == 3 && self.writes == 1 {
                self.effect = Effect::Verified;
                let task = self.task(actor);
                task.record("verified");
                if task.status == Status::Running {
                    task.finish(Status::Accepted, "published")
                }
            } else {
                self.effect = Effect::Absent;
                self.task(actor).record("absent");
            }
            return Ok(());
        }
        self.live(actor, generation)?;
        match (actor, command) {
            (_, Cancel {}) => self.stop(actor, Status::Canceled),
            (_, Fail {}) => self.stop(actor, Status::Failed),
            (_, Dispatch { child, ttl }) => {
                if child.parent() != Some(actor) {
                    return Err(DENIED);
                }
                if child == Tester && self.proposal != 2 {
                    return Err(WAIT);
                }
                self.start(child, ttl)?;
                self.charge(actor, "delegation_reserved")?;
                self.notify_parent(
                    child,
                    if child == Tester {
                        "handoff"
                    } else {
                        "manager_call"
                    },
                );
            }
            (Coder, Read {}) => {
                self.read = self.revision;
                self.task(actor).snapshot = self.read;
                self.charge(actor, "source_read")?;
            }
            (Coder, Propose { base }) => {
                if self.read != base || base == 0 {
                    return Err(WAIT);
                }
                if base != self.revision {
                    self.conflicts += 1;
                    self.charge(actor, "stale_proposal")?;
                } else {
                    if self.proposal >= base {
                        return Err(WAIT);
                    }
                    self.proposal = base;
                    self.charge(actor, "patch_proposed")?;
                }
            }
            (Reviewer, Decline {}) => {
                if self.proposal != 1 || self.revision != 1 {
                    return Err(WAIT);
                }
                self.charge(actor, "declined")?;
                // Scheduled external fixture edit invalidates the first base.
                self.source = CONCURRENT;
                self.revision = 2;
                self.task(Coder).record("reread_required");
            }
            (Tester, BeginCheck {}) => {
                if self.checking || self.checks.len() >= 2 {
                    return Err(WAIT);
                }
                self.checking = true;
                self.charge(actor, "simulated_check_started")?;
            }
            (Tester, EndCheck {}) => {
                if !self.checking {
                    return Err(WAIT);
                }
                self.checking = false;
                let passed = !self.checks.is_empty();
                self.checks.push(passed);
                self.charge(
                    actor,
                    if passed {
                        "simulated_pass"
                    } else {
                        "simulated_failure"
                    },
                )?;
            }
            (Reviewer, Approve {}) => {
                if self.approved
                    || self.tasks[&Coder].status != Status::Accepted
                    || self.tasks[&Tester].status != Status::Accepted
                    || self.tasks[&Researcher].status != Status::Accepted
                    || self.proposal != 2
                {
                    return Err(WAIT);
                }
                self.approved = true;
                self.charge(actor, "approved_revision_2")?;
            }
            (_, Return {}) => {
                let ready = match actor {
                    Researcher => self.proposal == 2,
                    Coder => self.proposal == 2 && self.read == 2,
                    Tester => self.checks == [false, true],
                    Reviewer => self.approved,
                    Coordinator => return Err(DENIED),
                };
                if !ready {
                    return Err(WAIT);
                }
                self.charge(actor, "result")?;
                self.accepted.push((actor, generation));
                self.notify_parent(
                    actor,
                    if actor == Tester {
                        "handoff_returned"
                    } else {
                        "manager_result"
                    },
                );
                self.task(actor).finish(Status::Accepted, "accepted");
            }
            (Coordinator, Join {}) => {
                if self.joined
                    || !self
                        .tasks
                        .values()
                        .all(|t| t.role == Coordinator || t.status == Status::Accepted)
                {
                    return Err(WAIT);
                }
                self.joined = true;
                self.charge(actor, "joined")?;
            }
            (Coordinator, BeginWrite {}) => {
                if !self.joined
                    || !matches!(self.effect, Effect::Idle | Effect::Absent)
                    || self.revision != 2
                {
                    return Err(WAIT);
                }
                self.charge(actor, "write_intent")?;
                self.effect = Effect::Pending;
            }
            (Coordinator, Write {}) => {
                if self.effect != Effect::Pending || self.revision != 2 || self.writes != 0 {
                    return Err(WAIT);
                }
                self.charge(actor, "write_delivery_unknown")?;
                self.source = FIXED;
                self.revision = 3;
                self.writes += 1;
                self.effect = Effect::Unknown;
            }
            _ => return Err(DENIED),
        }
        Ok(())
    }
    pub fn unresolved(&self) -> bool {
        matches!(self.effect, Effect::Pending | Effect::Unknown)
    }
    pub fn running(&self) -> bool {
        self.tasks[&Coordinator].status == Status::Running
    }
    pub fn context(&self, actor: Role) -> Value {
        let input = match actor {
            Coordinator => json!({"fixture":"repair","task":"Repair sum","results":self.accepted}),
            Researcher => json!({"public_notes":"Preserve public API and comments."}),
            Coder => {
                json!({"source":self.source,"revision":self.revision,"declined":self.revision>=2})
            }
            Reviewer => {
                json!({"policy":"Keep comments and require a passing check","proposal":self.patch(),"checks":self.checks})
            }
            Tester => json!({"postimage":self.patch(),"simulated":true}),
        };
        json!({"task":self.tasks[&actor],"input":input})
    }
    fn patch(&self) -> Option<&'static str> {
        match self.proposal {
            1 => Some("export const sum = (a,b) => a+b;\n"),
            2 => Some(FIXED),
            _ => None,
        }
    }
    pub fn view(&self) -> Value {
        let (spent, reserved) = self.totals();
        json!({"team":self,"active":self.active(),"spent":spent,"reserved":reserved,
            "artifacts":{"patch":self.patch(),"constraints":(self.tasks[&Researcher].status==Status::Accepted).then_some("preserve public API and comments")},
            "files":{"src/sum.ts":self.source,"tests/private.ts":"assert(sum(3,2) === 5);\n"}})
    }
    /// Choose the next ready edge from durable milestones, including after a
    /// restart. Failure and ambiguity require explicit operator intervention.
    pub fn next(&self, reverse: bool) -> Option<Step> {
        use Op::*;
        if !self.running() || self.effect == Effect::Unknown {
            return None;
        }
        let dispatch = |child| Dispatch {
            child,
            ttl: 5000.min(
                self.tasks[&child.parent().unwrap()]
                    .deadline
                    .saturating_sub(self.now),
            ),
        };
        let pending = |role| self.tasks[&role].status == Status::Running;
        let (actor, command) = if let Some(child) = [Researcher, Coder, Reviewer]
            .into_iter()
            .find(|r| self.tasks[r].status == Status::Waiting)
        {
            (Coordinator, dispatch(child))
        } else if self.read == 0 {
            (Coder, Read {})
        } else if self.proposal == 0 {
            (Coder, Propose { base: 1 })
        } else if self.revision == 1 {
            (Reviewer, Decline {})
        } else if self.read == 1 && self.conflicts == 0 {
            (Coder, Propose { base: 1 })
        } else if self.read == 1 {
            (Coder, Read {})
        } else if self.proposal == 1 {
            (Coder, Propose { base: 2 })
        } else if let Some(role) = (if reverse {
            [Coder, Researcher]
        } else {
            [Researcher, Coder]
        })
        .into_iter()
        .find(|r| pending(*r))
        {
            (role, Return {})
        } else if self.tasks[&Tester].status == Status::Waiting {
            (Reviewer, dispatch(Tester))
        } else if self.checking {
            (Tester, EndCheck {})
        } else if self.checks.len() < 2 {
            (Tester, BeginCheck {})
        } else if pending(Tester) {
            (Tester, Return {})
        } else if !self.approved {
            (Reviewer, Approve {})
        } else if pending(Reviewer) {
            (Reviewer, Return {})
        } else if !self.joined {
            (Coordinator, Join {})
        } else if self.effect == Effect::Pending {
            (Coordinator, Write {})
        } else {
            (Coordinator, BeginWrite {})
        };
        let step = Step {
            actor,
            generation: self.generation(actor),
            command,
        };
        self.clone().step(step).ok().map(|()| step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Op::*;

    fn act(t: &mut Team, actor: Role, command: Op) -> Result<()> {
        t.apply(Event::Step {
            step: Step {
                actor,
                generation: t.generation(actor),
                command,
            },
        })
    }

    #[test]
    fn repair_orders_and_all_restarts() {
        for reverse in [false, true] {
            for at in 0..=22 {
                let mut t = Team::new(100).unwrap();
                for edge in 0..32 {
                    if edge == at {
                        let stale = t.next(reverse);
                        t.apply(Event::Recover).unwrap();
                        if let Some(step) = stale {
                            assert_eq!(t.apply(Event::Step { step }), Err(STALE))
                        }
                    }
                    if t.effect == Effect::Unknown {
                        act(&mut t, Coordinator, Probe {}).unwrap();
                        if t.effect == Effect::Verified {
                            break;
                        }
                    }
                    let step = t.next(reverse).unwrap();
                    t.apply(Event::Step { step }).unwrap();
                    let (spent, reserved) = t.totals();
                    assert!(spent + reserved <= 100 && t.active() <= 3);
                    if matches!(step.command, Return {}) {
                        assert_eq!(t.apply(Event::Step { step }), Err(STALE))
                    }
                }
                assert_eq!(t.accepted.len(), 4);
                assert_eq!(t.accepted[0].0, if reverse { Coder } else { Researcher });
                assert_eq!(t.checks, [false, true]);
                assert_eq!((t.conflicts, t.writes, t.source), (1, 1, FIXED));
                assert_eq!(t.effect, Effect::Verified);
                assert_eq!(t.totals(), (if at == 21 { 28 } else { 27 }, 0));
                assert!(act(&mut t, Coordinator, Write {}).is_err());
            }
        }
    }

    #[test]
    fn failure_retry_and_confinement() {
        let mut t = Team::new(100).unwrap();
        for _ in 0..9 {
            t.apply(Event::Step {
                step: t.next(false).unwrap(),
            })
            .unwrap();
        }
        let before = t.view();
        for (actor, command, error) in [
            (
                Reviewer,
                Dispatch {
                    child: Tester,
                    ttl: 1,
                },
                Diagnostic("team_slots"),
            ),
            (
                Coder,
                Dispatch {
                    child: Coordinator,
                    ttl: 1,
                },
                DENIED,
            ),
            (Reviewer, Write {}, DENIED),
            (Researcher, Read {}, DENIED),
            (Coordinator, Join {}, WAIT),
            (Reviewer, Approve {}, WAIT),
        ] {
            assert_eq!(act(&mut t, actor, command), Err(error));
            assert_eq!(t.view(), before);
        }
        act(&mut t, Researcher, Fail {}).unwrap();
        act(
            &mut t,
            Coordinator,
            Dispatch {
                child: Researcher,
                ttl: 1,
            },
        )
        .unwrap();
        t.apply(Event::Advance { ms: 1 }).unwrap();
        assert_eq!(act(&mut t, Researcher, Return {}), Err(STALE));
        act(
            &mut t,
            Coordinator,
            Dispatch {
                child: Researcher,
                ttl: 100,
            },
        )
        .unwrap();
        assert_eq!(t.generation(Researcher), 3);
        assert!(t.context(Researcher)["input"].get("source").is_none());
        assert_eq!(
            t.context(Researcher)["task"]["tools"],
            json!(["public_notes"])
        );
        act(&mut t, Researcher, Return {}).unwrap();
        act(
            &mut t,
            Reviewer,
            Dispatch {
                child: Tester,
                ttl: 10,
            },
        )
        .unwrap();
        act(&mut t, Tester, BeginCheck {}).unwrap();
        act(&mut t, Tester, EndCheck {}).unwrap();
        act(&mut t, Tester, BeginCheck {}).unwrap();
        act(&mut t, Coordinator, Cancel {}).unwrap();
        assert_eq!(t.canceled, 4);
        assert_eq!(t.totals().1, 0);
        assert_eq!(act(&mut t, Tester, EndCheck {}), Err(STALE));
        assert_eq!(t.checks, [false]);
    }

    #[test]
    fn capacity_and_deadline_edges() {
        for n in [64, 65, 66] {
            let mut t = Team::new(n).unwrap();
            assert_eq!(
                act(
                    &mut t,
                    Coordinator,
                    Dispatch {
                        child: Coder,
                        ttl: 2
                    }
                )
                .is_ok(),
                n >= 65
            );
            assert_eq!(
                act(
                    &mut t,
                    Coordinator,
                    Dispatch {
                        child: Reviewer,
                        ttl: 0
                    }
                ),
                Err(Diagnostic("team_deadline"))
            );
            t.apply(Event::Advance { ms: 60000 }).unwrap();
            assert_eq!(t.totals().1, 0);
            assert!(t.next(false).is_none());
        }
    }
}
