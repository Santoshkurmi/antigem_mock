//! Deterministic user driver. Rebuild the virtual services by replaying the
//! accepted prefix locally. An app never receives another actor's memory.
use crate::{
    Diagnostic, Result,
    conversation::{Driver, Memory, Strategy},
    session::name,
    team::{Event, Op, Role, Step, Team},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: Diagnostic = Diagnostic("invalid_journey");
const REPLAY: Diagnostic = Diagnostic("journey_checkpoint");
const WRONG: Diagnostic = Diagnostic("unexpected_app_event");
const QUOTA: Diagnostic = Diagnostic("journey_limit");
fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct User {
    goal: String,
    language: String,
    workspace: String,
    patience_ms: u64,
    can_edit: bool,
    attachments: Vec<String>,
}
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Intent {
    Open,
    Correct,
    Search,
    Handoff,
    Escalate,
    Repair,
    Interrupt,
    FollowUp,
    Leave,
}
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Schedule {
    #[serde(default)]
    delay_ms: u64,
    #[serde(default)]
    lose_reply: bool,
    #[serde(default)]
    cancel_child: bool,
    approve: Option<bool>,
    attachment: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    schema: String,
    seed: u64,
    users: BTreeMap<String, User>,
    orders: BTreeMap<String, String>,
    index_lag_ms: u64,
    vocabulary: BTreeMap<String, Intent>,
    schedule: BTreeMap<String, Schedule>,
    driver: Driver,
}

#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    through: u64,
    digest: String,
    pending: Option<u64>,
    choice: Option<(u64, usize)>,
}
#[derive(Default)]
pub struct Options {
    pub until: Option<u64>,
    pub resume: Option<Checkpoint>,
    pub choice: Option<(u64, usize)>,
    pub retry: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    turn: u64,
    actor: String,
    intent: Intent,
    forwarded: Option<String>,
    operation: String,
}
#[derive(Serialize)]
struct World {
    order: String,
    indexed: String,
    visible_at: Option<u64>,
    revision: u64,
    ticket: bool,
    owner: &'static str,
    project: &'static str,
    writes: u64,
    corrections: u64,
}
impl World {
    fn new(order: &str) -> Self {
        Self {
            order: order.into(),
            indexed: order.into(),
            visible_at: None,
            revision: 1,
            ticket: false,
            owner: "front_desk",
            project: "a-b",
            writes: 0,
            corrections: 0,
        }
    }
    fn replicate(&mut self, now: u64) {
        if self.visible_at.is_some_and(|due| now >= due) {
            self.indexed.clone_from(&self.order);
            self.visible_at = None;
        }
    }
    fn repair(&mut self, cancel: bool) -> Result<&'static str> {
        if self.project == "a+b" {
            return Ok("already_repaired");
        }
        let mut team = Team::new(100)?;
        for _ in 0..32 {
            let Some(step) = team.next(false) else { break };
            if cancel && matches!(step.command, Op::BeginCheck {}) {
                team.apply(Event::Step {
                    step: Step {
                        actor: Role::Tester,
                        generation: step.generation,
                        command: Op::Cancel {},
                    },
                })?;
                team.apply(Event::Step {
                    step: Step {
                        actor: Role::Coordinator,
                        generation: 1,
                        command: Op::Cancel {},
                    },
                })?;
                if team.view()["team"]["writes"] != 0 || team.view()["reserved"] != 0 {
                    return Err(WRONG);
                }
                return Ok("child_canceled");
            }
            team.apply(Event::Step { step })?;
        }
        team.apply(Event::Step {
            step: Step {
                actor: Role::Coordinator,
                generation: 1,
                command: Op::Probe {},
            },
        })?;
        let v = team.view();
        if v["team"]["effect"] != "verified" || v["team"]["writes"] != 1 || v["reserved"] != 0 {
            return Err(WRONG);
        }
        self.project = "a+b";
        self.writes += 1;
        Ok("verified")
    }
    fn apply(
        &mut self,
        event: &Observation,
        user: &User,
        s: &Schedule,
        now: u64,
        lag: u64,
    ) -> Result<&'static str> {
        use Intent::*;
        if s.delay_ms > user.patience_ms {
            return Ok("timeout");
        }
        if matches!(event.intent, Correct | Repair) && (!user.can_edit || s.approve != Some(true)) {
            return Ok("denied");
        }
        match event.intent {
            Open => {
                self.ticket = true;
                Ok("opened")
            }
            Correct => {
                let value = event.forwarded.as_ref().ok_or(BAD)?;
                if !self.ticket {
                    return Err(BAD);
                }
                if *value == self.order {
                    return Ok("unchanged");
                }
                self.order.clone_from(value);
                self.revision += 1;
                self.corrections += 1;
                self.visible_at = Some(now + lag);
                self.replicate(now);
                Ok("corrected")
            }
            Search => Ok(if self.order == self.indexed {
                "current"
            } else {
                "stale"
            }),
            Handoff | Escalate => {
                if !self.ticket || event.forwarded.as_deref() != Some(self.order.as_str()) {
                    return Err(WRONG);
                }
                self.owner = if event.intent == Handoff {
                    "specialist"
                } else {
                    "supervisor"
                };
                Ok(self.owner)
            }
            Repair => self.repair(s.cancel_child),
            Interrupt => Ok("interrupted"),
            FollowUp => Ok("answered"),
            Leave => Ok("abandoned"),
        }
    }
}

