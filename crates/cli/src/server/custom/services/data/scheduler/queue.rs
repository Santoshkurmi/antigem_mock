use super::*;

impl Job {
    fn new(kind: String, timing: Timing, depends: Vec<String>, now: u64) -> Result<Self> {
        timing.validate()?;
        Ok(Self {
            kind,
            state: "pending".into(),
            revision: 0,
            created: now,
            due: now.saturating_add(timing.delay_ms),
            deadline: now.saturating_add(timing.deadline_ms),
            timing,
            depends,
            attempt: 0,
            total: 0,
            completed: 0,
            skipped: 0,
            work: 0,
            explanation: String::new(),
            delivery: None,
            event: None,
        })
    }
    pub(super) fn terminal(&self) -> bool {
        matches!(
            self.state.as_str(),
            "complete" | "compensated" | "dead_letter" | "cancelled" | "quarantine"
        )
    }
    fn retry(&mut self, now: u64) -> (&'static str, &'static str) {
        let due = now.saturating_add(
            self.timing
                .backoff_ms
                .saturating_mul(1u64 << self.attempt.saturating_sub(1).min(6)),
        );
        if self.attempt >= self.timing.attempts || due >= self.deadline {
            ("dead_letter", "attempts_exhausted")
        } else {
            self.due = due;
            ("retry_wait", "retry_scheduled")
        }
    }
    fn transition(&mut self, state: &str, reason: &str) {
        self.revision += 1;
        self.state = state.into();
        self.explanation = reason.into()
    }
    fn tick(
        &mut self,
        now: u64,
        ready: bool,
        blocked: bool,
        expired: bool,
    ) -> Option<(&'static str, &'static str)> {
        if self.terminal() {
            return None;
        }
        if now >= self.deadline || expired {
            return Some(if self.state == "delivering" {
                ("quarantine", "uncertain_delivery")
            } else if expired {
                ("dead_letter", "subscription_expired")
            } else {
                ("dead_letter", "deadline_missed")
            });
        }
        if blocked {
            return Some(("dead_letter", "dependency_failed"));
        }
        if !ready || now < self.due {
            return None;
        }
        match self.state.as_str() {
            "pending" | "retry_wait" if self.delivery.is_some() => {
                Some(("ready", "grant_required"))
            }
            "pending" | "retry_wait" => {
                if self.state == "pending" && self.timing.every_ms > 0 {
                    let remaining = self
                        .timing
                        .repetitions
                        .saturating_sub(self.completed + self.skipped + 1);
                    let missed =
                        ((now - self.due) / self.timing.every_ms).min(u64::from(remaining)) as u8;
                    self.skipped += missed;
                }
                self.total += 1;
                self.attempt += 1;
                self.due = now.saturating_add(self.timing.duration_ms);
                Some(("running", "started"))
            }
            "running" => {
                if self.total <= u32::from(self.timing.fail_first) {
                    return Some(self.retry(now));
                }
                self.work += 1;
                self.completed += 1;
                if self.completed + self.skipped >= self.timing.repetitions {
                    Some(("complete", "synthetic_effect"))
                } else {
                    self.attempt = 0;
                    self.due = self
                        .created
                        .saturating_add(self.timing.delay_ms)
                        .saturating_add(
                            u64::from(self.completed + self.skipped) * self.timing.every_ms,
                        );
                    Some(("pending", "next_occurrence"))
                }
            }
            _ => None,
        }
    }
    fn view(&self, id: &str) -> Value {
        json!({"id":id,"kind":self.kind,"state":self.state,"reason":self.explanation,"revision":self.revision,
            "due":self.due,"deadline":self.deadline,"depends":self.depends,"attempt":self.attempt,"attempts":self.total,
            "completed":self.completed,"skipped":self.skipped,"repetitions":self.timing.repetitions,"effects":self.work,
            "event":self.event,"terminal":self.terminal(),"delivery":self.delivery.as_ref().map(|d|json!({
                "id":d.id,"subscription":d.subscription,"target":d.target,"event":d.event,"attempt":d.attempt,"transport":d.transport}))})
    }
}

