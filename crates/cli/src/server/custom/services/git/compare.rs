//! Compare three immutable snapshots without interpreting a checkout as code.
use super::*;

pub(super) fn names(a: &Files, b: &Files) -> BTreeSet<String> {
    a.keys()
        .chain(b.keys())
        .filter(|k| a.get(*k) != b.get(*k))
        .cloned()
        .collect()
}

fn objects(tree: &Files) -> Files {
    let mut result = Files::new();
    for (key, text) in tree
        .iter()
        .filter(|(k, _)| k.starts_with("design/") && k.as_str() != "design/project.json")
    {
        result.insert(key.clone(), hash(text.as_bytes()));
        let Some(id) = key
            .strip_prefix("design/services/")
            .and_then(|s| s.strip_suffix(".json"))
        else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        for (group, path) in [
            ("schema", "/database/collections"),
            ("workflow", "/workflows/functions"),
        ] {
            for (name, entry) in v
                .pointer(path)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                if safe(name) {
                    result.insert(
                        format!("{group}/{id}/{name}"),
                        hash(entry.to_string().as_bytes()),
                    );
                }
            }
        }
    }
    result
}

pub(super) struct Comparison {
    pub id: String,
    pub relation: &'static str,
    pub local: String,
    pub branch: String,
    pub tip: bridge::Tip,
    pub base: Files,
    pub here: Files,
    pub there: Files,
    pub view: Value,
}
impl Comparison {
    pub fn incoming(&self) -> Proposal {
        Proposal {
            opts: Options {
                expected: 0,
                seeds: false,
                script: None,
                slot: None,
            },
            prior: self.here.clone(),
            export: portable::Export {
                files: self.there.clone(),
                operations: vec![],
                digest: self.id.clone(),
            },
            branch: self.branch.clone(),
            base: self.local.clone(),
            changed: names(&self.here, &self.there),
            id: self.id.clone(),
            staged: None,
        }
    }
}
impl Host {
    pub(super) fn compare(
        &self,
        profile: &bridge::Profile,
        remote: &str,
        tip: bridge::Tip,
    ) -> Result<Comparison> {
        let (branch, local) = self.revision()?;
        let other = &tip.tip;
        let shared = if local.is_empty() || other.is_empty() {
            String::new()
        } else {
            self.git(&["merge-base", &local, other]).unwrap_or_default()
        };
        let relation = if !tip.exists {
            "missing"
        } else if &local == other {
            "equal"
        } else if other.is_empty() {
            "new_branch"
        } else if local.is_empty() {
            "empty_local"
        } else if shared == local {
            "behind"
        } else if shared == *other {
            "ahead"
        } else {
            "diverged"
        };
        let here = self.tree_files(&local)?;
        let there = if local == *other {
            here.clone()
        } else {
            self.tree_files(other)?
        };
        let base = if shared == local {
            here.clone()
        } else if shared == *other {
            there.clone()
        } else {
            self.tree_files(&shared)?
        };
        for tree in [&here, &there, &base] {
            if !tree.is_empty() {
                portable::verify(tree)?;
            }
        }
        let mut changes = vec![];
        for path in names(&here, &there) {
            let digest = |tree: &Files| tree.get(&path).map(|s| hash(s.as_bytes()));
            changes.push(json!({"path":path,"local":digest(&here),"remote":digest(&there),"base":digest(&base)}));
        }
        let (a, b, c) = (objects(&base), objects(&here), objects(&there));
        let mut entries = vec![];
        for id in names(&b, &c) {
            entries.push(
                json!({"id":id,"conflict":a.get(&id)!=b.get(&id)&&a.get(&id)!=c.get(&id),
                "base":a.get(&id),"local":b.get(&id),"remote":c.get(&id)}),
            );
        }
        if entries.len() > 512 {
            return Err(LIMIT);
        }
        let id = hash(
            json!([
                "antigem.fetch/v1",
                self.scope,
                profile.info(),
                branch,
                local,
                remote,
                tip,
                shared
            ])
            .to_string()
            .as_bytes(),
        );
        let view = json!({"fetch":id,"branch":remote,"local_branch":branch,"local":local,"remote":other,
            "base":shared,"relation":relation,"private":tip.private,"protected":tip.protected,"objects":entries,"paths":changes});
        Ok(Comparison {
            id,
            relation,
            local,
            branch,
            tip,
            base,
            here,
            there,
            view,
        })
    }

