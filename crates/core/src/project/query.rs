use super::*;
use tree::{access, parent, root};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    path: String,
    exists: Option<bool>,
    contains: Option<String>,
    equals: Option<String>,
    staged: Option<bool>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    exit: u8,
    stdout: String,
    #[serde(default)]
    stderr: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Build,
    Test,
    Command,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    kind: Kind,
    checks: Vec<Check>,
    success: Output,
    failure: Output,
}
impl Command {
    pub(super) fn validate(&self, p: &Policy) -> Result<()> {
        if !ident(&self.name)
            || self.success.exit != 0
            || self.failure.exit == 0
            || self.checks.len() > 32
        {
            return Err(BAD);
        }
        for o in [&self.success, &self.failure] {
            if !text_ok(&o.stdout) || !text_ok(&o.stderr) || o.stdout.len() + o.stderr.len() > 8192
            {
                return Err(BAD);
            }
        }
        for c in &self.checks {
            p.canonical(&c.path)?;
            if c.exists.is_none()
                && c.staged.is_none()
                && c.contains.is_none()
                && c.equals.is_none()
                || c.exists == Some(false) && (c.contains.is_some() || c.equals.is_some())
            {
                return Err(BAD);
            }
            for s in c.contains.iter().chain(&c.equals) {
                p.text(s)?;
            }
        }
        Ok(())
    }
}

fn bytes() -> usize {
    32768
}
fn page() -> usize {
    64
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    View,
    Status,
    Export,
    Stat {
        path: String,
    },
    List {
        #[serde(default)]
        path: String,
        #[serde(default)]
        offset: usize,
        #[serde(default = "page")]
        limit: usize,
    },
    Read {
        path: String,
        #[serde(default)]
        offset: usize,
        #[serde(default = "bytes")]
        limit: usize,
    },
    Search {
        query: String,
        #[serde(default)]
        offset: usize,
        #[serde(default = "page")]
        limit: usize,
    },
    Command {
        name: String,
    },
    Receipt {
        id: String,
    },
    Edit {
        id: String,
        expected: u64,
        change: Change,
        #[serde(default)]
        lose_reply: bool,
    },
}
fn window(mut rows: Vec<Value>, offset: usize, limit: usize, hidden: usize) -> Result<Value> {
    if !(1..=128).contains(&limit) || offset > rows.len() {
        return Err(BAD);
    }
    let total = rows.len();
    let next = (offset + limit < total).then_some(offset + limit);
    rows.truncate(offset + limit);
    Ok(
        json!({"items":&rows[offset..],"next":next,"total":total,"partial":next.is_some()||hidden>0,"skipped":hidden}),
    )
}

