use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

pub(in crate::server::custom::services) struct Job {
    #[cfg(feature = "realtime")]
    pub link: Option<String>,
    pub generation: u64,
    pub program: Arc<Program>,
    pub request: Request,
    pub actor: Actor,
    pub project: String,
    pub model: String,
    pub key: u64,
    pub witness: Option<identity::Witness>,
    pub revision: u64,
}
#[derive(Clone)]
struct Ticket {
    id: u64,
    until: u64,
    notify: Arc<Notify>,
    cancelled: Arc<AtomicBool>,
}
struct Pending {
    ticket: Ticket,
    job: Job,
    view: Value,
}
#[derive(Default)]
pub(in crate::server::custom::services) struct Desk {
    sequence: u64,
    pending: BTreeMap<u64, Pending>,
    history: VecDeque<Value>,
}
fn response(_job: &Job, result: Outcome) -> Result<Reply> {
    let answer = result.answer.ok_or(INVALID_FLOW)?;
    let reply = answer.reply()?;
    #[cfg(feature = "realtime")]
    let reply = {
        let mut reply = reply;
        if !result.replay && !result.events.is_empty() && reply.status().is_success() {
            reply.extensions_mut().insert(socketio::Commit {
                service: _job.actor.service.clone(),
                run: _job.actor.run.clone(),
                revision: _job.revision,
                events: result.events.clone(),
            });
        }
        if let Some(correlation) = &_job.link
            && reply.status().is_success()
        {
            reply.extensions_mut().insert(journey::Notice {
                correlation: correlation.clone(),
                body: answer.body,
                changes: result.changes,
                events: result.events,
                replay: result.replay,
            });
        }
        reply
    };
    Ok(reply)
}
impl Desk {
    pub fn status(&self) -> Value {
        json!({"pending":self.pending.values().map(|p|&p.view).collect::<Vec<_>>(),"history":self.history})
    }
    pub fn cancel(&mut self, id: u64) -> Result<Value> {
        let p = self.pending.get_mut(&id).ok_or(MISS)?;
        p.ticket.cancelled.store(true, Ordering::Release);
        p.ticket.notify.notify_one();
        Ok(json!({"id":id,"cancelled":true}))
    }
    pub fn drain(&mut self) {
        for p in self.pending.values() {
            p.ticket.cancelled.store(true, Ordering::Release);
            p.ticket.notify.notify_one();
        }
    }
    fn record(&mut self, mut item: Value, state: &str, status: u16) {
        item["state"] = json!(state);
        item["status"] = json!(status);
        if self.history.len() >= 64 {
            self.history.pop_front();
        }
        self.history.push_back(item)
    }
    pub fn start(&mut self, db: &mut Store, model: &Model, job: Job, now: u64) -> Result<Reply> {
        if self.pending.len() >= 32 {
            return Err(QUOTA);
        }
        let outcome = db.workflow(model, &job, now, false)?;
        self.sequence += 1;
        let id = self.sequence;
        let view = json!({"id":id,"flow":job.program.graph.routes[job.request.route].flow,"revision":job.revision,
            "workflow_revision":job.program.graph.revision,"digest":job.program.digest,
            "service":job.actor.service,"run":job.actor.run,"key_id":job.key,"wait_ms":outcome.elapsed,
            "staged":outcome.changes.len(),"events":outcome.events.len(),"steps":outcome.log.len()});
        if outcome.elapsed == 0 {
            let state = outcome.state;
            let reply = response(&job, outcome)?;
            self.record(view, state, reply.status().as_u16());
            return Ok(reply);
        }
        let ticket = Ticket {
            id,
            until: now + outcome.elapsed,
            notify: Arc::new(Notify::new()),
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        let mut r = json_reply(202, Value::Null);
        r.extensions_mut().insert(ticket.clone());
        self.pending.insert(id, Pending { ticket, job, view });
        Ok(r)
    }
    fn abandon(&mut self, id: u64) {
        if let Some(p) = self.pending.remove(&id) {
            self.record(p.view, "cancelled", 409)
        }
    }
}

struct Cleanup<'a>(&'a State, u64);
impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        if let Some(book) = &self.0.services {
            book.lock().unwrap().flows.abandon(self.1)
        }
    }
}
fn commit(book: &mut Registry, ticket: &Ticket, now: u64) -> Result<Reply> {
    let pending = book.flows.pending.remove(&ticket.id).ok_or(MISS)?;
    let job = pending.job;
    let answer = (|| {
        if ticket.cancelled.load(Ordering::Acquire)
            || job.program.hooks.generation() != job.generation
        {
            return Err(CANCEL);
        }
        #[cfg(feature = "realtime")]
        if let Some(link) = &job.link
            && !book.journeys.admitted(&job.actor.run, job.key, link)
        {
            return Err(CANCEL);
        }
        let current = book
            .active
            .as_ref()
            .filter(|p| p.source.id == job.project)
            .ok_or(STALE_PROJECT)?;
        let model = current
            .models
            .get(&job.actor.service)
            .filter(|m| m.digest == job.model)
            .ok_or(STALE_PROJECT)?;
        let has_policy = matches!(
            current.lookup(&job.actor.service),
            Some(Service::Http {
                identity: Some(_),
                ..
            })
        );
        if job.witness.is_some() != has_policy
            || job
                .witness
                .as_ref()
                .is_some_and(|v| !book.identities.still_valid(v, now))
        {
            return Err(identity::UNAUTH);
        }
        // Resolve again under the write transaction. Another buyer may have
        // used the last item. The original compiled flow stays pinned.
        let outcome = book.database.workflow(model, &job, now, true)?;
        Ok((outcome.state, response(&job, outcome)?))
    })();
    match answer {
        Ok((state, result)) => {
            book.flows
                .record(pending.view, state, result.status().as_u16());
            Ok(result)
        }
        Err(e) => {
            let code = super::super::failure(e).status().as_u16();
            book.flows.record(pending.view, e.0, code);
            Err(e)
        }
    }
}
pub(in crate::server::custom::services) async fn deliver(
    s: &State,
    g: &Grant,
    mut reply: Reply,
) -> Reply {
    let Some(ticket) = reply.extensions_mut().remove::<Ticket>() else {
        return reply;
    };
    let _cleanup = Cleanup(s, ticket.id);
    let due = s.clock.timer(ticket.until, None);
    tokio::select! {
        biased;
        _=ticket.notify.notified()=>return error(409,"flow_cancelled"),
        _=g.revoked.notified()=>return error(401,"expired_key"),
        _=tokio::time::sleep(std::time::Duration::from_secs(60))=>return error(408,"flow_deadline"),
        _=due=>()
    }
    if !s.keys.lock().unwrap().is_live(g.id) {
        return error(401, "expired_key");
    }
    let Some(book) = &s.services else {
        return error(404, "unknown_route");
    };
    let outcome = commit(&mut book.lock().unwrap(), &ticket, s.clock.now());
    outcome.unwrap_or_else(super::super::failure)
}