impl Queue {
    pub fn empty(&self) -> bool {
        self.policy.is_empty()
    }
    pub fn verify(&self) -> Result<()> {
        if self.items.len() > MAX
            || self.subscriptions.len() > 16
            || self.history.len() > 256
            || self.inbound.len() > 16
        {
            return Err(CAPACITY);
        }
        for (id, job) in &self.items {
            if !safe(id)
                || !safe(&job.kind)
                || job.total > 1024
                || job.timing.repetitions > 24
                || job.completed > job.timing.repetitions
                || job.skipped > 24
                || job.completed + job.skipped > job.timing.repetitions
                || job.depends.len() > 16
                || job.attempt > 6
                || !matches!(
                    job.state.as_str(),
                    "pending"
                        | "running"
                        | "ready"
                        | "delivering"
                        | "retry_wait"
                        | "complete"
                        | "cancelled"
                        | "dead_letter"
                        | "compensated"
                        | "quarantine"
                )
            {
                return Err(INVALID);
            }
            job.timing.validate()?;
            if let Some(d) = &job.delivery {
                if !safe(&d.target)
                    || !safe(&d.id)
                    || !safe(&d.subscription)
                    || !safe(&d.event)
                    || d.data.to_string().len() > 8192
                {
                    return Err(INVALID);
                }
                files::screen(&d.data)?;
            }
        }
        for stream in self.inbound.values() {
            if stream.seen.len() > 128 {
                return Err(CAPACITY);
            }
        }
        Ok(())
    }
    fn note(&mut self, id: &str, now: u64) {
        self.serial += 1;
        self.version += 1;
        if self.history.len() >= 256 {
            self.history.pop_front();
        }
        let job = &self.items[id];
        self.history.push_back(json!({"sequence":self.serial,"id":id,"state":job.state,"at":now,"reason":job.explanation,
            "attempt":job.attempt,"effects":job.work,"completed":job.completed}));
    }
    fn change(&mut self, id: &str, state: &str, reason: &str, now: u64) {
        self.items.get_mut(id).unwrap().transition(state, reason);
        self.note(id, now)
    }
    fn insert(&mut self, id: &str, job: Job, now: u64) -> Result<()> {
        if self.items.len() >= MAX {
            return Err(CAPACITY);
        }
        if self.items.contains_key(id) {
            return Err(DUPLICATE);
        }
        if !safe(id)
            || !safe(&job.kind)
            || job.depends.len() > 16
            || job.depends.iter().any(|dep| !self.items.contains_key(dep))
        {
            return Err(INVALID);
        }
        self.items.insert(id.into(), job);
        self.note(id, now);
        Ok(())
    }
    fn expired(&self, job: &Job, now: u64) -> bool {
        job.delivery.as_ref().is_some_and(|d| {
            self.subscriptions
                .get(&d.subscription)
                .is_none_or(|s| !s.enabled || s.expires <= now)
        })
    }
    pub fn tick(&mut self, now: u64) {
        if self.drained {
            return;
        }
        let mut budget = 64;
        for _ in 0..4 {
            let before = self.version;
            for id in self.items.keys().cloned().collect::<Vec<_>>() {
                let job = &self.items[&id];
                let ready = job
                    .depends
                    .iter()
                    .all(|dep| self.items.get(dep).is_some_and(|j| j.state == "complete"));
                let blocked = job.depends.iter().any(|dep| {
                    self.items
                        .get(dep)
                        .is_none_or(|j| j.terminal() && j.state != "complete")
                });
                let expired = self.expired(job, now);
                if let Some((state, reason)) = self
                    .items
                    .get_mut(&id)
                    .unwrap()
                    .tick(now, ready, blocked, expired)
                {
                    self.change(&id, state, reason, now);
                    budget -= 1;
                    if budget == 0 {
                        return;
                    }
                }
            }
            if self.version == before {
                return;
            }
        }
    }
    pub fn recover(&mut self, now: u64, copy: bool) -> bool {
        let prior = self.version;
        for id in self.items.keys().cloned().collect::<Vec<_>>() {
            let job = &self.items[&id];
            if job.state == "delivering" {
                self.change(&id, "quarantine", "interrupted_delivery", now)
            } else if copy && !job.terminal() {
                self.change(&id, "quarantine", "restored_copy", now)
            }
        }
        if copy && !self.empty() {
            self.drained = true;
            for sub in self.subscriptions.values_mut() {
                sub.enabled = false
            }
            self.version += 1
        }
        self.version != prior
    }
    pub fn capture(
        &mut self,
        rules: &Rules,
        scope: &ScopeId,
        group: &Value,
        generation: u64,
        now: u64,
    ) -> Result<()> {
        let sequence = group["sequence"].as_u64().ok_or(INVALID)?;
        if self.cursor >= sequence || self.drained {
            return Ok(());
        }
        self.cursor = sequence;
        if self.policy.is_empty() {
            self.policy = rules.digest.clone()
        }
        if self.policy != rules.digest {
            return Err(STALE);
        }
        let Some(messages) = group["messages"].as_array() else {
            return Ok(());
        };
        for (index, msg) in messages.iter().enumerate() {
            let event = msg["name"].as_str().ok_or(INVALID)?;
            let Some((rule, schema)) = rules.events.get(event) else {
                continue;
            };
            let data = &msg["data"];
            if data.to_string().len() > 8192 || !schema.validate(data, "", 1)?.is_empty() {
                return Err(CONSTRAINT);
            }
            files::screen(data)?;
            let marker = format!(
                "event-{}",
                &hash(
                    json!([
                        rules.digest,
                        scope,
                        generation,
                        sequence,
                        index,
                        event,
                        data
                    ])
                    .to_string()
                    .as_bytes()
                )[..24]
            );
            let mut job = Job::new(rule.task.clone(), rule.timing.clone(), vec![], now)?;
            job.event = Some(marker.clone());
            self.insert(&marker, job, now)?;
            if event == "upload_attached" {
                let name = data["asset"].as_str().filter(|v| safe(v)).ok_or(INVALID)?;
                self.uploads.insert(name.into(), marker.clone());
            }
            for (name, sub) in self.subscriptions.clone() {
                if !sub.enabled || sub.event != event || sub.expires <= now {
                    continue;
                }
                let id = format!(
                    "delivery-{}",
                    &hash(json!([marker, name]).to_string().as_bytes())[..24]
                );
                let timing = Timing {
                    deadline_ms: sub.expires.saturating_sub(now).clamp(1, 604800000),
                    ..Timing::default()
                };
                let mut hook = Job::new("callback".into(), timing, vec![], now)?;
                hook.event = Some(marker.clone());
                hook.delivery = Some(Delivery {
                    id: id.clone(),
                    subscription: name,
                    target: sub.target,
                    event: event.into(),
                    data: data.clone(),
                    attempt: 0,
                    transport: None,
                });
                self.insert(&id, hook, now)?;
            }
        }
        Ok(())
    }
}