pub struct Journey {
    pack: Pack,
    identity: String,
}
impl Journey {
    pub fn compile(value: Value) -> Result<Self> {
        let identity = hash(&value);
        if crate::pack::sensitive(
            &value
                .to_string()
                .replace("${turn}", "0")
                .replace("${actor}", "name")
                .replace("${visit}", "0"),
        ) {
            return Err(Diagnostic("unsafe_journey"));
        }
        let p: Pack = serde_json::from_value(value).map_err(|_| BAD)?;
        let d = &p.driver;
        d.validate(10000)?;
        if p.schema != "antigem.journey/v1"
            || d.history.strategy != Strategy::Summary
            || d.history.maximum_messages > 32
            || d.history.maximum_units > 8192
            || d.think_ms > 60000
            || d.stream_every != 0
            || !d.tools.is_empty()
            || !d.stop_on.is_empty()
            || d.stop_if_reply.is_some()
            || d.max_output.is_some()
            || d.actors.len() != p.users.len()
            || p.orders.len() > 16
            || p.index_lag_ms > 60000
            || p.schedule.len() > 256
            || p.vocabulary.is_empty()
            || p.vocabulary.len() > 128
            || p.vocabulary.keys().any(|k| k.is_empty() || k.len() > 512)
            || p.orders.iter().any(|(k, v)| !name(k) || !name(v))
            || d.steps.iter().any(|s| {
                s.fact
                    .as_ref()
                    .is_some_and(|f| f.key != "order" || f.value.is_none())
                    || s.probe.is_some()
                    || s.expect_included.is_some()
                    || !s.messages.is_empty()
            })
        {
            return Err(BAD);
        }
        for actor in &d.actors {
            let u = p.users.get(actor).ok_or(BAD)?;
            if !name(&u.language)
                || u.goal.is_empty()
                || u.goal.len() > 256
                || u.patience_ms > 60000
                || u.attachments.len() > 8
                || u.attachments.iter().any(|v| !name(v))
                || !p.orders.contains_key(&u.workspace)
            {
                return Err(BAD);
            }
        }
        for (key, s) in &p.schedule {
            let t = key.parse::<u64>().map_err(|_| BAD)?;
            if t.to_string() != *key
                || t == 0
                || t > d.repeat.times
                || s.delay_ms > 60000
                || s.attachment.as_ref().is_some_and(|a| {
                    !p.users[d.actor(t).expect("validated roster")]
                        .attachments
                        .contains(a)
                })
            {
                return Err(BAD);
            }
        }
        Ok(Self { pack: p, identity })
    }

