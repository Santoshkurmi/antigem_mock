use super::*;
use files::{AMBIGUOUS, CHANGED, Identity, Target, key, read, write};
use std::fs::File;

fn now() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Permit {
    run: String,
    actor: String,
    review: String,
    index: usize,
    revision: u64,
    request: String,
    root: Identity,
    pub parent: Identity,
    pub file: Identity,
    expires_ms: u64,
}
impl Permit {
    fn ledger_name(&self, kind: &str) -> String {
        format!("{:02}.{kind}", self.index)
    }
    fn verify(&self, tree: &File, ledger: &File, req: &Request) -> Result<()> {
        if key(tree)? != self.root
            || self.revision != req.revision
            || self.request != hash(req)
            || read(ledger, "workspace")?
                != json!({"plan":self.review,"run":self.run,"root":self.root})
            || read(ledger, &self.ledger_name("grant"))? != json!(self)
        {
            return Err(CHANGED);
        }
        if self.index != 0 {
            let previous = read(ledger, &format!("{:02}.result", self.index - 1))?;
            if previous["revision"] != self.revision || previous["run"] != self.run {
                return Err(CHANGED);
            }
        }
        Ok(())
    }
    fn live(&self, ledger: &File) -> Result<()> {
        if now() >= self.expires_ms {
            return Err(Diagnostic("workspace_grant_expired"));
        }
        match read(ledger, &self.ledger_name("revoke")) {
            Err(CHANGED) => Ok(()),
            _ => Err(Diagnostic("workspace_grant_revoked")),
        }
    }
    fn receipt(&self, req: &Request, after: Identity) -> Value {
        json!({"id":req.step.id,"run":self.run,"actor":self.actor,"path":req.step.path,
            "action":req.step.action,"request":self.request,"grant":hash(self),"real_file":true,
            "before":req.pre,"after":req.post,"target":self.file,"postimage":after,
            "revision":self.revision+u64::from(req.step.action!=Action::AssertText)})
    }
    fn observe(&self, root: &File, ledger: &File, req: &Request, recovery: bool) -> Result<Value> {
        let observed = Target::open(root, &req.step.path).map_err(|_| AMBIGUOUS)?;
        if key(&observed.parent)? != self.parent {
            return Err(AMBIGUOUS);
        }
        let current = key(&observed.handle)?;
        let intent = read(ledger, &self.ledger_name("intent")).map_err(|_| AMBIGUOUS)?;
        if intent != json!({"grant":hash(self),"before":req.pre,"after":req.post}) {
            return Err(AMBIGUOUS);
        }
        if recovery
            && observed.hash == req.pre
            && current == self.file
            && req.step.action != Action::AssertText
        {
            return Err(Diagnostic("interrupted_before_commit"));
        }
        let staged = read(ledger, &self.ledger_name("ready")).map_err(|_| AMBIGUOUS)?;
        if observed.hash != req.post || staged != json!(current) {
            return Err(AMBIGUOUS);
        }
        let expected = self.receipt(req, current);
        let tag = self.ledger_name("result");
        let source = match read(ledger, &tag) {
            Ok(value) if value == expected => "journal",
            Err(CHANGED) => {
                write(ledger, &tag, &expected).map_err(|_| AMBIGUOUS)?;
                if recovery { "postimage" } else { "worker" }
            }
            _ => return Err(AMBIGUOUS),
        };
        Ok(
            json!({"receipt":expected,"verified":true,"recovered":recovery,"evidence":source,"attempts":1}),
        )
    }
}

