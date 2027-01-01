//! Explicit fetch, review and conditional publication. The live service and
//! any project activation stay independent of this local Git checkout.
use super::*;
use bridge::{Permit, Profile, Tip};
use compare::Comparison;
use std::time::Duration;

pub(super) const DIVERGED: Diagnostic = Diagnostic("github_diverged");
pub(super) const STALE: Diagnostic = Diagnostic("github_stale");
pub(super) const UNCERTAIN: Diagnostic = Diagnostic("github_unconfirmed");

#[derive(Default)]
pub(super) struct Session {
    branch: Option<String>,
    fetched: Option<Comparison>,
    pending: Option<Review>,
    receipt: Option<Value>,
    disabled: bool,
    revoked: bool,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Change {
    Create,
    Clone,
    Pull,
    Push,
}
struct Review {
    kind: Change,
    expires: Instant,
    id: String,
    view: Value,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    #[serde(rename = "sync_status")]
    Status {},
    #[serde(rename = "sync_select")]
    Select { repository: String, branch: String },
    #[serde(rename = "sync_fetch")]
    Fetch {},
    #[serde(rename = "sync_file")]
    File {
        fetch: String,
        path: String,
        side: String,
        offset: Option<usize>,
    },
    #[serde(rename = "sync_prepare")]
    Prepare { fetch: String, direction: Change },
    #[serde(rename = "sync_apply")]
    Apply { review: String },
    #[serde(rename = "sync_cancel")]
    Cancel { review: String },
    #[serde(rename = "sync_disconnect")]
    Disconnect {},
}
impl Session {
    fn status(&self, profile: &Profile) -> Value {
        json!({"profile":profile.info(),"selected":self.branch,"disabled":self.disabled,"revoked":self.revoked,
            "observed":self.fetched.as_ref().map(|f|&f.view),"pending":self.pending.as_ref().map(|p|&p.view),"receipt":self.receipt})
    }
    fn branch(&self) -> Result<&str> {
        self.branch.as_deref().ok_or(STALE)
    }
    fn fetch(&self, id: &str) -> Result<&Comparison> {
        self.fetched.as_ref().filter(|f| f.id == id).ok_or(STALE)
    }
}

impl Host {
    fn observe(&self, profile: &Profile, branch: &str, lease: &Lease) -> Result<Tip> {
        lease.check()?;
        let tip = profile.inspect(branch)?;
        if tip.exists {
            let found = profile.transfer(
                self,
                lease,
                Permit {
                    op: "confirm",
                    branch,
                    base: &tip.tip,
                    commit: "",
                    review: "",
                    private: tip.private,
                },
            )?;
            if tip.tip != found {
                return Err(STALE);
            }
        }
        Ok(tip)
    }
    fn review_sync(
        &self,
        profile: &Profile,
        branch: &str,
        f: &Comparison,
        kind: Change,
        lease: &Lease,
    ) -> Result<Review> {
        if self.revision()? != (f.branch.clone(), f.local.clone()) {
            return Err(STALE);
        }
        let remote = &f.tip.tip;
        let checks = match (kind, f.relation) {
            (_, "diverged") => return Err(DIVERGED),
            (Change::Create, "missing") if profile.create => json!({"private":true}),
            (Change::Push, "ahead" | "new_branch") if profile.push => {
                if f.tip.protected {
                    return Err(bridge::PROTECTED);
                }
                self.validate_range(remote, &f.local, &f.there, &f.here, lease)?
            }
            (Change::Pull, "behind") | (Change::Clone, "empty_local") => {
                self.validate(&f.incoming())?;
                self.validate_range(&f.local, remote, &f.here, &f.there, lease)?
            }
            _ => return Err(UNSAFE),
        };
        let serial = crate::server::auth::random_id("review-")?;
        let id = hash(
            json!(["antigem.sync/v1", self.scope, f.id, kind, serial, checks])
                .to_string()
                .as_bytes(),
        );
        let view = json!({"direction":kind,"review":id,"fetch":f.id,"account":profile.account,
            "repository":profile.repository,"branch":branch,"local":f.local,"remote":remote,
            "private":kind==Change::Create||f.tip.private,"checks":checks,"expires_in_seconds":120});
        Ok(Review {
            kind,
            id,
            expires: Instant::now() + Duration::from_secs(120),
            view,
        })
    }
    fn apply_sync(
        &self,
        profile: &Profile,
        session: &Session,
        p: &Review,
        lease: &Lease,
    ) -> Result<Value> {
        let branch = session.branch()?;
        let f = session.fetched.as_ref().ok_or(STALE)?;
        if Instant::now() >= p.expires || self.revision()? != (f.branch.clone(), f.local.clone()) {
            return Err(STALE);
        }
        let actual = self.observe(profile, branch, lease)?;
        if actual != f.tip {
            return Err(STALE);
        }
        let lease = Lease {
            until: lease.until.min(p.expires),
            owner: lease.owner.clone(),
        };
        lease.check()?;
        let mut recovered = false;
        let confirmed = match p.kind {
            Change::Create => {
                let ack = profile.request("create", branch, "", "", &p.id, true);
                if let Err(e) = ack {
                    if e != bridge::OFFLINE {
                        return Err(e);
                    }
                    recovered = true;
                }
                let created = self
                    .observe(profile, branch, &lease)
                    .map_err(|_| UNCERTAIN)?;
                if !created.exists || !created.private || !created.tip.is_empty() {
                    return Err(UNCERTAIN);
                }
                created
            }
            Change::Push => {
                if actual.protected {
                    return Err(bridge::PROTECTED);
                }
                let outcome = profile.transfer(
                    self,
                    &lease,
                    Permit {
                        op: "push",
                        branch,
                        base: &actual.tip,
                        commit: &f.local,
                        review: &p.id,
                        private: actual.private,
                    },
                );
                if let Err(e) = outcome {
                    if e != bridge::OFFLINE {
                        return Err(e);
                    }
                    recovered = true;
                }
                let observed = self
                    .observe(profile, branch, &lease)
                    .map_err(|_| UNCERTAIN)?;
                if observed.tip != f.local {
                    return Err(if observed.tip == actual.tip {
                        UNCERTAIN
                    } else {
                        DIVERGED
                    });
                }
                observed
            }
            Change::Clone | Change::Pull => {
                let proposal = f.incoming();
                self.validate(&proposal)?;
                self.advance(&proposal, &actual.tip, &lease)?;
                actual
            }
        };
        Ok(
            json!({"review":p.id,"direction":p.kind,"account":profile.account,"repository":profile.repository,
            "branch":branch,"tip":confirmed.tip,"previous":f.tip.tip,"private":confirmed.private,
            "local":self.revision()?.1,"confirmed":true,"recovered":recovered}),
        )
    }

