//! Content-addressed before and after images. No ambient clock, absolute
//! filename or credential participates in the portable projection.
use super::*;
use tree::root;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Delta {
    path: String,
    before: Option<Entry>,
    after: Option<Entry>,
    staged: Option<Entry>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diff {
    schema: String,
    fixture: String,
    base: String,
    work: String,
    index: String,
    changes: Vec<Delta>,
    checksum: String,
}
impl Diff {
    fn checksum(&self) -> String {
        hash(&(
            &self.schema,
            &self.fixture,
            &self.base,
            &self.work,
            &self.index,
            &self.changes,
        ))
    }
    /// Rebuild both views from an independent input and the export only.
    pub fn verify(self, fixture: Fixture) -> Result<Value> {
        let mut p = Project::open(fixture)?;
        if self.schema != "antigem.virtual-diff/v1"
            || self.fixture != p.source
            || self.base != root(&p.base)
            || self.changes.len() > 768
            || self.checksum != self.checksum()
        {
            return Err(Diagnostic("damaged_diff"));
        }
        let mut previous = "";
        for d in &self.changes {
            if d.path.as_str() <= previous
                || p.fixture.policy.canonical(&d.path)? != d.path
                || d.before.as_ref() != p.base.get(&d.path).map(|n| &n.entry)
                || d.before == d.after && d.before == d.staged
            {
                return Err(STALE);
            }
            previous = &d.path;
            for (tree, item) in [
                (&mut p.files.work, &d.after),
                (&mut p.files.index, &d.staged),
            ] {
                if let Some(entry) = item {
                    let node = p.fixture.node(entry.clone(), 2, None)?;
                    if node.entry != *entry || node.entry.path != d.path {
                        return Err(PATH);
                    }
                    tree.insert(d.path.clone(), node);
                } else {
                    tree.remove(&d.path);
                }
            }
        }
        p.fixture.check_tree(&p.files.work)?;
        p.fixture.check_tree(&p.files.index)?;
        if self.work != root(&p.files.work) || self.index != root(&p.files.index) {
            return Err(Diagnostic("damaged_diff"));
        }
        Ok(
            json!({"synthetic":true,"verified":true,"work":self.work,"index":self.index,"changed":self.changes.len()}),
        )
    }
}
pub(super) fn paths<'a>(base: &'a Tree, files: &'a Files) -> BTreeSet<&'a str> {
    base.keys()
        .chain(files.work.keys())
        .chain(files.index.keys())
        .map(String::as_str)
        .collect()
}
impl Project {
    pub fn diff(&self) -> Result<Diff> {
        let mut changes = vec![];
        for path in paths(&self.base, &self.files) {
            let get = |tree: &Tree| tree.get(path).map(|v| v.entry.clone());
            let (before, after, staged) = (
                get(&self.base),
                get(&self.files.work),
                get(&self.files.index),
            );
            if before != after || before != staged {
                changes.push(Delta {
                    path: path.into(),
                    before,
                    after,
                    staged,
                });
            }
        }
        let mut diff = Diff {
            schema: "antigem.virtual-diff/v1".into(),
            fixture: self.source.clone(),
            base: root(&self.base),
            work: root(&self.files.work),
            index: root(&self.files.index),
            changes,
            checksum: String::new(),
        };
        diff.checksum = diff.checksum();
        crate::decode(
            &serde_json::to_vec(&diff).map_err(|_| BAD)?,
            crate::Format::Json,
        )?;
        Ok(diff)
    }
}
