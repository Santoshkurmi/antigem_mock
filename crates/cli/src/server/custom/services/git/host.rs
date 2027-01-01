use super::*;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub(super) fn identity(p: &Path) -> Result<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = p.symlink_metadata().map_err(|_| UNSAFE)?;
        if !m.is_dir() {
            return Err(UNSAFE);
        }
        Ok((m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        Err(UNSAFE)
    }
}

pub(super) fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() != 1 {
                    return Err(UNSAFE);
                }
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err(UNSAFE),
    }
}

pub(super) fn load(path: &Path, max: u64) -> Result<String> {
    if !regular(path)? || path.metadata().map_err(|_| IO)?.len() > max {
        return Err(UNSAFE);
    }
    fs::read_to_string(path).map_err(|_| IO)
}

fn check_config(db: &Path) -> Result<()> {
    let conf = load(&db.join("config"), 131072)?;
    for line in conf.lines() {
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        let key = line.split(['=', ' ', '\t']).next().unwrap_or("");
        if line.starts_with('[') {
            let group = line
                .trim_start_matches('[')
                .trim_start()
                .split([' ', '\t', ']'])
                .next()
                .unwrap_or("");
            if !matches!(
                group,
                "core"
                    | "remote"
                    | "branch"
                    | "user"
                    | "init"
                    | "pull"
                    | "push"
                    | "fetch"
                    | "gc"
                    | "maintenance"
                    | "log"
                    | "diff"
                    | "color"
            ) {
                return Err(UNSAFE);
            }
        } else if !matches!(
            key,
            "repositoryformatversion"
                | "filemode"
                | "bare"
                | "logallrefupdates"
                | "ignorecase"
                | "precomposeunicode"
                | "autocrlf"
                | "eol"
                | "url"
                | "fetch"
                | "remote"
                | "merge"
                | "name"
                | "email"
                | "defaultbranch"
                | "rebase"
                | "default"
                | "auto"
                | "prune"
        ) || line.ends_with('\\')
            || key == "bare" && !line.ends_with("false")
        {
            return Err(UNSAFE);
        }
    }
    for item in ["HEAD", "index", "packed-refs", "logs/HEAD"] {
        regular(&db.join(item))?;
    }
    for rel in [
        "objects",
        "refs",
        "refs/heads",
        "info",
        "objects/info",
        "logs",
        "logs/refs",
        "logs/refs/heads",
    ] {
        let dir = db.join(rel);
        if dir.symlink_metadata().is_ok() {
            identity(&dir)?;
        }
    }
    for item in [
        "commondir",
        "config.worktree",
        "info/attributes",
        "info/grafts",
        "objects/info/alternates",
        "objects/info/http-alternates",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "rebase-merge",
        "rebase-apply",
        "REVERT_HEAD",
    ] {
        if db.join(item).symlink_metadata().is_ok() {
            return Err(UNSAFE);
        }
    }
    let hooks = db.join("hooks");
    if hooks.symlink_metadata().is_ok() {
        identity(&hooks)?;
        for entry in fs::read_dir(hooks).map_err(|_| UNSAFE)? {
            let item = entry.map_err(|_| UNSAFE)?;
            if !item.file_name().to_string_lossy().ends_with(".sample") || !regular(&item.path())? {
                return Err(HOOK);
            }
        }
    }
    Ok(())
}

pub(super) fn run(mut cmd: Command, bytes: Vec<u8>) -> Result<String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| IO)?;
    let mut stdin = child.stdin.take().ok_or(IO)?;
    let mut stdout = child.stdout.take().ok_or(IO)?.take(8_388_609);
    let writer = thread::spawn(move || stdin.write_all(&bytes));
    let reader = thread::spawn(move || {
        let mut data = vec![];
        stdout.read_to_end(&mut data).map(|_| data)
    });
    let stop = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|_| IO)? {
            break status;
        }
        if Instant::now() > stop {
            let _ = child.kill();
            let _ = child.wait();
            return Err(IO);
        }
        thread::sleep(Duration::from_millis(2));
    };
    writer.join().map_err(|_| IO)?.map_err(|_| IO)?;
    let data = reader.join().map_err(|_| IO)?.map_err(|_| IO)?;
    if !status.success() {
        return Err(IO);
    }
    if data.len() > 8_388_608 {
        return Err(LIMIT);
    }
    String::from_utf8(data).map_err(|_| UNSAFE)
}

pub(super) fn process(root: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/git");
    cmd.current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_AUTHOR_NAME", "AntiGem local operator")
        .env("GIT_AUTHOR_EMAIL", "operator@localhost.invalid")
        .env("GIT_COMMITTER_NAME", "AntiGem local operator")
        .env("GIT_COMMITTER_EMAIL", "operator@localhost.invalid")
        .args([
            "--no-pager",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ]);
    cmd
}

