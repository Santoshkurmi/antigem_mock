//! Build a private staging index from the reviewed branch, independently
//! of the user's staged changes. Preserve their index entries on publication.
use super::*;
use std::fs::OpenOptions;
use std::io::Write;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
impl Temp {
    fn new(dir: &Path) -> Result<Self> {
        Ok(Self(dir.join(crate::server::auth::random_id("antigem-")?)))
    }
    fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.0)
            .map_err(|_| CONFLICT)?;
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| IO)
    }
}

pub(super) struct Stage {
    pub approval: String,
    pub message: String,
    pub tree: String,
    pub selected: BTreeSet<String>,
}
impl Stage {
    pub(super) fn summary(&self, complete: bool) -> Value {
        json!({"review":self.approval,"message":self.message,"tree":self.tree,"paths":self.selected,"complete":complete})
    }
}

impl Host {
    fn validate_files(&self, before: &Files, after: &Files) -> Result<()> {
        let names = before.keys().chain(after.keys()).collect::<BTreeSet<_>>();
        let mut args = vec![
            "diff",
            "--cached",
            "--no-ext-diff",
            "--no-textconv",
            "--name-only",
            "-z",
            "--",
        ];
        let paths: Vec<_> = names
            .iter()
            .map(|path| format!("{}{path}", self.prefix))
            .collect();
        args.extend(paths.iter().map(String::as_str));
        if !self.cmd(&args, None, "")?.is_empty() {
            return Err(CONFLICT);
        }
        let mut new = vec!["ls-tree", "-z", "HEAD", "--"];
        new.extend(
            names
                .iter()
                .zip(&paths)
                .filter_map(|(n, path)| (!before.contains_key(*n)).then_some(path.as_str())),
        );
        if new.len() > 4 && !self.revision()?.1.is_empty() && !self.cmd(&new, None, "")?.is_empty()
        {
            return Err(CONFLICT);
        }
        for name in names {
            let path = self.local(name, false)?;
            let disk = if host::regular(&path)? {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if path.metadata().map_err(|_| IO)?.permissions().mode() & 0o111 != 0 {
                        return Err(UNSAFE);
                    }
                }
                let text = host::load(&path, 524288)?;
                portable::scan(name, &text)?;
                Some(text)
            } else {
                None
            };
            if disk.as_ref() != before.get(name) && disk.as_ref() != after.get(name) {
                return Err(CONFLICT);
            }
        }
        Ok(())
    }
    pub(super) fn validate(&self, p: &Proposal) -> Result<()> {
        if self.revision()? != (p.branch.clone(), p.base.clone()) {
            return Err(CONFLICT);
        }
        self.validate_files(&p.prior, &p.export.files)
    }
    fn changes(&self, p: &Proposal, selected: &BTreeSet<String>) -> Result<String> {
        let mut input = String::new();
        for id in selected {
            if !p.changed.contains(id) {
                return Err(UNSAFE);
            }
            let spec = if let Some(value) = p.export.files.get(id) {
                portable::scan(id, value)?;
                let key = self.cmd(&["hash-object", "-w", "--stdin"], None, value)?;
                if !host::oid_ok(key.trim()) {
                    return Err(IO);
                }
                format!("100644 {}", key.trim())
            } else {
                format!("0 {EMPTY}")
            };
            input.push_str(&format!("{spec}\t{}{id}\0", self.prefix));
        }
        Ok(input)
    }
    fn write_index(
        &self,
        p: &Proposal,
        selected: &BTreeSet<String>,
        target: &Path,
        clean: bool,
    ) -> Result<String> {
        if clean {
            let base = if p.base.is_empty() {
                "--empty"
            } else {
                p.base.as_str()
            };
            self.cmd(&["read-tree", base], Some(target), "")?;
        }
        let diff = self.changes(p, selected)?;
        self.cmd(&["update-index", "-z", "--index-info"], Some(target), &diff)?;
        let tree = self
            .cmd(&["write-tree"], Some(target), "")?
            .trim_end()
            .to_owned();
        if !host::oid_ok(&tree) {
            return Err(IO);
        }
        Ok(tree)
    }
    pub(super) fn stage(
        &self,
        p: &Proposal,
        selected: BTreeSet<String>,
        message: String,
    ) -> Result<Stage> {
        self.validate(p)?;
        if selected.is_empty()
            || !selected.is_subset(&p.changed)
            || message.trim().is_empty()
            || message.len() > 180
            || message.chars().any(char::is_control)
            || mock_core::pack::sensitive(&message)
        {
            return Err(UNSAFE);
        }
        let tmp = Temp::new(&self.db())?;
        let tree = self.write_index(p, &selected, &tmp.0, true)?;
        let approval = hash(
            json!([
                "git.stage/v1",
                self.scope,
                p.id,
                p.base,
                p.branch,
                selected,
                tree,
                message
            ])
            .to_string()
            .as_bytes(),
        );
        Ok(Stage {
            approval,
            tree,
            selected,
            message,
        })
    }
    pub(super) fn install_files(
        &self,
        before: &Files,
        after: &Files,
        changed: &BTreeSet<String>,
    ) -> Result<()> {
        self.validate_files(before, after)?;
        for name in changed {
            let path = self.local(name, true)?;
            let actual = if host::regular(&path)? {
                Some(host::load(&path, 524288)?)
            } else {
                None
            };
            if actual.as_ref() == after.get(name) {
                continue;
            }
            if actual.as_ref() != before.get(name) {
                return Err(CONFLICT);
            }
            if let Some(bytes) = after.get(name) {
                let tmp = Temp::new(path.parent().ok_or(UNSAFE)?)?;
                tmp.write(bytes.as_bytes())?;
                if self.local(name, false)? != path {
                    return Err(UNSAFE);
                }
                if actual.is_some() {
                    fs::rename(&tmp.0, &path).map_err(|_| IO)?;
                } else {
                    fs::hard_link(&tmp.0, &path).map_err(|_| CONFLICT)?;
                }
            } else if actual.is_some() {
                fs::remove_file(path).map_err(|_| IO)?;
            }
        }
        for name in changed {
            let path = self.local(name, false)?;
            let disk = host::regular(&path)?
                .then(|| host::load(&path, 524288))
                .transpose()?;
            if disk.as_ref() != after.get(name) {
                return Err(CONFLICT);
            }
        }
        Ok(())
    }
    pub(super) fn commit(&self, p: &Proposal, stage: &Stage, lease: &Lease) -> Result<Value> {
        if stage.selected != p.changed {
            return Err(CONFLICT);
        }
        self.check()?;
        self.validate(p)?;
        let tmp = Temp::new(&self.db())?;
        if self.write_index(p, &stage.selected, &tmp.0, true)? != stage.tree {
            return Err(CONFLICT);
        }
        let text = format!("{}\n\nAntiGem-Review: {}\n", stage.message, stage.approval);
        let mut args = vec!["commit-tree", &stage.tree];
        if !p.base.is_empty() {
            args.extend(["-p", &p.base]);
        }
        let oid = self.cmd(&args, None, &text)?.trim_end().to_owned();
        self.advance(p, &oid, lease)?;
        Ok(
            json!({"commit":oid,"base":p.base,"branch":p.branch,"tree":stage.tree,"review":stage.approval,"digest":p.export.digest}),
        )
    }
    pub(super) fn advance(&self, p: &Proposal, oid: &str, lease: &Lease) -> Result<()> {
        self.check_ref(&p.branch)?;
        let index = self.db().join("index");
        let lock_path = self.db().join("index.lock");
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&lock_path)
            .map_err(|_| CONFLICT)?;
        let mut lock = Temp(lock_path);
        self.validate(p)?;
        let work = Temp::new(&self.db())?;
        let existing = host::regular(&index)?;
        if existing {
            if fs::metadata(&index).map_err(|_| IO)?.len() > 16_777_216 {
                return Err(LIMIT);
            }
            work.write(&fs::read(&index).map_err(|_| IO)?)?;
        }
        self.write_index(p, &p.changed, &work.0, !existing)?;
        if !host::oid_ok(oid) {
            return Err(CONFLICT);
        }
        lease.check()?;
        self.install_files(&p.prior, &p.export.files, &p.changed)?;
        self.check()?;
        self.validate(p)?;
        let old = if p.base.is_empty() {
            EMPTY
        } else {
            p.base.as_str()
        };
        lease.check()?;
        self.git(&["update-ref", &format!("refs/heads/{}", p.branch), oid, old])?;
        fs::rename(&work.0, &lock.0)
            .and_then(|_| fs::rename(&lock.0, index))
            .map_err(|_| IO)?;
        lock.0.clear();
        if self.revision()?.1 != oid {
            return Err(CONFLICT);
        }
        Ok(())
    }
}
