//! The operator can select only the launch-pinned account, project and ref.
//! GitHub credentials remain with a separately administered loopback broker.
//! Requests for Git smart HTTP use per-transfer permits, never the broker key.
use super::*;
use std::time::Duration;

pub(super) const AUTH: Diagnostic = Diagnostic("github_auth");
pub(super) const PROTECTED: Diagnostic = Diagnostic("github_protected");
pub(super) const OFFLINE: Diagnostic = Diagnostic("github_offline");
pub(super) const MISSING: Diagnostic = Diagnostic("github_broker_required");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    schema: String,
    pub account: String,
    pub repository: String,
    pub branches: BTreeSet<String>,
    pub create: bool,
    pub push: bool,
    port: u16,
    key: String,
}
#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Tip {
    pub exists: bool,
    pub private: bool,
    pub protected: bool,
    pub tip: String,
}
fn token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

impl Profile {
    pub(super) fn open(root: &Path, path: &Path) -> Result<Self> {
        if !path.is_absolute()
            || path.starts_with(root)
            || path.canonicalize().map_err(|_| UNSAFE)? != path
        {
            return Err(UNSAFE);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if path.metadata().map_err(|_| IO)?.permissions().mode() & 0o077 != 0 {
                return Err(UNSAFE);
            }
        }
        let profile: Self = serde_json::from_str(&host::load(path, 16384)?).map_err(|_| UNSAFE)?;
        let (owner, repo) = profile.repository.split_once('/').ok_or(UNSAFE)?;
        if profile.schema != "antigem.github/v1"
            || !safe(&profile.account)
            || !safe(owner)
            || !safe(repo)
            || !token(&profile.key)
            || profile.port < 1024
            || profile.branches.is_empty()
            || profile.branches.len() > 16
            || profile
                .branches
                .iter()
                .any(|b| !host::valid_branch(b) || b.contains('/'))
            || (profile.create && profile.account != owner)
        {
            return Err(UNSAFE);
        }
        Ok(profile)
    }
    pub(super) fn info(&self) -> Value {
        json!({"account":self.account,"repository":self.repository,"branches":self.branches,
        "push":self.push,"create":self.create,"transport":"github-broker/v1"})
    }
    pub(super) fn request(
        &self,
        op: &str,
        branch: &str,
        base: &str,
        commit: &str,
        review: &str,
        private: bool,
    ) -> Result<Value> {
        if !self.branches.contains(branch) {
            return Err(UNSAFE);
        }
        let api: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(3)))
            .build()
            .into();
        let input = json!({"op":op,"account":self.account,"repository":self.repository,
            "branch":branch,"base":base,"commit":commit,"review":review,"private":private});
        let mut response = api
            .post(&format!("http://127.0.0.1:{}/v1/github", self.port))
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(input.to_string())
            .map_err(|_| OFFLINE)?;
        match response.status().as_u16() {
            200 => (),
            401 | 403 => return Err(AUTH),
            409 => return Err(super::sync::STALE),
            423 => return Err(PROTECTED),
            _ => return Err(OFFLINE),
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(16384)
            .read_to_vec()
            .map_err(|_| OFFLINE)?;
        let reply: Value = serde_json::from_slice(&bytes).map_err(|_| UNSAFE)?;
        if reply["scope"] != input {
            return Err(AUTH);
        }
        Ok(reply["data"].clone())
    }
    pub(super) fn inspect(&self, branch: &str) -> Result<Tip> {
        let tip: Tip = serde_json::from_value(self.request("inspect", branch, "", "", "", true)?)
            .map_err(|_| UNSAFE)?;
        if !tip.tip.is_empty() && (!tip.exists || !host::oid_ok(&tip.tip)) {
            return Err(UNSAFE);
        }
        Ok(tip)
    }
    pub(super) fn transfer(
        &self,
        host: &Host,
        lease: &Lease,
        permit: Permit<'_>,
    ) -> Result<String> {
        let Permit {
            op,
            branch,
            base,
            commit,
            review,
            private,
        } = permit;
        if !host.check()? || !host::valid_branch(branch) {
            return Err(UNSAFE);
        }
        let reference = format!("refs/heads/{branch}");
        let url = format!("http://127.0.0.1:{}/{}.git", self.port, self.repository);
        lease.check()?;
        let grant = self.request(op, branch, base, commit, review, private)?;
        let ticket = grant["permit"].as_str().filter(|s| token(s)).ok_or(AUTH)?;
        let mut cmd = host::process(&host.root);
        cmd.env("GIT_DIR", host.db())
            .env("GIT_WORK_TREE", &host.root)
            .env("GIT_ALLOW_PROTOCOL", "http")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "http.extraHeader")
            .env(
                "GIT_CONFIG_VALUE_0",
                format!("Authorization: Bearer {ticket}"),
            )
            .args([
                "-c",
                "http.followRedirects=false",
                "-c",
                "protocol.version=0",
                "-c",
                "http.postBuffer=16777216",
                "-c",
                "http.proxy=",
                "-c",
                "http.version=HTTP/1.1",
                "-c",
                "transfer.fsckObjects=true",
                "-c",
                "fetch.writeCommitGraph=false",
                "-c",
                "credential.helper=",
            ]);
        match op {
            "confirm" => cmd.args(["ls-remote", "--refs", &url, &reference]),
            "fetch" => cmd.args([
                "fetch",
                "--quiet",
                "--no-recurse-submodules",
                "--no-write-fetch-head",
                "--no-tags",
                &url,
                &reference,
            ]),
            "push" if self.push && host::oid_ok(commit) => cmd.args([
                "push",
                "--porcelain",
                "--no-follow-tags",
                "--recurse-submodules=no",
                &url,
                &format!("{commit}:{reference}"),
            ]),
            _ => return Err(UNSAFE),
        };
        lease.check()?;
        let output = host::run(cmd, vec![]).map_err(|_| OFFLINE)?;
        if op != "confirm" {
            return Ok(String::new());
        }
        if output.is_empty() {
            return Ok(String::new());
        }
        let (oid, r) = output.trim_end().split_once('\t').ok_or(UNSAFE)?;
        if !host::oid_ok(oid) || r != reference {
            return Err(UNSAFE);
        }
        Ok(oid.to_owned())
    }
}

pub(super) struct Permit<'a> {
    pub op: &'a str,
    pub branch: &'a str,
    pub base: &'a str,
    pub commit: &'a str,
    pub review: &'a str,
    pub private: bool,
}
