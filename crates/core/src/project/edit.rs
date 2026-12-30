use super::*;
use tree::{access, create_at, root};

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Create {
        path: String,
        content: Content,
    },
    Replace {
        path: String,
        before: String,
        content: Content,
    },
    Patch {
        path: String,
        before: String,
        old: String,
        text: String,
    },
    Rename {
        path: String,
        before: String,
        to: String,
    },
    Remove {
        path: String,
        before: String,
    },
    Permissions {
        path: String,
        before: String,
        mode: Mode,
    },
    Stage {
        path: String,
        before: Option<String>,
    },
    StageAll {
        before: String,
    },
    Unstage,
    Snapshot {
        name: String,
    },
    Restore {
        name: String,
    },
    DropSnapshot {
        name: String,
    },
}

fn compare(node: &Node, before: &str) -> Result<()> {
    if node.digest != before {
        Err(STALE)
    } else {
        Ok(())
    }
}
fn file<'a>(tree: &'a Tree, key: &str, before: &str) -> Result<&'a Node> {
    let n = access(tree, key, true)?;
    compare(n, before)?;
    if n.directory() {
        return Err(Diagnostic("expected_file"));
    }
    Ok(n)
}
fn contains(root: &str, key: &str) -> bool {
    root == key || key.strip_prefix(root).is_some_and(|v| v.starts_with('/'))
}
fn writable_changes(old: &Tree, new: &Tree) -> Result<()> {
    for key in old.keys().chain(new.keys()) {
        if old.get(key).map(|v| &v.digest) == new.get(key).map(|v| &v.digest) {
            continue;
        }
        if new.contains_key(key) {
            access(new, key, true)?;
        } else {
            access(old, key, true)?;
        }
    }
    Ok(())
}