impl Queue {
    pub fn view(&self, now: u64) -> Value {
        json!({"version":self.version,"now":now,"drained":self.drained,"cursor":self.serial,
            "jobs":self.items.iter().map(|(id,j)|j.view(id)).collect::<Vec<_>>(),
            "history":self.history,"subscriptions":self.subscriptions.iter().map(|(id,v)|json!({"id":id,
                "event":v.event,"target":v.target,"expires":v.expires,"active":v.enabled&&v.expires>now})).collect::<Vec<_>>(),
            "incoming":self.inbound.iter().map(|(name,v)|(name,json!({"applied":v.position,"pending":v.seen.len().saturating_sub(v.position as usize)}))).collect::<BTreeMap<_,_>>()})
    }
    fn command(&mut self, task: Task, rules: &Rules, now: u64) -> Result<()> {
        match task {
            Task::Enqueue {
                id,
                kind,
                timing,
                depends,
            } => {
                if self.drained || kind == "callback" || kind == "inbound" {
                    return Err(INACTIVE);
                }
                let job = Job::new(kind, timing, depends, now)?;
                self.insert(&id, job, now)?
            }
            Task::Subscribe {
                id,
                event,
                target,
                ttl_ms,
            } => {
                if self.drained
                    || !safe(&id)
                    || !safe(&target)
                    || !rules.events.contains_key(&event)
                    || !(1..=86400000).contains(&ttl_ms)
                {
                    return Err(INVALID);
                }
                if self.subscriptions.len() >= 16 {
                    return Err(CAPACITY);
                }
                if self.subscriptions.contains_key(&id) {
                    return Err(DUPLICATE);
                }
                self.subscriptions.insert(
                    id,
                    Subscription {
                        event,
                        target,
                        expires: now.saturating_add(ttl_ms),
                        enabled: true,
                    },
                );
                self.version += 1
            }
            Task::Unsubscribe { id } => {
                self.subscriptions.get_mut(&id).ok_or(MISSING)?.enabled = false;
                self.version += 1;
                self.tick(now)
            }
            Task::Cancel { id } => {
                let job = self.items.get(&id).filter(|j| !j.terminal()).ok_or(STALE)?;
                if job.state == "delivering" {
                    self.change(&id, "quarantine", "cancelled_after_send", now)
                } else {
                    self.change(&id, "cancelled", "operator", now)
                }
            }
            Task::Retry { id } => {
                let j = self
                    .items
                    .get(&id)
                    .filter(|j| j.state == "dead_letter" && j.total < 128)
                    .ok_or(STALE)?;
                if self.expired(j, now) || self.drained {
                    return Err(DEADLINE);
                }
                let job = self.items.get_mut(&id).unwrap();
                job.attempt = 0;
                job.due = now;
                job.deadline = now.saturating_add(job.timing.deadline_ms);
                self.change(&id, "pending", "manual_retry", now);
            }
            Task::Reconcile { id, outcome } => {
                let job = self
                    .items
                    .get(&id)
                    .filter(|j| j.state == "quarantine")
                    .ok_or(STALE)?;
                match outcome.as_str() {
                    "acknowledged" if job.delivery.is_some() => {
                        let j = self.items.get_mut(&id).unwrap();
                        j.completed = 1;
                        j.work = 1;
                        self.change(&id, "complete", "verified_receipt", now)
                    }
                    "not_delivered" => self.change(&id, "dead_letter", "verified_absent", now),
                    "abandon" => self.change(&id, "cancelled", "abandoned", now),
                    _ => return Err(INVALID),
                }
            }
            Task::Compensate { id } => {
                let job = self
                    .items
                    .get_mut(&id)
                    .filter(|j| j.state == "complete" && j.delivery.is_none() && j.work > 0)
                    .ok_or(STALE)?;
                job.work = 0;
                self.change(&id, "compensated", "synthetic_effect_reversed", now)
            }
            Task::Drain {} => {
                self.drained = true;
                self.version += 1;
                for id in self.items.keys().cloned().collect::<Vec<_>>() {
                    let job = &self.items[&id];
                    if job.state == "delivering" {
                        self.change(&id, "quarantine", "drained_delivery", now)
                    } else if !job.terminal() {
                        self.change(&id, "cancelled", "drained", now)
                    }
                }
                for sub in self.subscriptions.values_mut() {
                    sub.enabled = false
                }
            }
            Task::Resume {} if self.drained => {
                self.drained = false;
                self.version += 1
            }
            Task::Resume {} => return Err(STALE),
            Task::Tick {} => self.tick(now),
            Task::Prune { id } => {
                if !self
                    .items
                    .get(&id)
                    .is_some_and(|j| j.terminal() && j.state != "quarantine")
                    || self.items.values().any(|j| j.depends.contains(&id))
                {
                    return Err(STALE);
                }
                self.items.remove(&id);
                self.uploads.retain(|_, value| value != &id);
                self.version += 1
            }
        }
        Ok(())
    }
    fn receive(
        &mut self,
        topic: String,
        input: Callback,
        rules: &Rules,
        now: u64,
    ) -> Result<Value> {
        if self.drained {
            return Err(INACTIVE);
        }
        let contract = rules.inbox.get(&topic).ok_or(MISSING)?;
        files::screen(&input.data)?;
        if !safe(&input.id)
            || input.sequence == 0
            || input.data.to_string().len() > 4096
            || !contract.validate(&input.data, "", 1)?.is_empty()
        {
            return Err(CONSTRAINT);
        }
        let stream = self.inbound.entry(topic.clone()).or_default();
        let digest = hash(
            json!([topic, input.sequence, input.data])
                .to_string()
                .as_bytes(),
        );
        if let Some(prior) = stream.seen.get(&input.id) {
            if digest != prior.digest {
                return Err(DUPLICATE);
            }
            return Ok(json!({"ack":input.id,"duplicate":true,"applied":stream.position}));
        }
        if input.sequence <= stream.position
            || stream.seen.values().any(|v| v.sequence == input.sequence)
        {
            return Err(DUPLICATE);
        }
        if stream.seen.len() >= 128 || input.sequence > stream.position + 16 {
            return Err(CAPACITY);
        }
        stream.seen.insert(
            input.id.clone(),
            Received {
                sequence: input.sequence,
                digest,
                value: input.data,
            },
        );
        self.version += 1;
        let mut released = vec![];
        while let Some((id, item)) = stream
            .seen
            .iter()
            .find(|(_, v)| v.sequence == stream.position + 1)
        {
            stream.position = item.sequence;
            released.push((id.clone(), item.sequence));
        }
        let position = stream.position;
        for (id, seq) in &released {
            let name = format!(
                "in-{}",
                &hash(json!([topic, id, seq]).to_string().as_bytes())[..24]
            );
            let mut job = Job::new("inbound".into(), Timing::default(), vec![], now)?;
            job.event = Some(id.clone());
            job.completed = 1;
            job.work = 1;
            job.transition("complete", "accepted_in_order");
            self.insert(&name, job, now)?;
        }
        Ok(json!({"ack":input.id,"duplicate":false,"applied":position,"released":released}))
    }
    pub fn replay(&self, id: &str) -> Result<Value> {
        let job = self.items.get(id).ok_or(MISSING)?;
        Ok(json!({"job":job.view(id),"sent":false,
            "payload":job.delivery.as_ref().map(|d|json!({"id":d.id,"event":d.event,"source":job.event,"data":d.data})),
            "progress":self.history.iter().filter(|v|v["id"]==id).collect::<Vec<_>>()}))
    }
    pub(in crate::server::custom::services::data) fn apply(
        &mut self,
        action: Action,
        rules: &Rules,
        now: u64,
    ) -> Result<Value> {
        if !self.compatible(rules) {
            return Err(STALE);
        }
        self.policy = rules.digest.clone();
        if !matches!(action, Action::Finish { .. } | Action::Replay { .. }) {
            self.tick(now)
        }
        match action {
            Action::Poll => (),
            Action::Change { version, task } => {
                if version != self.version {
                    return Err(STALE);
                }
                self.command(task, rules, now)?;
            }
            Action::Receive { topic, callback } => {
                return self.receive(topic, callback, rules, now);
            }
            Action::Dispatch { version, id } => {
                if version != self.version || self.drained {
                    return Err(STALE);
                }
                let job = self
                    .items
                    .get_mut(&id)
                    .filter(|v| v.state == "ready" && v.deadline > now)
                    .ok_or(STALE)?;
                let delivery = job.delivery.as_mut().ok_or(INVALID)?;
                delivery.attempt += 1;
                delivery.transport = None;
                job.total += 1;
                job.attempt += 1;
                self.change(&id, "delivering", "transport_reserved", now)
            }
            Action::Finish {
                id,
                attempt,
                transport,
                state,
            } => {
                let expired = self
                    .items
                    .get(&id)
                    .is_some_and(|j| self.expired(j, now) || j.deadline <= now);
                let job = self
                    .items
                    .get_mut(&id)
                    .filter(|v| v.state == "delivering")
                    .ok_or(STALE)?;
                let d = job
                    .delivery
                    .as_mut()
                    .filter(|d| d.attempt == attempt)
                    .ok_or(STALE)?;
                d.transport = transport;
                let (next, reason) = match state {
                    _ if expired => ("quarantine", "ack_after_expiry"),
                    "acknowledged" => {
                        job.work = 1;
                        job.completed = 1;
                        ("complete", "acknowledged")
                    }
                    "unsent" => {
                        job.attempt = job.attempt.saturating_sub(1);
                        ("ready", "review_required")
                    }
                    "declined" => job.retry(now),
                    _ => ("quarantine", "uncertain_delivery"),
                };
                self.change(&id, next, reason, now)
            }
            Action::Replay { id } => return self.replay(&id),
        }
        Ok(self.view(now))
    }
}

impl Queue {
    pub fn compatible(&self, rules: &Rules) -> bool {
        self.empty() || self.policy == rules.digest || self.drained
    }
    pub fn upload_id(&self, name: &str) -> Result<&str> {
        self.uploads.get(name).map(String::as_str).ok_or(STALE)
    }
    pub fn drained(&self) -> bool {
        self.drained
    }
    pub fn version(&self) -> u64 {
        self.version
    }
}
