//! Each tenant owns its own retained table, sessions and one in-memory checkpoint.
//! QoS 1 is at-least-once. Packet identifiers do not identify business effects.
use super::*;
use tokio::sync::mpsc;
use wire::{Login, Message};

const FLIGHT: usize = 8;
pub(super) type Out = (u16, Message);
struct Link {
    epoch: u64,
    tx: mpsc::Sender<Out>,
    will: Option<Message>,
}
#[derive(Default, Clone)]
struct Saved {
    subscriptions: BTreeMap<String, u8>,
    pending: VecDeque<Out>,
    attempted: BTreeSet<u16>,
    next: u16,
}
impl Saved {
    fn delivery(&self, message: &Message) -> Option<u8> {
        self.subscriptions
            .iter()
            .filter(|(f, _)| wire::matches(f, &message.topic))
            .map(|(_, v)| message.qos.min(*v))
            .max()
    }
}
#[derive(Default)]
struct Session {
    link: Option<Link>,
    clean: bool,
    expires: Option<Instant>,
    saved: Saved,
}
impl Session {
    fn capacity(&self, qos: u8) -> bool {
        (qos == 0 || self.saved.pending.len() < FLIGHT)
            && self.link.as_ref().is_none_or(|l| l.tx.capacity() > 0)
    }
    fn deliver(&mut self, mut msg: Message, qos: u8, retained: bool) -> Result<()> {
        if self.link.is_none() && qos == 0 {
            return Ok(());
        }
        if !self.capacity(qos) {
            return Err(BUSY);
        }
        msg.qos = qos;
        msg.retain = retained;
        let pid = if qos == 1 {
            loop {
                self.saved.next = self.saved.next.wrapping_add(1).max(1);
                if !self
                    .saved
                    .pending
                    .iter()
                    .any(|(id, _)| *id == self.saved.next)
                {
                    break self.saved.next;
                }
            }
        } else {
            0
        };
        if qos == 1 {
            self.saved.pending.push_back((pid, msg.clone()))
        }
        if let Some(line) = &self.link {
            line.tx.try_send((pid, msg)).map_err(|_| BUSY)?
        }
        Ok(())
    }
}
struct Checkpoint {
    retained: BTreeMap<String, Message>,
    sessions: BTreeMap<String, Saved>,
}
#[derive(Default)]
pub(super) struct Tenant {
    credentials: BTreeMap<String, String>,
    sessions: BTreeMap<String, Session>,
    retained: BTreeMap<String, Message>,
    history: VecDeque<Value>,
    checkpoint: Option<Checkpoint>,
    counter: u64,
}
impl Tenant {
    fn prune(&mut self) {
        self.sessions
            .retain(|_, s| s.expires.is_none_or(|v| v > Instant::now()))
    }
    pub fn credential(&mut self, device: &str) -> Result<String> {
        if !self.credentials.contains_key(device) {
            self.credentials.insert(device.into(), random_id("")?);
        }
        Ok(self.credentials[device].clone())
    }
    fn note(&mut self, id: &str, action: &str, topic: &str, n: usize) {
        if self.history.len() >= 48 {
            self.history.pop_front();
        }
        self.counter += 1;
        self.history.push_back(
            json!({"seq":self.counter,"device":id,"event":action,"topic":topic,"bytes":n}),
        );
    }
    pub fn status(&mut self) -> Value {
        self.prune();
        let sessions = self
            .sessions
            .iter()
            .map(|(id, s)| {
                json!({"device":id,"online":s.link.is_some(),"clean":s.clean,
            "pending":s.saved.pending.len(),"filters":s.saved.subscriptions})
            })
            .collect::<Vec<_>>();
        json!({"snapshot":self.checkpoint.is_some(),"sessions":sessions,"retained":self.retained.keys().collect::<Vec<_>>(),"events":self.history})
    }
    pub fn checkpoint(&mut self) {
        self.prune();
        self.checkpoint = Some(Checkpoint {
            retained: self.retained.clone(),
            sessions: self
                .sessions
                .iter()
                .filter(|(_, s)| !s.clean)
                .map(|(id, s)| (id.clone(), s.saved.clone()))
                .collect(),
        });
    }
    pub fn purge(&mut self) {
        self.sessions.clear();
        self.credentials.clear();
        self.retained.clear();
        self.history.clear();
    }
    pub fn restore(&mut self, ttl: Duration) -> Result<()> {
        if self.checkpoint.is_none() {
            return Err(OFF);
        }
        self.purge();
        let c = self.checkpoint.as_ref().unwrap();
        self.retained = c.retained.clone();
        for (id, saved) in &c.sessions {
            self.sessions.insert(
                id.clone(),
                Session {
                    saved: saved.clone(),
                    expires: Some(Instant::now() + ttl),
                    ..Default::default()
                },
            );
        }
        Ok(())
    }
    pub fn current(&self, id: &str, epoch: u64) -> bool {
        self.sessions
            .get(id)
            .and_then(|s| s.link.as_ref())
            .is_some_and(|l| l.epoch == epoch)
    }
    // A queued offline message has never been sent. Only a retry sets DUP.
    pub fn sending(&mut self, id: &str, epoch: u64, pid: u16) -> Result<bool> {
        if !self.current(id, epoch) {
            return Err(OFF);
        }
        if pid == 0 {
            return Ok(false);
        }
        let saved = &mut self.sessions.get_mut(id).ok_or(OFF)?.saved;
        if !saved.pending.iter().any(|(n, _)| *n == pid) {
            return Err(BAD);
        }
        Ok(!saved.attempted.insert(pid))
    }
    pub fn login(
        &mut self,
        user: &Login,
        tx: mpsc::Sender<Out>,
        epoch: u64,
        ttl: Duration,
    ) -> Result<(bool, VecDeque<Out>)> {
        if self.credentials.get(&user.device) != Some(&user.pass) {
            return Err(DENY);
        }
        self.prune();
        let id = &user.device;
        if let Some(link) = self.sessions.get(id).and_then(|s| s.link.as_ref()) {
            self.depart(id, link.epoch, false, ttl);
        }
        if user.clean {
            self.sessions.remove(id);
        }
        let resumed = self.sessions.contains_key(id);
        let s = self.sessions.entry(id.clone()).or_default();
        s.clean = user.clean;
        s.expires = None;
        s.link = Some(Link {
            epoch,
            tx,
            will: user.will.clone(),
        });
        let replay = s.saved.pending.clone();
        self.note(
            id,
            if resumed { "resumed" } else { "connected" },
            "",
            replay.len(),
        );
        Ok((resumed, replay))
    }
    pub fn depart(&mut self, id: &str, epoch: u64, graceful: bool, ttl: Duration) {
        if !self.current(id, epoch) {
            return;
        }
        let s = self.sessions.get_mut(id).unwrap();
        let line = s.link.take().unwrap();
        if s.clean {
            self.sessions.remove(id);
        } else {
            s.expires = Some(Instant::now() + ttl)
        }
        self.note(
            id,
            if graceful {
                "disconnected"
            } else {
                "interrupted"
            },
            "",
            0,
        );
        if !graceful
            && let Some(will) = line.will
            && self.publish(id, will, "will").is_err()
        {
            self.note(id, "will_blocked", "", 0)
        }
    }
    fn publish(&mut self, id: &str, msg: Message, event: &str) -> Result<()> {
        self.prune();
        if msg.retain
            && !msg.text.is_empty()
            && self.retained.len() >= 16
            && !self.retained.contains_key(&msg.topic)
        {
            return Err(BUSY);
        }
        // Reserve every recipient before changing retained state or acknowledging a publisher.
        for session in self.sessions.values() {
            if let Some(qos) = session.saved.delivery(&msg)
                && !session.capacity(qos)
            {
                return Err(BUSY);
            }
        }
        if msg.retain {
            if msg.text.is_empty() {
                self.retained.remove(&msg.topic);
            } else {
                self.retained.insert(msg.topic.clone(), msg.clone());
            }
        }
        self.note(id, event, &msg.topic, msg.text.len());
        for session in self.sessions.values_mut() {
            if let Some(qos) = session.saved.delivery(&msg) {
                session.deliver(msg.clone(), qos, false)?
            }
        }
        Ok(())
    }
    pub fn apply(
        &mut self,
        rule: &Rule,
        epoch: u64,
        tag: u8,
        data: &[u8],
    ) -> Result<Option<(u8, Vec<u8>)>> {
        let id = rule.id.as_str();
        if !self.current(id, epoch) {
            return Err(OFF);
        }
        let mut c = wire::Cursor(data);
        let session = self.sessions.get_mut(id).ok_or(OFF)?;
        match tag {
            0x30..=0x3f => {
                let (msg, pid) = Message::decode(tag, data)?;
                if !rule.permits(&msg.topic, true) {
                    return Err(DENY);
                }
                self.publish(
                    id,
                    msg,
                    if tag & 8 == 0 {
                        "published"
                    } else {
                        "duplicate"
                    },
                )?;
                Ok(pid.map(|n| (0x40, n.to_be_bytes().to_vec())))
            }
            0x40 => {
                let pid = c.pid()?;
                c.finish()?;
                if !session.saved.attempted.remove(&pid) {
                    return Err(BAD);
                }
                let pending = &mut session.saved.pending;
                let at = pending.iter().position(|(i, _)| *i == pid).ok_or(BAD)?;
                pending.remove(at);
                self.note(id, "acknowledged", "", 0);
                Ok(None)
            }
            0x82 | 0xa2 => {
                let pid = c.pid()?;
                let mut subs = session.saved.subscriptions.clone();
                let mut response = pid.to_be_bytes().to_vec();
                let mut fresh = Vec::new();
                let mut count = 0;
                while !c.0.is_empty() {
                    let f = c.string()?;
                    count += 1;
                    if !wire::topic(&f, true) || count > 8 {
                        return Err(BAD);
                    }
                    if tag == 0xa2 {
                        subs.remove(&f);
                        continue;
                    }
                    let q = c.byte()?;
                    if q > 2 {
                        return Err(BAD);
                    }
                    if q == 2 || !rule.permits(&f, false) {
                        response.push(0x80);
                        continue;
                    }
                    response.push(q);
                    subs.insert(f.clone(), q);
                    fresh.push((f, q));
                }
                if count == 0 || subs.len() > 8 {
                    return Err(BAD);
                }
                let rows = self
                    .retained
                    .values()
                    .filter_map(|m| {
                        fresh
                            .iter()
                            .filter(|(f, _)| wire::matches(f, &m.topic))
                            .map(|(_, q)| (*q).min(m.qos))
                            .max()
                            .map(|q| (m.clone(), q))
                    })
                    .collect::<Vec<_>>();
                if rows.len() > session.link.as_ref().unwrap().tx.capacity()
                    || rows.iter().filter(|(_, q)| *q == 1).count() + session.saved.pending.len()
                        > FLIGHT
                {
                    return Err(BUSY);
                }
                session.saved.subscriptions = subs;
                for (m, q) in rows {
                    session.deliver(m, q, true)?
                }
                self.note(
                    id,
                    if tag == 0x82 {
                        "subscribe"
                    } else {
                        "unsubscribe"
                    },
                    "",
                    count,
                );
                Ok(Some((if tag == 0x82 { 0x90 } else { 0xb0 }, response)))
            }
            0xc0 if data.is_empty() => Ok(Some((0xd0, vec![]))),
            _ => Err(BAD),
        }
    }
}
