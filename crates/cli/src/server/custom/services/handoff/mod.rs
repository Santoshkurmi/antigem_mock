//! Versioned engineering handoff. No filesystem or transport authority.
use super::*;
mod build;
mod diagrams;
mod types;
const EDITION: &str = "antigem.handoff/v1.0";
const BAD_HANDOFF: Diagnostic = Diagnostic("invalid_handoff");
type Notes = BTreeMap<String, String>;

#[derive(Default)]
pub(super) struct Desk {
    pending: Option<Package>,
    current: Option<Package>,
    previous: Option<Package>,
}
struct Package {
    project: String,
    revision: u64,
    reference: String,
    base: Option<String>,
    id: String,
    notes: Notes,
    public: Value,
    files: BTreeMap<String, String>,
}

impl Package {
    fn summary(&self, stale: bool) -> Value {
        json!({"id":self.id,"generator":EDITION,"source":self.public["source"],"revision":self.revision,
            "project":self.project,"reference":self.reference,"stale":stale,"base":self.base,
            "operations":self.public["operations"].as_object().unwrap().len(),"annotations":self.notes.len(),
            "files":self.files.iter().map(|(key,value)|json!({"format":key,"bytes":value.len(),"sha256":hash(value.as_bytes())})).collect::<Vec<_>>()})
    }
}

pub(super) fn portable(plan: &Plan, book: &reference::Book) -> Result<BTreeMap<String, String>> {
    Ok(build::package(plan, book, Notes::new(), None, 1)?.files)
}
impl Desk {
    pub(super) fn act(
        &mut self,
        plan: &Plan,
        rev: u64,
        refs: &reference::Desk,
        op: Operation,
    ) -> Result<Value> {
        let same = |v: &&Package| v.project == plan.source.id;
        let current = self.current.as_ref().filter(same);
        let head = current.map(|v| v.id.clone());
        let live = |p: &Package| refs.live(plan, rev, &p.reference).is_ok();
        match op {
            Operation::HandoffStatus {} => (),
            Operation::HandoffPrepare {
                expected,
                reference,
                base,
                notes,
            } if expected == rev && base == head => {
                let book = refs.live(plan, rev, &reference)?;
                let mut saved = current.map(|p| p.notes.clone()).unwrap_or_default();
                for (key, text) in notes {
                    if !book.index["operations"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v["id"] == key)
                        || text.len() > 512
                        || text.chars().any(char::is_control)
                        || mock_core::pack::sensitive(&text)
                        || text.contains(['<', '>', '`'])
                    {
                        return Err(BAD_HANDOFF);
                    }
                    if text.trim().is_empty() {
                        saved.remove(&key);
                    } else {
                        saved.insert(key, text);
                    }
                }
                if saved.len() > 128 || json!(&saved).to_string().len() > 16384 {
                    return Err(LIMIT);
                }
                let candidate = build::package(plan, book, saved, current, rev)?;
                if self
                    .pending
                    .as_ref()
                    .filter(same)
                    .is_some_and(|p| live(p) && p.id != candidate.id)
                {
                    return Err(STALE_PROJECT);
                }
                self.pending = Some(candidate);
            }
            Operation::HandoffCommit { expected, ref id } if expected == rev => {
                if head.as_ref() == Some(id) {
                    if !live(current.unwrap()) {
                        return Err(STALE_PROJECT);
                    }
                } else {
                    self.pending
                        .as_ref()
                        .filter(same)
                        .filter(|p| p.id == *id && p.base == head && live(p))
                        .ok_or(STALE_PROJECT)?;
                    self.previous = self.current.take().filter(|b| b.project == plan.source.id);
                    self.current = self.pending.take();
                }
            }
            Operation::HandoffCancel { expected, ref id } if expected == rev => {
                if let Some(p) = self.pending.as_ref().filter(same) {
                    if p.id != *id {
                        return Err(STALE_PROJECT);
                    }
                    self.pending.take();
                }
            }
            Operation::HandoffRestore { expected, ref id } if expected == rev => {
                if head.as_ref() != Some(id) {
                    self.previous
                        .as_ref()
                        .filter(same)
                        .filter(|p| p.id == *id)
                        .ok_or(STALE_PROJECT)?;
                    std::mem::swap(&mut self.current, &mut self.previous);
                }
            }
            Operation::HandoffRead {
                ref id,
                format,
                offset,
            } => {
                let p = current.filter(|p| p.id == *id).ok_or(STALE_PROJECT)?;
                let mut page = reference::page(
                    p.files.get(&format).ok_or(BAD_HANDOFF)?,
                    offset.unwrap_or(0),
                )?;
                page["stale"] = json!(!live(p));
                return Ok(page);
            }
            _ => return Err(STALE_PROJECT),
        }
        let view = |v: &Package| v.summary(!live(v));
        Ok(
            json!({"project":plan.source.id,"revision":rev,"staged":self.pending.as_ref().filter(same).map(view),
         "current":self.current.as_ref().filter(same).map(view),"previous":self.previous.as_ref().filter(same).map(view)}),
        )
    }
}