    // Only the portable paths may change, even in an intermediate commit.
    // Check the exact new objects and metadata, including deleted files, so
    // a private file cannot travel by being added then removed in a later tree.
    pub(super) fn validate_range(
        &self,
        from: &str,
        to: &str,
        prior: &Files,
        final_files: &Files,
        lease: &Lease,
    ) -> Result<Value> {
        let mut args = vec!["rev-list", "--max-count=17", "--reverse", to];
        if !from.is_empty() {
            args.extend(["--not", from]);
        }
        let history = self.git(&args)?;
        if !(1..=16).contains(&history.lines().count()) {
            return Err(LIMIT);
        }
        let mut parent = from.to_owned();
        let mut current = prior.clone();
        let mut tests = Value::Null;
        let mut commits = Vec::new();
        for sha in history.lines() {
            lease.check()?;
            if !host::oid_ok(sha) {
                return Err(UNSAFE);
            }
            let data = self.git(&["cat-file", "commit", sha])?;
            let (header, body) = data.split_once("\n\n").ok_or(UNSAFE)?;
            let (subject, review) = body.split_once("\n\nAntiGem-Review: ").ok_or(UNSAFE)?;
            if subject.is_empty()
                || subject.len() > 180
                || subject.chars().any(char::is_control)
                || mock_core::pack::sensitive(subject)
                || review.len() != 64
                || !review.bytes().all(|x| x.is_ascii_hexdigit())
            {
                return Err(UNSAFE);
            }
            portable::scan(portable::MANIFEST, subject)?;
            let mut lines = header.lines();
            if !lines
                .next()
                .and_then(|s| s.strip_prefix("tree "))
                .is_some_and(host::oid_ok)
            {
                return Err(UNSAFE);
            }
            if !parent.is_empty()
                && lines.next().and_then(|s| s.strip_prefix("parent ")) != Some(&parent)
            {
                return Err(sync::DIVERGED);
            }
            for role in ["author", "committer"] {
                let suffix = lines
                    .next()
                    .and_then(|s| {
                        s.strip_prefix(&format!(
                            "{role} AntiGem local operator <operator@localhost.invalid> "
                        ))
                    })
                    .ok_or(UNSAFE)?;
                if suffix.len() > 26
                    || !suffix
                        .bytes()
                        .all(|c| c.is_ascii_digit() || b" +-".contains(&c))
                {
                    return Err(UNSAFE);
                }
            }
            if lines.next().is_some() {
                return Err(UNSAFE);
            }
            let next = if sha == to {
                final_files.clone()
            } else {
                self.tree_files(sha)?
            };
            let diff = self.cmd(
                &[
                    "diff-tree",
                    "--root",
                    "--no-renames",
                    "-r",
                    "--no-commit-id",
                    "--name-only",
                    "-z",
                    sha,
                ],
                None,
                "",
            )?;
            let actual = diff
                .split_terminator('\0')
                .map(str::to_owned)
                .collect::<BTreeSet<_>>();
            let expected = names(&current, &next)
                .iter()
                .map(|k| self.prefix.clone() + k)
                .collect::<BTreeSet<_>>();
            if expected != actual || actual.is_empty() {
                return Err(UNSAFE);
            }
            tests = portable::verify(&next)?;
            commits.push(
                json!({"commit":sha,"subject":subject,"changed":actual.len(),"review":review}),
            );
            current = next;
            parent = sha.to_owned();
        }
        if parent != to {
            return Err(sync::DIVERGED);
        }
        Ok(json!({"commits":commits,"suite":tests}))
    }
}