fn status(before: &Tree, after: &Tree, path: &str) -> &'static str {
    match (before.get(path), after.get(path)) {
        (Some(a), Some(b)) if a.digest != b.digest => "modified",
        (None, Some(_)) => "added",
        (Some(_), None) => "deleted",
        _ => "clean",
    }
}
fn staged(base: &Tree, files: &Files, path: &str) -> bool {
    status(base, &files.index, path) != "clean"
        && status(&files.index, &files.work, path) == "clean"
}
impl Project {
    fn run_command(&self, name: &str) -> Result<Value> {
        let d = self
            .fixture
            .commands
            .iter()
            .find(|c| c.name == name)
            .ok_or(Diagnostic("unknown_command_fixture"))?;
        let policy = &self.fixture.policy;
        let mut passed = true;
        for c in &d.checks {
            let key = policy.canonical(&c.path)?;
            let item = match access(&self.files.work, &key, false) {
                Ok(node) => Some(node),
                Err(MISSING) => None,
                Err(e) => return Err(e),
            };
            passed &= c.exists.is_none_or(|v| v == item.is_some());
            passed &= c
                .staged
                .is_none_or(|v| v == staged(&self.base, &self.files, &key));
            if c.contains.is_some() || c.equals.is_some() {
                let Some(Content::Text { text }) = item.map(|n| &n.entry.content) else {
                    passed = false;
                    continue;
                };
                if let Some(v) = &c.contains {
                    passed &= text.contains(&policy.text(v)?)
                }
                if let Some(v) = &c.equals {
                    passed &= text == &policy.text(v)?
                }
            }
        }
        Ok(
            json!({"command":d.name,"kind":d.kind,"simulated":true,"process_started":false,
            "output":if passed{&d.success}else{&d.failure},"work":root(&self.files.work),"index":root(&self.files.index)}),
        )
    }
    fn status(&self, owner: bool) -> Value {
        let mut rows = vec![];
        for path in export::paths(&self.base, &self.files) {
            if !owner
                && self.files.work.contains_key(path)
                && access(&self.files.work, path, false).is_err()
            {
                continue;
            }
            let index = status(&self.base, &self.files.index, path);
            let work = status(&self.files.index, &self.files.work, path);
            if index != "clean" || work != "clean" {
                rows.push(json!({"path":path,"index":index,"work":work}))
            }
        }
        json!({"simulated":true,"changes":rows,"work":root(&self.files.work),"index":root(&self.files.index)})
    }
    pub(super) fn query(&self, op: Request, owner: bool) -> Result<Value> {
        let work = &self.files.work;
        let config = &self.fixture;
        let policy = &config.policy;
        let mut result = match op {
            Request::Status => self.status(owner),
            Request::View => {
                let mut view = self.summary();
                view["files"] = json!(
                    work.iter()
                        .filter(|(k, _)| owner || access(work, k, false).is_ok())
                        .map(|(_, n)| config.describe(n))
                        .collect::<Vec<_>>()
                );
                view["git"] = self.status(owner);
                view["policy"] = json!(policy);
                view["commands"] =
                    json!(config.commands.iter().map(|c| &c.name).collect::<Vec<_>>());
                view
            }
            Request::Stat { path } => {
                let key = policy.canonical(&path)?;
                config.describe(access(work, &key, false)?)
            }
            Request::List {
                path,
                offset,
                limit,
            } => {
                let dir = if path.is_empty() {
                    path
                } else {
                    policy.canonical(&path)?
                };
                if !dir.is_empty() && !access(work, &dir, false)?.directory() {
                    return Err(PATH);
                }
                let (mut items, mut hidden) = (vec![], 0);
                for (key, n) in work.iter().filter(|(k, _)| parent(k) == dir) {
                    if access(work, key, false).is_err() {
                        hidden += 1;
                        continue;
                    }
                    items.push(config.describe(n))
                }
                window(items, offset, limit, hidden)?
            }
            Request::Read {
                path,
                offset,
                limit,
            } => {
                let key = policy.canonical(&path)?;
                let node = access(work, &key, false)?;
                let size = config.bytes(node);
                if !(1..=32768).contains(&limit) || offset > size {
                    return Err(Diagnostic("invalid_range"));
                }
                let end = offset.saturating_add(limit).min(size);
                let mut v = config.describe(node);
                match &node.entry.content {
                    Content::Directory => return Err(Diagnostic("expected_file")),
                    Content::Text { text } => {
                        v["text"] = text
                            .get(offset..end)
                            .ok_or(Diagnostic("invalid_utf8_range"))?
                            .into();
                    }
                    Content::Binary { handle } => {
                        v["handle"] = handle.clone().into();
                        v["octets"] = json!(&config.blobs[handle][offset..end])
                    }
                }
                v["offset"] = offset.into();
                v["partial"] = (end < size).into();
                v["next"] = json!((end < size).then_some(end));
                v
            }
            Request::Search {
                query,
                offset,
                limit,
            } => {
                if query.is_empty() || query.len() > 2048 {
                    return Err(BAD);
                }
                let query = policy.text(&query)?;
                let (mut matches, mut hidden) = (vec![], 0);
                for (key, n) in work {
                    if access(work, key, false).is_err() {
                        hidden += 1;
                        continue;
                    }
                    if let Content::Text { text } = &n.entry.content
                        && let Some(at) = text.find(&query)
                    {
                        matches.push(json!({"path":key,"byte":at,"count":text.matches(&query).count(),"digest":n.digest}))
                    }
                }
                window(matches, offset, limit, hidden)?
            }
            Request::Command { name } => self.run_command(&name)?,
            _ => return Err(BAD),
        };
        result["project_revision"] = self.revision.into();
        result["synthetic"] = true.into();
        Ok(result)
    }
}
