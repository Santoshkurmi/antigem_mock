use super::*;
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unicode {
    Exact,
    Nfc,
    Nfd,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lines {
    Preserve,
    Lf,
    Crlf,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub case_sensitive: bool,
    pub unicode: Unicode,
    pub lines: Lines,
    pub bytes: usize,
    pub entries: usize,
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Mode {
    pub readable: bool,
    pub writable: bool,
    pub available: bool,
}
impl Default for Mode {
    fn default() -> Self {
        Self {
            readable: true,
            writable: true,
            available: true,
        }
    }
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Content {
    Directory,
    Text { text: String },
    Binary { handle: String },
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub content: Content,
    #[serde(default)]
    pub mode: Mode,
}

pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}
impl Policy {
    pub(super) fn check(&self) -> Result<()> {
        if !(1..=256).contains(&self.entries) || !(1..=262144).contains(&self.bytes) {
            return Err(LIMIT);
        }
        Ok(())
    }
    pub fn canonical(&self, path: &str) -> Result<String> {
        if path.len() > 1024 {
            return Err(PATH);
        }
        let raw = if self.case_sensitive {
            path.to_owned()
        } else {
            path.to_lowercase()
        };
        let key = match self.unicode {
            Unicode::Exact => raw,
            Unicode::Nfc => raw.nfc().collect(),
            Unicode::Nfd => raw.nfd().collect(),
        };
        if key.len() > 240
            || key.split('/').count() > 16
            || crate::pack::sensitive(&key)
            || key
                .chars()
                .any(|c| c.is_control() || matches!(c, ':' | '\\' | '\u{202e}' | '\u{202d}'))
            || key.split('/').any(|p| {
                p.is_empty()
                    || p.len() > 64
                    || p.trim() != p
                    || p.ends_with('.')
                    || p == ".."
                    || p == "."
            })
        {
            return Err(PATH);
        }
        Ok(key)
    }
    pub(super) fn text(&self, text: &str) -> Result<String> {
        if !text_ok(text) {
            return Err(BAD);
        }
        let normalized = match self.lines {
            Lines::Preserve => text.into(),
            Lines::Lf => text.replace("\r\n", "\n").replace('\r', "\n"),
            Lines::Crlf => text
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\n', "\r\n"),
        };
        if normalized.len() > 32768 {
            return Err(LIMIT);
        }
        Ok(normalized)
    }
}
impl Node {
    pub(super) fn check(&self, write: bool) -> Result<()> {
        let mode = &self.entry.mode;
        if !mode.available {
            return Err(OFFLINE);
        }
        if !mode.readable || write && !mode.writable {
            return Err(DENIED);
        }
        Ok(())
    }
    pub(super) fn directory(&self) -> bool {
        self.entry.content == Content::Directory
    }
}
impl Fixture {
    pub(super) fn node(
        &self,
        mut entry: Entry,
        revision: u64,
        old: Option<&Node>,
    ) -> Result<Arc<Node>> {
        entry.path = self.policy.canonical(&entry.path)?;
        let blob = match &mut entry.content {
            Content::Directory => None,
            Content::Text { text } => {
                *text = self.policy.text(text)?;
                None
            }
            Content::Binary { handle } => Some(hash(
                self.blobs
                    .get(handle)
                    .ok_or(Diagnostic("unknown_binary_handle"))?,
            )),
        };
        let digest = hash(&(&entry, &blob));
        Ok(Arc::new(Node {
            entry,
            digest,
            revision,
            created_ms: old.map_or(revision, |v| v.created_ms),
            modified_ms: revision,
        }))
    }
    pub(super) fn bytes(&self, node: &Node) -> usize {
        match &node.entry.content {
            Content::Directory => 0,
            Content::Text { text } => text.len(),
            Content::Binary { handle } => self.blobs[handle].len(),
        }
    }
    pub(super) fn size(&self, tree: &Tree) -> usize {
        tree.values().map(|n| self.bytes(n)).sum()
    }
    pub(super) fn describe(&self, node: &Node) -> Value {
        let kind = match node.entry.content {
            Content::Directory => "directory",
            Content::Text { .. } => "text",
            Content::Binary { .. } => "binary",
        };
        json!({"path":node.entry.path,"kind":kind,"bytes":self.bytes(node),"mode":node.entry.mode,
           "digest":node.digest,"revision":node.revision,"created_ms":node.created_ms,"modified_ms":node.modified_ms})
    }
    pub(super) fn check_tree(&self, tree: &Tree) -> Result<()> {
        if tree.len() > self.policy.entries || self.size(tree) > self.policy.bytes {
            return Err(LIMIT);
        }
        if tree
            .values()
            .map(|n| serde_json::to_vec(&n.entry).map_or(usize::MAX, |v| v.len()))
            .fold(0, usize::saturating_add)
            > 262144
        {
            return Err(LIMIT);
        }
        for path in tree.keys() {
            let dir = parent(path);
            if !dir.is_empty() && !tree.get(dir).is_some_and(|n| n.directory()) {
                return Err(Diagnostic("missing_directory"));
            }
        }
        Ok(())
    }
}
pub(super) fn root(tree: &Tree) -> String {
    hash(
        &tree
            .iter()
            .map(|(p, n)| (p, &n.digest))
            .collect::<BTreeMap<_, _>>(),
    )
}
pub(super) fn access<'a>(tree: &'a Tree, key: &str, write: bool) -> Result<&'a Node> {
    let node = tree.get(key).ok_or(MISSING)?;
    node.check(write)?;
    let mut dir = parent(key);
    while !dir.is_empty() {
        tree.get(dir).ok_or(MISSING)?.check(write)?;
        dir = parent(dir);
    }
    Ok(node)
}
pub(super) fn create_at(tree: &Tree, key: &str) -> Result<()> {
    if tree.contains_key(key) {
        return Err(CONFLICT);
    }
    let p = parent(key);
    if !p.is_empty() && !access(tree, p, true)?.directory() {
        return Err(PATH);
    }
    Ok(())
}
