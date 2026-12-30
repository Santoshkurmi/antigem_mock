//! One owner-controlled team per server. The actor channel is a projection,
//! never a way for a provider key to exercise owner controls.
mod storage;
use super::{
    State,
    auth::{Grant, Provider, Scope},
    routes::{Reply, error, json_reply},
};
use hyper::http::request::Parts;
use mock_core::{
    Diagnostic, Format, Result, parse,
    team::{Event, Op, Role, Step, Team},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use storage::{Log, Store};
use tokio::sync::Mutex;

const FORBIDDEN: Diagnostic = Diagnostic("team_identity");
const CONFLICT: Diagnostic = Diagnostic("team_conflict");
const LOST: Diagnostic = Diagnostic("team_reply_lost");

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Start {
        expected: u64,
        capacity: u16,
        reverse: bool,
    },
    Next {
        expected: u64,
    },
    Step {
        expected: u64,
        step: Step,
    },
    Advance {
        expected: u64,
        ms: u32,
    },
    Bind {
        expected: u64,
        actor: Role,
        generation: u32,
        key_id: u64,
    },
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Peer {
    Context {},
    Return {},
    Fail {},
}

pub(super) struct Hub {
    desk: Arc<Mutex<Desk>>,
    unknown: AtomicU64,
}
struct Desk {
    log: Log,
    team: Option<Team>,
    store: Option<Store>,
    bindings: BTreeMap<u64, (Role, u32)>,
}

impl Desk {
    fn team(&self) -> Result<&Team> {
        self.team.as_ref().ok_or(CONFLICT)
    }
    fn version(&self, expected: u64) -> Result<()> {
        if self.log.version != expected {
            return Err(CONFLICT);
        }
        Ok(())
    }
    fn save(&mut self, log: Log, team: Team) -> Result<()> {
        if let Some(store) = &self.store {
            store.save(&log)?
        }
        self.log = log;
        self.team = Some(team);
        Ok(())
    }
    fn commit(&mut self, event: Event) -> Result<()> {
        let mut team = self.team()?.clone();
        team.apply(event)?;
        let mut log = self.log.clone();
        log.append(event)?;
        self.save(log, team)?;
        if matches!(
            event,
            Event::Step {
                step: Step {
                    command: Op::Write {},
                    ..
                }
            }
        ) {
            return Err(LOST);
        }
        Ok(())
    }
    fn view(&self, unknown: u64) -> Value {
        let mut v = json!({"version":self.log.version,"run":format!("repair-{}",self.log.run),
            "reverse":self.log.reverse,"durable":self.store.is_some(),"unknown":unknown});
        if let Some(team) = &self.team {
            v["state"] = team.view();
            v["next"] = json!(team.next(self.log.reverse));
        }
        v
    }
    fn command(&mut self, c: Control, state: &State) -> Result<()> {
        let event = match c {
            Control::Start {
                expected,
                capacity,
                reverse,
            } => {
                self.version(expected)?;
                if self
                    .team
                    .as_ref()
                    .is_some_and(|t| t.running() || t.unresolved())
                {
                    return Err(CONFLICT);
                }
                self.save(self.log.start(capacity, reverse)?, Team::new(capacity)?)?;
                self.bindings.clear();
                return Ok(());
            }
            Control::Next { expected } => {
                self.version(expected)?;
                Event::Step {
                    step: self.team()?.next(self.log.reverse).ok_or(CONFLICT)?,
                }
            }
            Control::Step { expected, step } => {
                self.version(expected)?;
                Event::Step { step }
            }
            Control::Advance { expected, ms } => {
                self.version(expected)?;
                Event::Advance { ms }
            }
            Control::Bind {
                expected,
                actor,
                generation,
                key_id,
            } => {
                self.version(expected)?;
                let keys = state.keys.lock().unwrap();
                let g = keys.by_id(key_id).ok_or(FORBIDDEN)?;
                if g.team_only.load(Ordering::Acquire)
                    || g.provider != Some(Provider::Openai)
                    || g.scopes != Some([Scope::Generate].into())
                    || !g
                        .models
                        .is_some_and(|m| m.len() == 1 && m.contains("demo-a"))
                    || self.bindings.contains_key(&key_id)
                    || self
                        .bindings
                        .iter()
                        .any(|(k, b)| *b == (actor, generation) && keys.is_live(*k))
                {
                    return Err(FORBIDDEN);
                }
                drop(keys);
                self.commit(Event::Bind { actor, generation })?;
                // Restrict every copy of this grant for its remaining lifetime.
                // A retired generation must never fall back to ordinary Chat.
                g.team_only.store(true, Ordering::Release);
                self.bindings.insert(key_id, (actor, generation));
                return Ok(());
            }
        };
        self.commit(event)
    }
    fn identify(&self, g: &Grant, generation: u32) -> Result<Role> {
        let &(actor, bound) = self.bindings.get(&g.id).ok_or(FORBIDDEN)?;
        if bound != generation
            || g.hints.run.as_deref() != Some(format!("repair-{}", self.log.run).as_str())
            || json!(actor).as_str() != g.hints.actor.as_deref()
        {
            return Err(FORBIDDEN);
        }
        self.team()?.live(actor, generation)?;
        Ok(actor)
    }
}

fn failure(Diagnostic(code): Diagnostic) -> Reply {
    error(
        match code {
            "team_permission" | "team_identity" => 403,
            "team_reply_lost" => 504,
            "team_storage" | "team_limit" => 507,
            "team_busy" => 503,
            "team_budget" | "team_slots" | "team_barrier" | "stale_actor" | "team_conflict" => 409,
            _ => 400,
        },
        code,
    )
}

impl Hub {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let (store, log) = match path {
            Some(p) => {
                let (db, log) = Store::open(p)?;
                (Some(db), log)
            }
            None => (None, Log::default()),
        };
        let team = log.replay()?;
        let mut desk = Desk {
            log,
            team,
            store,
            bindings: BTreeMap::new(),
        };
        if desk.team.as_ref().is_some_and(Team::running) {
            desk.commit(Event::Recover)?;
            // Fencing must remain possible on a full journal. Release the
            // remaining reservations once and retain any ambiguous write.
            if desk.log.exhausted() {
                let actor = Role::Coordinator;
                let generation = desk.team()?.generation(actor);
                desk.commit(Event::Step {
                    step: Step {
                        actor,
                        generation,
                        command: Op::Cancel {},
                    },
                })?;
            }
        }
        Ok(Self {
            desk: Arc::new(Mutex::new(desk)),
            unknown: AtomicU64::new(0),
        })
    }
    // Serialize admission and persistence away from the HTTP runtime. Once
    // started, a transaction finishes even if the client drops its socket.
    async fn work<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Desk) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let mut desk = self.desk.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || f(&mut desk))
            .await
            .map_err(|_| Diagnostic("team_busy"))?
    }
    pub async fn control(&self, state: &Arc<State>, method: &str, bytes: &[u8]) -> Reply {
        let command = match method {
            "GET" => None,
            "POST" => match parse::<Control>(bytes, Format::Json) {
                Ok(c) => Some(c),
                Err(e) => return failure(e),
            },
            _ => return error(405, "team_method"),
        };
        let state = state.clone();
        self.work(move |desk| {
            if let Some(c) = command {
                desk.command(c, &state)?
            }
            Ok(desk.view(state.team.unknown.load(Ordering::Relaxed)))
        })
        .await
        .map_or_else(failure, |v| json_reply(200, v))
    }
    pub async fn data(
        &self,
        state: &Arc<State>,
        g: &Grant,
        parts: &Parts,
        bytes: &[u8],
    ) -> Option<Reply> {
        let peer = parts.uri.path() == "/openai/v1/team";
        let header = "x-mock-team-generation";
        if !parts.headers.contains_key(header) && !peer {
            if g.team_only.load(Ordering::Acquire) {
                return Some(failure(FORBIDDEN));
            }
            if parts.method == "POST" && parts.uri.path() == "/openai/v1/chat/completions" {
                self.unknown.fetch_add(1, Ordering::Relaxed);
            }
            return None;
        }
        if parts.method != "POST"
            || parts.uri.query().is_some()
            || (!peer && parts.uri.path() != "/openai/v1/chat/completions")
            || parts.headers.get_all(header).iter().count() != 1
        {
            return Some(failure(FORBIDDEN));
        }
        let Some(generation) = parts
            .headers
            .get(header)
            .and_then(|s| s.to_str().ok()?.parse::<u32>().ok())
        else {
            return Some(failure(FORBIDDEN));
        };
        let action = if peer {
            match parse::<Peer>(bytes, Format::Json) {
                Ok(action) => Some(action),
                Err(e) => return Some(failure(e)),
            }
        } else {
            let Ok(v) = mock_core::decode(bytes, Format::Json) else {
                return Some(failure(FORBIDDEN));
            };
            if v["model"] != "demo-a" || v.get("tools").is_some() || v.get("functions").is_some() {
                return Some(failure(FORBIDDEN));
            }
            None
        };
        let g = g.clone();
        let keys = state.keys.clone();
        match self
            .work(move |desk| {
                if !keys.lock().unwrap().is_live(g.id) {
                    return Err(FORBIDDEN);
                }
                let actor = desk.identify(&g, generation)?;
                match action {
                    Some(Peer::Context {}) => Ok(Some(desk.team()?.context(actor))),
                    Some(a) => {
                        if actor == Role::Coordinator {
                            return Err(FORBIDDEN);
                        }
                        let command = if matches!(a, Peer::Return {}) {
                            Op::Return {}
                        } else {
                            Op::Fail {}
                        };
                        desk.commit(Event::Step {
                            step: Step {
                                actor,
                                generation,
                                command,
                            },
                        })?;
                        Ok(Some(
                            json!({"recorded":true,"actor":actor,"generation":generation}),
                        ))
                    }
                    None => {
                        desk.commit(Event::Model { actor, generation })?;
                        Ok(None)
                    }
                }
            })
            .await
        {
            Ok(None) => None,
            Ok(Some(v)) => Some(json_reply(200, v)),
            Err(e) => Some(failure(e)),
        }
    }
}