fn stop() -> Result<Value> {
    // Inject an abrupt process exit. The supervisor stays alive to reconcile.
    let _ = rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::KILL);
    std::process::exit(78)
}
pub(super) fn perform(input: Value, recovery: bool) -> Result<Value> {
    let permit: Permit = typed(input["grant"].clone())?;
    let plan: Plan = typed(input["plan"].clone())?;
    if permit.actor != plan.actor || permit.review != hash(&plan) {
        return Err(BAD);
    }
    let all = plan.review()?;
    let req = all.get(permit.index).ok_or(BAD)?;
    let (tree, ledger) = files::roots()?;
    permit.verify(&tree, &ledger, req)?;
    if recovery {
        return permit.observe(&tree, &ledger, req, true);
    }
    permit.live(&ledger)?;
    let original = Target::open(&tree, &req.step.path)?;
    original.before(&permit, req)?;
    // Intent is committed before creating any replacement.
    write(
        &ledger,
        &permit.ledger_name("intent"),
        &json!({"grant":hash(&permit),"before":req.pre,"after":req.post}),
    )?;
    if req.step.action == Action::AssertText && digest(req.replacement.as_bytes()) != original.hash
    {
        return Err(Diagnostic("assertion_failed"));
    }
    original.inject(&tree, req)?;
    let new = if req.step.action == Action::AssertText {
        key(&original.handle)?
    } else {
        original.stage(&req.replacement)?
    };
    write(&ledger, &permit.ledger_name("ready"), &json!(new))?;
    if req.step.fault == Fault::Interrupt {
        return stop();
    }
    if req.step.fault == Fault::Revoke {
        write(&ledger, &permit.ledger_name("revoke"), &json!(true))?
    }
    let (current, records) = files::roots()?;
    permit.verify(&current, &records, req)?;
    Target::open(&current, &req.step.path)?.before(&permit, req)?;
    permit.live(&records)?;
    if req.step.action != Action::AssertText {
        original.commit(new)?
    }
    match req.step.fault {
        Fault::LostReceipt => return stop(),
        Fault::Ambiguous => {
            original.make_ambiguous()?;
            return stop();
        }
        _ => (),
    }
    let value = permit.observe(&tree, &ledger, req, false)?;
    if req.step.fault == Fault::LostAck {
        return stop();
    }
    Ok(value)
}
pub(super) fn supervise(input: Value) -> Result<Value> {
    if input["probe"] == true {
        let p = sandbox::child("probe", &json!({}))?;
        return Ok(json!({"ready":p["value"]["ready"],"boundary":p["boundary"]}));
    }
    let plan: Plan = typed(input["plan"].clone())?;
    let review = hash(&plan);
    let requests = plan.review()?;
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|_| HOST)?;
    let run = digest(&nonce);
    let (tree, ledger) = files::initialize(&plan, &run)?;
    let mut reports = vec![];
    let mut boundary = Value::Null;
    let mut revision = 1u64;
    let mut outcome = "completed";
    let mut final_state = plan.files.clone();
    for (index, req) in requests.iter().enumerate() {
        if input["cancel"] == req.step.id || req.step.fault == Fault::Cancel {
            outcome = "canceled";
            break;
        }
        if input["requests"][index]
            != json!({"actor":plan.actor,"id":req.step.id,"request":hash(req)})
            || req.revision != revision
        {
            return Err(CHANGED);
        }
        let target = Target::open(&tree, &req.step.path)?;
        if target.hash != req.pre {
            return Err(CHANGED);
        }
        let grant = Permit {
            review: review.clone(),
            run: run.clone(),
            actor: plan.actor.clone(),
            index,
            revision,
            request: hash(req),
            root: key(&tree)?,
            parent: key(&target.parent)?,
            file: key(&target.handle)?,
            expires_ms: now()
                + if req.step.fault == Fault::Expire {
                    0
                } else {
                    5000
                },
        };
        write(&ledger, &grant.ledger_name("grant"), &json!(grant))?;
        let command = json!({"plan":plan,"grant":grant});
        let result = match sandbox::child("perform", &command) {
            Ok(answer) => answer,
            Err(_) => sandbox::child("recover", &command).map_err(|_| AMBIGUOUS)?,
        };
        boundary = result["boundary"].clone();
        if result["boundary"]["seccomp"] != true {
            return Err(HOST);
        }
        if let Some(e) = result["error"].as_str() {
            outcome = match e {
                "ambiguous_delivery" => "ambiguous_delivery",
                "interrupted_before_commit" => "interrupted_before_commit",
                "workspace_grant_revoked" => "revoked",
                "workspace_grant_expired" => "expired",
                "unsafe_workspace_entry" => "link_refused",
                "workspace_permission_changed" => "permission_changed",
                "workspace_identity_changed" => "stale_target",
                "workspace_full" => "disk_full",
                "assertion_failed" => "assertion_failed",
                _ => "worker_stopped_unverified",
            };
            break;
        }
        let value = &result["value"];
        let post = Target::open(&tree, &req.step.path)?;
        if post.hash != req.post
            || value["verified"] != true
            || value["receipt"] != grant.receipt(req, key(&post.handle)?)
            || read(&ledger, &grant.ledger_name("result"))? != value["receipt"]
        {
            return Err(AMBIGUOUS);
        }
        if req.step.action != Action::AssertText {
            revision += 1;
            final_state.insert(req.step.path.clone(), req.replacement.clone());
        }
        reports.push(value.clone());
    }
    let mut files = vec![];
    for (path, initial) in &plan.files {
        let post = Target::open(&tree, path).ok().map(|v| v.hash);
        if outcome == "completed"
            && post.as_deref() != Some(digest(final_state[path].as_bytes()).as_str())
        {
            return Err(AMBIGUOUS);
        }
        files.push(json!({"path":path,"before":digest(initial.as_bytes()),"after":post}))
    }
    Ok(
        json!({"schema":"antigem.workspace-report/v1","worker_boundary":boundary,"complete":outcome=="completed","outcome":outcome,"revision":revision,
       "files":files,"reports":reports,"run":run,"reexecutions":0,"external_commands":0}),
    )
}
