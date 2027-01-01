//! Local Git access is explicit and confined to a launch-selected repository.
//! Never accept executable options, environment variables or paths from a draft.
use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};
mod bridge;
mod compare;
mod host;
mod index;
mod portable;
mod sync;
const UNSAFE: Diagnostic = Diagnostic("git_policy");
const HOOK: Diagnostic = Diagnostic("git_hook_present");
const IO: Diagnostic = Diagnostic("git_unavailable");
const CONFLICT: Diagnostic = Diagnostic("git_conflict");
const EMPTY: &str = "0000000000000000000000000000000000000000";
type Files = BTreeMap<String, String>;

pub(in crate::server) struct Host {
    root: PathBuf,
    key: (u64, u64),
    prefix: String,
    scope: String,
    desk: Mutex<Desk>,
    profile: Option<bridge::Profile>,
}
#[derive(Default)]
struct Desk {
    plan: Option<Proposal>,
    receipt: Option<Value>,
    sync: sync::Session,
}
struct Proposal {
    opts: Options,
    prior: Files,
    export: portable::Export,
    branch: String,
    base: String,
    changed: BTreeSet<String>,
    id: String,
    staged: Option<index::Stage>,
}
impl Proposal {
    fn view(&self) -> Value {
        let paths=self.changed.iter().map(|path|{
            let a=self.prior.get(path);
            let b=self.export.files.get(path);
            json!({"path":path,"change":match(a,b){(None,_)=>"add",(_,None)=>"remove",_=>"modify"},
                "before":a.map(|s|hash(s.as_bytes())),"after":b.map(|s|hash(s.as_bytes())),"bytes":b.map_or(0,String::len)})
        }).collect::<Vec<_>>();
        let changed_services = self
            .changed
            .iter()
            .filter_map(|s| s.strip_prefix("design/services/")?.strip_suffix(".json"))
            .collect::<BTreeSet<_>>();
        let affected = self
            .export
            .operations
            .iter()
            .filter(|k| {
                k.split_once('.')
                    .is_some_and(|(s, _)| changed_services.contains(s))
            })
            .collect::<Vec<_>>();
        let mut objects = vec![];
        for name in self
            .changed
            .iter()
            .filter(|n| n.starts_with("design/") && n.as_str() != "design/project.json")
        {
            let parse = |tree: &Files| -> Value {
                tree.get(name)
                    .and_then(|v| serde_json::from_str(v).ok())
                    .unwrap_or(Value::Null)
            };
            let old = parse(&self.prior);
            let new = parse(&self.export.files);
            let fields = old
                .as_object()
                .into_iter()
                .flatten()
                .chain(new.as_object().into_iter().flatten())
                .map(|(k, _)| k)
                .filter(|k| old[*k] != new[*k])
                .collect::<BTreeSet<_>>();
            objects.push(json!({"path":name,"changed_fields":fields}));
        }
        json!({"plan":self.id,"digest":self.export.digest,"base":self.base,"branch":self.branch,"paths":paths,
            "affected":affected,"objects":objects,"seeds":self.opts.seeds,"script":self.opts.script,
            "stage":self.staged.as_ref().map(|s|s.summary(s.selected==self.changed))})
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Options {
    expected: u64,
    #[serde(default)]
    seeds: bool,
    slot: Option<String>,
    script: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    #[serde(rename = "git_status")]
    Status {},
    #[serde(rename = "git_init")]
    Init { root: String },
    #[serde(rename = "git_branch")]
    Branch { base: String, branch: String },
    #[serde(rename = "git_plan")]
    Plan { options: Options },
    #[serde(rename = "git_file")]
    File {
        plan: String,
        path: String,
        before: bool,
        offset: Option<usize>,
    },
    #[serde(rename = "git_stage")]
    Stage {
        plan: String,
        paths: Vec<String>,
        message: String,
    },
    #[serde(rename = "git_commit")]
    Commit { review: String },
    #[serde(rename = "git_cancel")]
    Cancel { plan: String },
    #[serde(rename = "git_restore")]
    Restore { commit: String, slot: String },
}

pub(super) struct Lease {
    pub until: Instant,
    pub owner: Option<std::sync::Weak<()>>,
}
impl Lease {
    fn check(&self) -> Result<()> {
        if Instant::now() >= self.until
            || self
                .owner
                .as_ref()
                .is_some_and(|owner| owner.upgrade().is_none())
        {
            Err(UNSAFE)
        } else {
            Ok(())
        }
    }
}
impl Host {
    fn status(&self, desk: &Desk) -> Result<Value> {
        let ready = self.check()?;
        let (branch, head) = if ready {
            self.revision()?
        } else {
            Default::default()
        };
        let history = if ready { self.history(&head)? } else { vec![] };
        let label = self
            .root
            .file_name()
            .and_then(|v| v.to_str())
            .filter(|v| safe(v))
            .unwrap_or("local");
        Ok(
            json!({"root":self.scope,"label":label,"folder":self.prefix,"initialized":ready,"broker":self.profile.is_some(),"branch":branch,
            "head":head,"history":history,"pending":desk.plan.as_ref().map(Proposal::view),"receipt":desk.receipt}),
        )
    }
    fn make(&self, s: &State, opts: Options) -> Result<Proposal> {
        let (branch, base) = self.revision()?;
        let export = portable::build(s, &opts)?;
        let prior = self.tree_files(&base)?;
        let changed = prior
            .keys()
            .chain(export.files.keys())
            .filter(|key| prior.get(*key) != export.files.get(*key))
            .cloned()
            .collect();
        let id = hash(
            json!(["git.plan/v1", self.scope, branch, base, opts, export.digest])
                .to_string()
                .as_bytes(),
        );
        let proposal = Proposal {
            opts,
            prior,
            export,
            branch,
            base,
            changed,
            id,
            staged: None,
        };
        self.validate(&proposal)?;
        Ok(proposal)
    }
    fn execute(&self, s: &State, data: &[u8], lease: &Lease) -> Result<Value> {
        let action: Action = parse(data, Format::Json)?;
        let mut desk = self.desk.try_lock().map_err(|_| CONFLICT)?;
        let ready = self.check()?;
        lease.check()?;
        match action {
            Action::Status {} => self.status(&desk),
            Action::Init { root } if root == self.scope => {
                if !ready {
                    self.git(&["init", "--quiet", "--template=", "--initial-branch=main"])?;
                }
                self.status(&desk)
            }
            Action::Init { .. } => Err(UNSAFE),
            _ if !ready => Err(CONFLICT),
            Action::Branch { base, branch } => {
                if desk.plan.is_some()
                    || !host::valid_branch(&branch)
                    || branch.contains('/')
                    || !host::oid_ok(&base)
                {
                    return Err(UNSAFE);
                }
                let (current, old) = self.revision()?;
                if base != old {
                    return Err(CONFLICT);
                }
                if current != branch {
                    self.check_ref(&branch)?;
                    self.git(&["branch", &branch, &base])
                        .map_err(|_| CONFLICT)?;
                    self.git(&["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")])?;
                }
                self.status(&desk)
            }
            Action::Plan { options } => {
                let proposal = self.make(s, options)?;
                if let Some(p) = &desk.plan {
                    if p.id == proposal.id {
                        return Ok(p.view());
                    }
                    if p.staged.is_some() {
                        return Err(CONFLICT);
                    }
                }
                let out = proposal.view();
                desk.plan = Some(proposal);
                Ok(out)
            }
            Action::File {
                plan,
                path,
                before,
                offset,
            } => {
                let p = desk
                    .plan
                    .as_ref()
                    .filter(|p| p.id == plan)
                    .ok_or(CONFLICT)?;
                let map = if before { &p.prior } else { &p.export.files };
                let text = map.get(&path).ok_or(UNSAFE)?;
                portable::scan(&path, text)?;
                reference::page(text, offset.unwrap_or(0))
            }
            Action::Stage {
                plan,
                paths,
                message,
            } => {
                let p = desk
                    .plan
                    .as_mut()
                    .filter(|p| p.id == plan)
                    .ok_or(CONFLICT)?;
                if paths.len() > 256 {
                    return Err(LIMIT);
                }
                let stage = self.stage(p, paths.into_iter().collect(), message)?;
                p.staged = Some(stage);
                Ok(p.view())
            }
            Action::Cancel { plan } => {
                if desk.plan.as_ref().is_some_and(|p| p.id != plan) {
                    return Err(CONFLICT);
                }
                desk.plan = None;
                self.status(&desk)
            }
            Action::Commit { review } => {
                if let Some(r) = &desk.receipt
                    && r["review"] == review
                {
                    return Ok(r.clone());
                }
                let p = desk.plan.as_ref().ok_or(CONFLICT)?;
                let stage = p
                    .staged
                    .as_ref()
                    .filter(|s| s.approval == review)
                    .ok_or(CONFLICT)?;
                let checked = portable::build(s, &p.opts)?;
                if checked.digest != p.export.digest {
                    return Err(CONFLICT);
                }
                let out = self.commit(p, stage, lease)?;
                desk.receipt = Some(out.clone());
                desk.plan = None;
                Ok(out)
            }
            Action::Restore { commit, slot } => {
                if !self.history(&self.revision()?.1)?.contains(&commit) {
                    return Err(UNSAFE);
                }
                let mut items = self.tree_files(&commit)?;
                items.retain(|k, _| k.starts_with("design/"));
                s.service_root
                    .as_ref()
                    .ok_or(UNSAFE)?
                    .restore(&slot, &items)
            }
        }
    }
}

pub(super) async fn control(s: &Arc<State>, bytes: Vec<u8>, lease: Lease, remote: bool) -> Reply {
    let Some(host) = s.service_git.clone() else {
        return error(403, "git_host_required");
    };
    let state = s.clone();
    match tokio::task::spawn_blocking(move || {
        if remote {
            host.synchronize(&bytes, &lease)
        } else {
            host.execute(&state, &bytes, &lease)
        }
    })
    .await
    {
        Ok(Ok(out)) => json_reply(200, out),
        Ok(Err(d)) => error(
            match d {
                CONFLICT | STALE_PROJECT | sync::DIVERGED | sync::STALE => 409,
                bridge::AUTH | bridge::PROTECTED | bridge::MISSING => 403,
                bridge::OFFLINE | sync::UNCERTAIN => 503,
                UNSAFE | HOOK => 403,
                IO => 503,
                LIMIT => 413,
                _ => 400,
            },
            d.0,
        ),
        Err(_) => error(500, "git_worker"),
    }
}