    /// In scripted mode the scenario emits the expected event. The callback
    /// is used only in adapter mode, never during checkpoint reconstruction.
    pub fn run<F>(&self, opts: Options, scripted: bool, mut observe: F) -> Result<Value>
    where
        F: FnMut(&Value) -> Result<Option<Observation>>,
    {
        let p = &self.pack;
        let d = &p.driver;
        let end = opts.until.unwrap_or(d.repeat.times);
        let resume = opts.resume.unwrap_or(Checkpoint {
            digest: self.identity.clone(),
            ..Default::default()
        });
        let choice = opts.choice.or(resume.choice);
        if end == 0
            || end > d.repeat.times
            || resume.through > end
            || opts.retry != resume.pending.is_some()
            || resume
                .pending
                .is_some_and(|n| n != resume.through + 1 || n > end)
            || choice.is_some_and(|(n, _)| {
                n == 0 || n > end || n <= resume.through && choice != resume.choice
            })
            || resume.choice.is_some() && choice != resume.choice
        {
            return Err(REPLAY);
        }
        let mut worlds: BTreeMap<_, _> = p
            .orders
            .iter()
            .map(|(k, v)| (k.clone(), World::new(v)))
            .collect();
        let mut memories = BTreeMap::<String, Memory>::new();
        let mut inactive = BTreeSet::new();
        let mut receipts = vec![];
        let mut retries = 0;
        let mut issued = 0;
        let mut time = 0;
        let mut ready = BTreeMap::new();
        let mut checkpoints = std::collections::VecDeque::new();
        let mut cp = Checkpoint {
            digest: self.identity.clone(),
            choice,
            ..Default::default()
        };
        if resume.through == 0 && resume.digest != cp.digest {
            return Err(REPLAY);
        }
        let mut status = "completed";
        let mut unknown = None;
        for turn in 1..=end {
            let actor = d.actor(turn)?;
            let user = &p.users[actor];
            let world = worlds.get_mut(&user.workspace).ok_or(BAD)?;
            let forced = choice.filter(|(n, _)| *n == turn).map(|(_, i)| i);
            // Serialize access to shared records. Independent workspaces
            // can serve another user while a slow request is in flight.
            issued = (issued + d.think_ms).max(*ready.get(&user.workspace).unwrap_or(&0));
            time = time.max(issued);
            world.replicate(issued);
            if inactive.contains(actor) {
                if forced.is_some() || p.schedule.contains_key(&turn.to_string()) {
                    return Err(BAD);
                }
                cp.digest = hash(&json!([cp.digest, turn, actor, "inactive"]));
                cp.through = turn;
            } else {
                let memory = memories.entry(actor.into()).or_default();
                let request = d.request(memory, turn, p.seed, forced)?;
                let prompt = &request.supplied.last().ok_or(BAD)?.content;
                let intent = *p.vocabulary.get(prompt).ok_or(BAD)?;
                let defaults = Schedule::default();
                let s = p.schedule.get(&turn.to_string()).unwrap_or(&defaults);
                if s.cancel_child && intent != Intent::Repair
                    || s.approve.is_some() && !matches!(intent, Intent::Correct | Intent::Repair)
                {
                    return Err(BAD);
                }
                let expected = Observation {
                    turn,
                    actor: actor.into(),
                    intent,
                    forwarded: memory.facts.get("order").and_then(|f| f.value.clone()),
                    operation: format!("{actor}-{turn}"),
                };
                let mut input = json!({"type":"user","actor":actor,"turn":turn,"operation":expected.operation,"goal":user.goal,
                    "language":user.language,"attachment":s.attachment,"approval":s.approve,"messages":request.messages,
                    "view":{"ticket":world.ticket,"owner":world.owner,"search":world.indexed,"revision":world.revision,
                        "source":user.can_edit.then_some(world.project)},"at_ms":issued});
                if input.to_string().len() > 65536 {
                    return Err(QUOTA);
                }
                let replay = turn <= resume.through;
                let finished = issued + s.delay_ms.min(user.patience_ms);
                let mut outcome = None;
                let attempts = if s.lose_reply { 2 } else { 1 };
                for attempt in 1..=attempts {
                    input["attempt"] = json!(attempt);
                    if !scripted && !replay {
                        let mut ticket = cp.clone();
                        ticket.pending = Some(turn);
                        input["checkpoint"] = json!(ticket);
                        match observe(&input)? {
                            Some(actual) if actual == expected => {}
                            Some(_) => return Err(WRONG),
                            None => {
                                cp = ticket;
                                status = "interrupted";
                                unknown =
                                    Some(json!({"operation":expected.operation,"attempt":attempt,
                                    "effect_recorded":outcome.is_some(),"review":true}));
                                break;
                            }
                        }
                    }
                    if attempt == 1 {
                        time = time.max(finished);
                        ready.insert(&user.workspace, finished);
                        world.replicate(finished);
                        outcome =
                            Some(world.apply(&expected, user, s, finished, p.index_lag_ms)?);
                    } else {
                        retries += 1
                    }
                }
                if unknown.is_some() {
                    break;
                }
                let outcome = outcome.ok_or(BAD)?;
                if request.expected.as_ref().is_some_and(|v| v != outcome) {
                    return Err(WRONG);
                }
                if matches!(outcome, "abandoned" | "timeout") {
                    inactive.insert(actor.to_owned());
                }
                d.remember(memory, &request, outcome, outcome.len() as u64);
                let receipt = json!({"turn":turn,"actor":actor,"workspace":user.workspace,"operation":expected.operation,
                    "intent":intent,"forwarded":expected.forwarded,"outcome":outcome,"attempts":attempts,
                    "started_ms":issued,"at_ms":finished,"approved":s.approve,"choice":request.choice,"revision":world.revision,
                    "writes":world.writes,"corrections":world.corrections,"owner":world.owner});
                cp.digest = hash(&json!([cp.digest, receipt]));
                cp.through = turn;
                if intent != Intent::FollowUp
                    || attempts > 1
                    || outcome != "answered"
                    || p.schedule.contains_key(&turn.to_string())
                {
                    if receipts.len() == 256 {
                        return Err(QUOTA);
                    }
                    receipts.push(receipt);
                }
            }
            if turn.is_multiple_of(d.checkpoint.every_turns) {
                checkpoints.push_back(cp.clone());
                if checkpoints.len() > d.checkpoint.keep {
                    checkpoints.pop_front();
                }
            }
            if turn == resume.through && cp.digest != resume.digest {
                return Err(REPLAY);
            }
        }
        for w in worlds.values_mut() {
            w.replicate(time)
        }
        if unknown.is_none() && end < d.repeat.times {
            status = "paused"
        }
        let users:BTreeMap<_,_>=memories.iter().map(|(id,m)|(id,json!({"visits":m.visits,"retired":m.dropped_rounds,"summary":m.facts.get("order").and_then(|f|f.value.as_ref())}))).collect();
        Ok(
            json!({"type":"report","status":status,"seed":p.seed,"virtual_ms":time,"checkpoint":cp,"checkpoints":checkpoints,"pending":unknown,
             "worlds":worlds,"users":users,"inactive":inactive,"receipts":receipts,"retries":retries}),
        )
    }
}