impl Host {
    pub(in crate::server) fn open(
        root: &Path,
        folder: Option<String>,
        broker: Option<&Path>,
    ) -> Result<Self> {
        if !cfg!(target_os = "linux")
            || !root.is_absolute()
            || root.canonicalize().map_err(|_| UNSAFE)? != root
            || root.parent().is_none()
            || folder.as_ref().is_some_and(|v| !safe(v))
        {
            return Err(UNSAFE);
        }
        let key = identity(root)?;
        let prefix = folder.map(|v| format!("{v}/")).unwrap_or_default();
        let scope = hash(json!([root, key, prefix]).to_string().as_bytes());
        let host = Self {
            root: root.to_owned(),
            key,
            scope,
            prefix,
            desk: Mutex::default(),
            profile: broker
                .map(|path| bridge::Profile::open(root, path))
                .transpose()?,
        };
        host.check()?;
        Ok(host)
    }
    pub(super) fn db(&self) -> PathBuf {
        self.root.join(".git")
    }
    pub(super) fn check(&self) -> Result<bool> {
        if identity(&self.root)? != self.key
            || self.root.canonicalize().map_err(|_| UNSAFE)? != self.root
        {
            return Err(UNSAFE);
        }
        let db = self.db();
        match db.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Ok(m) if m.is_dir() => (),
            _ => return Err(UNSAFE),
        }
        check_config(&db)?;
        Ok(true)
    }
    pub(super) fn cmd(&self, args: &[&str], index: Option<&Path>, input: &str) -> Result<String> {
        let mut command = process(&self.root);
        command
            .env("GIT_DIR", self.db())
            .env("GIT_WORK_TREE", &self.root)
            .args(args);
        if let Some(i) = index {
            command.env("GIT_INDEX_FILE", i);
        }
        run(command, input.as_bytes().to_vec())
    }
    pub(super) fn git(&self, args: &[&str]) -> Result<String> {
        self.cmd(args, None, "").map(|s| s.trim_end().to_owned())
    }
    pub(super) fn check_ref(&self, branch: &str) -> Result<()> {
        let parts = branch.split('/').collect::<Vec<_>>();
        for root in ["refs/heads", "logs/refs/heads"] {
            let mut parent = self.db().join(root);
            for name in &parts[..parts.len() - 1] {
                parent.push(name);
                if parent.symlink_metadata().is_ok() {
                    identity(&parent)?;
                }
            }
            regular(&self.db().join(root).join(branch))?;
        }
        Ok(())
    }
    pub(super) fn revision(&self) -> Result<(String, String)> {
        let branch = self.git(&["symbolic-ref", "--short", "HEAD"])?;
        if !valid_branch(&branch) {
            return Err(UNSAFE);
        }
        self.check_ref(&branch)?;
        let oid = self
            .git(&["rev-parse", "--revs-only", "--verify", "HEAD"])
            .or_else(|_| {
                if self
                    .git(&[
                        "for-each-ref",
                        "--count=1",
                        "--format=%(objectname)",
                        "refs/heads",
                    ])?
                    .is_empty()
                {
                    Ok(String::new())
                } else {
                    Err(CONFLICT)
                }
            })?;
        if !oid.is_empty() && !oid_ok(&oid) {
            return Err(UNSAFE);
        }
        Ok((branch, oid))
    }
    pub(super) fn history(&self, head: &str) -> Result<Vec<String>> {
        if head.is_empty() {
            return Ok(vec![]);
        }
        let list = self.git(&["rev-list", "--first-parent", "--max-count=32", head])?;
        let ids = list.lines().map(String::from).collect::<Vec<_>>();
        if ids.iter().any(|s| !oid_ok(s)) {
            return Err(UNSAFE);
        }
        Ok(ids)
    }
    pub(super) fn local(&self, file: &str, create: bool) -> Result<PathBuf> {
        if !portable::filename(file) {
            return Err(UNSAFE);
        }
        let name = self.prefix.clone() + file;
        let mut path = self.root.clone();
        for part in name.split('/').take(name.matches('/').count()) {
            path.push(part);
            if create && path.symlink_metadata().is_err() {
                fs::create_dir(&path).map_err(|_| IO)?;
            }
            if path.symlink_metadata().is_ok() {
                identity(&path)?;
            }
        }
        Ok(self.root.join(name))
    }
}

pub(super) fn valid_branch(b: &str) -> bool {
    b.len() <= 96 && b.split('/').all(|s| safe(s) && !s.starts_with('-')) && b != "HEAD"
}
pub(super) fn oid_ok(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