    pub(super) fn synchronize(&self, data: &[u8], lease: &Lease) -> Result<Value> {
        let profile = self.profile.as_ref().ok_or(bridge::MISSING)?;
        let op: Request = parse(data, Format::Json)?;
        let mut desk = self.desk.try_lock().map_err(|_| CONFLICT)?;
        let blocked = desk.plan.is_some();
        let s = &mut desk.sync;
        lease.check()?;
        if matches!(op, Request::Status {}) {
            return Ok(s.status(profile));
        }
        if matches!(op, Request::Disconnect {}) {
            s.disabled = true;
            s.pending = None;
            s.fetched = None;
            if !s.revoked {
                let branch = s
                    .branch
                    .as_ref()
                    .or_else(|| profile.branches.first())
                    .ok_or(UNSAFE)?;
                let ack = profile.request("revoke", branch, "", "", "", true)?;
                s.revoked = ack["revoked"] == true;
                if !s.revoked {
                    return Err(UNCERTAIN);
                }
            }
            s.branch = None;
            return Ok(s.status(profile));
        }
        if s.disabled || !self.check()? {
            return Err(UNSAFE);
        }
        match op {
            Request::Select { repository, branch } => {
                if repository != profile.repository || !profile.branches.contains(&branch) {
                    return Err(UNSAFE);
                }
                if s.pending.is_some() {
                    return Err(CONFLICT);
                }
                s.fetched = None;
                s.branch = Some(branch);
            }
            Request::Fetch {} => {
                if s.pending.is_some() {
                    return Err(CONFLICT);
                }
                s.fetched = None;
                let branch = s.branch()?;
                let tip = self.observe(profile, branch, lease)?;
                if !tip.tip.is_empty() {
                    profile.transfer(
                        self,
                        lease,
                        Permit {
                            op: "fetch",
                            branch,
                            base: &tip.tip,
                            commit: "",
                            review: "",
                            private: tip.private,
                        },
                    )?;
                    if self.git(&["cat-file", "-t", &tip.tip])? != "commit"
                        || self.observe(profile, branch, lease)? != tip
                    {
                        return Err(STALE);
                    }
                }
                s.fetched = Some(self.compare(profile, branch, tip)?);
            }
            Request::File {
                fetch,
                path,
                side,
                offset,
            } => {
                let f = s.fetch(&fetch)?;
                let tree = match side.as_str() {
                    "local" => &f.here,
                    "remote" => &f.there,
                    "base" => &f.base,
                    _ => return Err(UNSAFE),
                };
                let value = tree.get(&path).ok_or(UNSAFE)?;
                portable::scan(&path, value)?;
                return reference::page(value, offset.unwrap_or_default());
            }
            Request::Prepare { fetch, direction } => {
                if blocked || s.pending.is_some() {
                    return Err(CONFLICT);
                }
                s.pending = Some(self.review_sync(
                    profile,
                    s.branch()?,
                    s.fetch(&fetch)?,
                    direction,
                    lease,
                )?);
            }
            Request::Cancel { review } => {
                if s.pending.as_ref().is_some_and(|p| p.id != review) {
                    return Err(STALE);
                }
                s.pending = None;
            }
            Request::Apply { review } => {
                if let Some(r) = s.receipt.as_ref().filter(|r| r["review"] == review) {
                    return Ok(r.clone());
                }
                if blocked {
                    return Err(CONFLICT);
                }
                if s.pending.as_ref().is_none_or(|p| p.id != review) {
                    return Err(STALE);
                }
                let p = s.pending.take().ok_or(STALE)?;
                let result = self.apply_sync(profile, s, &p, lease);
                // Even an uncertain response consumes the review. Inspect
                // the independent remote tip before any further attempt.
                s.fetched = None;
                let receipt = result?;
                s.receipt = Some(receipt.clone());
                return Ok(receipt);
            }
            _ => return Err(UNSAFE),
        }
        Ok(s.status(profile))
    }
}
