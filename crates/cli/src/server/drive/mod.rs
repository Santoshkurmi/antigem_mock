//! A protocol client that owns its local service and session data. Operator
//! controls never authorize external network destinations or tool execution.
mod journal;
mod peer;
mod reader;
mod turn;
mod watch;

use journal::Journal;
use mock_core::{
    Diagnostic, Result,
    conversation::{Driver, Memory, Strategy, Units},
    rules::{Position, Scenario},
};
use peer::Peer;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write, process::ExitCode, sync::Arc, time::Duration};

const BAD: Diagnostic = Diagnostic("driver_usage");
const MISMATCH: Diagnostic = Diagnostic("expectation_failed");
pub const HELP:&str="antigem-mock run RULES [--journal PRIVATE_DB] [--observe NEW_FILE] [--until TURN] [--resume TURN] [--fork NEW_DB] [--recover TOKEN] [--choice TURN:INDEX] [--cancel-at TURN] [--pause-at TURN:chunk|effect|reserved]
antigem-mock transcript PRIVATE_DB [--from TURN] [--limit COUNT]";

fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}

#[derive(Default)]
struct Args {
    journal: Option<String>,
    observe: Option<String>,
    fork: Option<String>,
    resume: Option<u64>,
    until: Option<u64>,
    cancel: Option<u64>,
    recover: Option<String>,
    pause: Option<(u64, String)>,
    choices: BTreeMap<u64, usize>,
}
impl Args {
    fn parse(args: &[String]) -> Result<Self> {
        let mut opts = Self::default();
        let mut used = std::collections::BTreeSet::new();
        for pair in args.chunks(2) {
            let [key, value] = pair else { return Err(BAD) };
            if key != "--choice" && !used.insert(key) {
                return Err(BAD);
            }
            let number = || value.parse::<u64>().map_err(|_| BAD);
            match key.as_str() {
                "--observe" => opts.observe = Some(value.clone()),
                "--journal" => opts.journal = Some(value.clone()),
                "--fork" => opts.fork = Some(value.clone()),
                "--recover" => opts.recover = Some(value.clone()),
                "--until" => opts.until = Some(number()?),
                "--cancel-at" => opts.cancel = Some(number()?),
                "--resume" => opts.resume = Some(number()?),
                "--choice" | "--pause-at" => {
                    let (n, p) = value.split_once(':').ok_or(BAD)?;
                    let n = n.parse().map_err(|_| BAD)?;
                    if key == "--choice" {
                        if opts
                            .choices
                            .insert(n, p.parse().map_err(|_| BAD)?)
                            .is_some()
                        {
                            return Err(BAD);
                        }
                    } else if matches!(p, "chunk" | "effect" | "reserved") {
                        opts.pause = Some((n, p.into()))
                    } else {
                        return Err(BAD);
                    }
                }
                _ => return Err(BAD),
            }
        }
        if opts.resume.is_some() && opts.journal.is_none()
            || opts.fork.is_some() && (opts.resume.is_none() || opts.recover.is_some())
            || opts.recover.is_some() && opts.resume.is_none()
            || (opts.cancel.is_some() || opts.pause.is_some()) && opts.journal.is_none()
        {
            return Err(BAD);
        }
        Ok(opts)
    }
    /// Bounded breakpoints for external crash and supervisor tests.
    fn breakpoint(&self, n: u64, at: &str) -> Result<()> {
        if self
            .pause
            .as_ref()
            .is_some_and(|(t, edge)| *t == n && edge == at)
        {
            let mut out = std::io::stderr().lock();
            writeln!(out, "{}", json!({"turn":n,"breakpoint":at}))
                .map_err(|_| Diagnostic("output_io"))?;
            drop(out);
            std::thread::sleep(Duration::from_secs(30));
            return Err(Diagnostic("breakpoint_expired"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Actor {
    memory: Memory,
    position: Position,
    reference: Value,
}
#[derive(Serialize, Deserialize, Default)]
struct Counts {
    hits: BTreeMap<String, u64>,
    requests: u64,
    generated_bytes: u64,
    wire_bytes: u64,
    reports: u64,
    chapters: u64,
    rows: u64,
    markers: u64,
    chunks: u64,
    max_messages: usize,
    window: Units,
    tool_effects: u64,
    probes: u64,
    included: u64,
    recalled: u64,
    stale: u64,
    foreign: u64,
}
#[derive(Serialize, Deserialize, Default)]
struct Snapshot {
    recipe: String,
    turn: u64,
    digest: String,
    time_ms: u64,
    actors: BTreeMap<String, Actor>,
    totals: Counts,
}
#[derive(Serialize, Deserialize, Default)]
struct Pending {
    turn: u64,
    input: String,
    chunks: u64,
    bytes: u64,
    prefix: String,
    effects: Vec<String>,
}
impl Pending {
    fn token(&self) -> String {
        digest(serde_json::to_vec(self).unwrap())
    }
}

fn report(data: Value) -> Result<ExitCode> {
    writeln!(std::io::stdout().lock(), "{data}").map_err(|_| Diagnostic("output_io"))?;
    Ok(ExitCode::SUCCESS)
}
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [cmd, path, rest @ ..] = args else {
        return Err(BAD);
    };
    if cmd == "transcript" {
        let (mut from, mut limit) = (1, 50);
        for pair in rest.chunks(2) {
            let [key, v] = pair else { return Err(BAD) };
            match key.as_str() {
                "--from" => from = v.parse().map_err(|_| BAD)?,
                "--limit" => limit = v.parse().map_err(|_| BAD)?,
                _ => return Err(BAD),
            }
        }
        return report(Journal::open(Some(path), false, 256 << 20)?.page(from, limit)?);
    }
    let opts = Args::parse(rest)?;
    let source = crate::load_scenario(path)?;
    let d = source
        .driver
        .as_ref()
        .ok_or(Diagnostic("driver_required"))?;
    if source.session.is_some() {
        return Err(Diagnostic("driver_owns_session"));
    }
    let goal = d.repeat.times;
    let end = opts.until.unwrap_or(goal);
    let start = opts.resume.unwrap_or(0);
    if start > end
        || end == 0
        || end > goal
        || opts
            .choices
            .keys()
            .chain(&opts.cancel)
            .chain(opts.pause.iter().map(|p| &p.0))
            .any(|n| *n <= start || *n > end)
    {
        return Err(BAD);
    }
    let catalog = if d.model == "long-text" {
        include_bytes!("../../../../../fixtures/large-catalog.json").as_slice()
    } else {
        include_bytes!("../../../../../fixtures/catalog.json").as_slice()
    };
    let recipe = digest(format!(
        "driver-v1:{}:{}",
        source.fingerprint,
        digest(catalog)
    ));
    let budget = source.limits.private_spool_bytes;
    let mut journal = Journal::open(opts.journal.as_deref(), opts.resume.is_none(), budget)?;
    let mut pending = None;
    let mut snapshot = if let Some(turn) = opts.resume {
        let s = journal.restore(&recipe, turn, opts.fork.is_some())?;
        pending = journal.unconfirmed()?;
        if let Some(p) = &pending {
            if opts.recover.as_deref() != Some(&p.token()) || p.turn != turn + 1 || end < turn + 1 {
                return Err(Diagnostic("delivery_unknown"));
            }
        } else if opts.recover.is_some() {
            return Err(Diagnostic("no_pending_turn"));
        }
        if let Some(to) = &opts.fork {
            let mut child = Journal::open(Some(to), true, budget)?;
            child.start(&s)?;
            journal = child;
        }
        s
    } else {
        let s = Snapshot {
            digest: digest(format!("run:{recipe}")),
            recipe,
            ..Default::default()
        };
        journal.start(&s)?;
        s
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Diagnostic("runtime_unavailable"))?;
    runtime.block_on(async {
        use std::sync::atomic::{AtomicBool,Ordering};
        let stop_requested=Arc::new(AtomicBool::new(false));
        let drain=stop_requested.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok(){
                drain.store(true,Ordering::Release);
            }
        });
        let peer=Peer::open(source,&snapshot).await?;
        let observer=if let Some(path)=&opts.observe{Some(watch::Watch::start(path,&peer).await?)}else{None};
        let scenario=peer.state.scenario.lock().unwrap().source().ok_or(BAD)?;
        let d=scenario.driver.as_ref().unwrap();
        let mut stop="completed";
        while snapshot.turn<end {
            let turn=turn::Turn{args:&opts,scenario:&scenario,driver:d,peer:&peer};
            let step=turn.advance(&mut snapshot,&mut journal,pending.take());
            let done=tokio::time::timeout(Duration::from_secs(90),step).await
                .map_err(|_|Diagnostic("driver_timeout"))??;
            if done {stop="reply_stop";break}
            if stop_requested.load(Ordering::Acquire)&&snapshot.turn<goal {
                stop="operator_stop";
                break
            }
        }
        if snapshot.turn==end&&end<goal{stop="paused"}
        if !matches!(stop,"paused"|"operator_stop") {
            let expected=&scenario.expect;
            if expected.completed_turns.is_some_and(|n|n!=snapshot.turn)||
               expected.rule_hits.as_ref().is_some_and(|h|h!=&snapshot.totals.hits)||
               expected.per_report.is_some()&&snapshot.totals.reports==0{
                return Err(MISMATCH)
            }
        }
        let actor_visits=snapshot.actors.iter().map(|(k,a)|(k.clone(),a.memory.visits)).collect::<BTreeMap<_,_>>();
        let growth=journal.page(snapshot.turn.max(1),1)?;
        let summary=json!({"schema":"antigem.run/v1","layer":"protocol_client","stop":stop,"seed":scenario.seed,
            "requested":goal,"completed":snapshot.turn,"virtual_ms":snapshot.time_ms,
            "recipe":snapshot.recipe,"digest":snapshot.digest,"actors":actor_visits,"counts":snapshot.totals,
            "checkpoints":growth["checkpoints"],"external_calls":0});
        if observer.is_some(){
            peer.state.inspector.lock().unwrap().end_observation(&summary);
            tokio::time::sleep(Duration::from_millis(900)).await;
        }
        report(summary)
    })
}