impl Project {
    fn change(
        &self,
        files: &mut Files,
        snapshots: &mut BTreeMap<String, Files>,
        op: Change,
        rev: u64,
        owner: bool,
    ) -> Result<()> {
        let work = &mut files.work;
        let policy = &self.fixture.policy;
        match op {
            Change::Create { path, content } => {
                let path = policy.canonical(&path)?;
                create_at(work, &path)?;
                let node = self.fixture.node(
                    Entry {
                        path: path.clone(),
                        content,
                        mode: Mode::default(),
                    },
                    rev,
                    None,
                )?;
                work.insert(path, node);
            }
            Change::Replace {
                path,
                before,
                content,
            } => {
                let path = policy.canonical(&path)?;
                let old = file(work, &path, &before)?;
                if matches!(content, Content::Directory) {
                    return Err(BAD);
                }
                let mut next = old.entry.clone();
                next.content = content;
                let node = self.fixture.node(next, rev, Some(old))?;
                work.insert(path, node);
            }
            Change::Patch {
                path,
                before,
                old,
                text,
            } => {
                let path = policy.canonical(&path)?;
                let prev = file(work, &path, &before)?;
                let needle = policy.text(&old)?;
                let replacement = policy.text(&text)?;
                let mut next = prev.entry.clone();
                let Content::Text { text: body } = &mut next.content else {
                    return Err(Diagnostic("binary_patch"));
                };
                if needle.is_empty()
                    || body.find(&needle).is_none()
                    || body.find(&needle) != body.rfind(&needle)
                {
                    return Err(Diagnostic("patch_context"));
                }
                *body = body.replacen(&needle, &replacement, 1);
                let node = self.fixture.node(next, rev, Some(prev))?;
                work.insert(path, node);
            }
            Change::Rename { path, before, to } => {
                let path = policy.canonical(&path)?;
                let dest = policy.canonical(&to)?;
                if contains(&path, &dest) {
                    return Err(PATH);
                }
                compare(access(work, &path, true)?, &before)?;
                create_at(work, &dest)?;
                let mut moved = vec![];
                for (key, old) in work.iter().filter(|(k, _)| contains(&path, k)) {
                    access(work, key, true)?;
                    let mut next = old.entry.clone();
                    next.path = format!("{}{}", dest, &key[path.len()..]);
                    let node = self.fixture.node(next, rev, Some(old))?;
                    moved.push((key.clone(), node))
                }
                for (from, to) in moved {
                    work.remove(&from);
                    if work.insert(to.entry.path.clone(), to).is_some() {
                        return Err(CONFLICT);
                    }
                }
            }
            Change::Remove { path, before } => {
                let key = policy.canonical(&path)?;
                compare(access(work, &key, true)?, &before)?;
                if work.keys().any(|k| k != &key && contains(&key, k)) {
                    return Err(Diagnostic("directory_not_empty"));
                }
                work.remove(&key);
            }
            Change::Permissions { path, before, mode } => {
                if !owner {
                    return Err(DENIED);
                }
                let key = policy.canonical(&path)?;
                let old = work.get(&key).ok_or(MISSING)?;
                compare(old, &before)?;
                let mut next = old.entry.clone();
                next.mode = mode;
                let node = self.fixture.node(next, rev, Some(old))?;
                work.insert(key, node);
            }
            Change::Stage { path, before } => {
                let key = policy.canonical(&path)?;
                if let Some(item) = work.get(&key) {
                    access(work, &key, true)?;
                    compare(item, before.as_deref().ok_or(STALE)?)?;
                    files.index.insert(key, item.clone());
                } else {
                    if before.is_some() {
                        return Err(STALE);
                    }
                    access(&files.index, &key, true)?;
                    files.index.remove(&key);
                }
            }
            Change::StageAll { before } => {
                if root(work) != before {
                    return Err(STALE);
                }
                if !owner {
                    writable_changes(&files.index, work)?;
                }
                files.index = work.clone()
            }
            Change::Unstage => {
                if !owner {
                    writable_changes(&files.index, &self.base)?
                }
                files.index = self.base.clone()
            }
            Change::Snapshot { name } => {
                if !ident(&name) || name == "initial" {
                    return Err(BAD);
                }
                if snapshots.len() >= 8 {
                    return Err(LIMIT);
                }
                if snapshots.insert(name, files.clone()).is_some() {
                    return Err(CONFLICT);
                }
            }
            Change::Restore { name } => {
                if !owner {
                    return Err(DENIED);
                }
                let mut restored = if name == "initial" {
                    Files {
                        work: self.base.clone(),
                        index: self.base.clone(),
                    }
                } else {
                    snapshots.get(&name).cloned().ok_or(MISSING)?
                };
                for node in restored.work.values_mut() {
                    *node = self.fixture.node(node.entry.clone(), rev, Some(node))?;
                }
                *files = restored
            }
            Change::DropSnapshot { name } => {
                if !owner {
                    return Err(DENIED);
                }
                snapshots.remove(&name).ok_or(MISSING)?;
            }
        }
        self.fixture.check_tree(&files.work)?;
        self.fixture.check_tree(&files.index)
    }
    pub(super) fn edit(
        &mut self,
        actor: &str,
        id: String,
        expected: u64,
        change: Change,
        lose: bool,
    ) -> Result<Value> {
        if !ident(&id) {
            return Err(BAD);
        }
        let intent = hash(&(expected, &change));
        let key = (actor.into(), id.clone());
        if let Some(old) = self.receipts.get(&key) {
            if old.intent != intent {
                return Err(Diagnostic("operation_conflict"));
            }
            return Ok(old.value.clone());
        }
        if self.revision != expected {
            return Err(CONFLICT);
        }
        if self.receipts.len() >= 1024 {
            return Err(LIMIT);
        }
        let rev = self.revision + 1;
        let mut next = self.files.clone();
        let mut snaps = self.snapshots.clone();
        let kind = json!(change)["kind"].clone();
        self.change(&mut next, &mut snaps, change, rev, actor == "owner")?;
        let value = json!({"id":id,"actor":actor,"kind":kind,"revision":rev,"previous_revision":self.revision,"intent":intent,
            "before":root(&self.files.work),"after":root(&next.work),"index":root(&next.index),"synthetic":true});
        self.revision = rev;
        self.files = next;
        self.snapshots = snaps;
        self.receipts.insert(
            key,
            Receipt {
                intent,
                value: value.clone(),
            },
        );
        if lose {
            Err(Diagnostic("project_reply_lost"))
        } else {
            Ok(value)
        }
    }
}
