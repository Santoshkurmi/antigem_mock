use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub schema: String,
    pub id: String,
    pub actor: String,
    pub files: BTreeMap<String, String>,
    pub steps: Vec<Step>,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Action {
    Replace,
    Restore,
    AssertText,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Fault {
    #[default]
    None,
    Cancel,
    Revoke,
    Expire,
    SwapFile,
    SwapDirectory,
    Link,
    HardLink,
    ReadOnly,
    DiskFull,
    Interrupt,
    LostAck,
    LostReceipt,
    Ambiguous,
    Hold,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub id: String,
    pub action: Action,
    pub path: String,
    pub text: Option<String>,
    pub before: Option<String>,
    pub expected: Option<u64>,
    #[serde(default)]
    pub fault: Fault,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub step: Step,
    pub revision: u64,
    pub pre: String,
    pub post: String,
    pub replacement: String,
}
pub(super) fn path_ok(s: &str) -> bool {
    s.len() <= 160
        && s.split('/').count() <= 4
        && !mock_core::pack::sensitive(s)
        && s.split('/').all(|v| {
            !v.is_empty()
                && v.len() <= 48
                && !v.starts_with('.')
                && !v.ends_with('.')
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn safe(s: &str) -> bool {
    mock_core::session::name(s) && !mock_core::pack::sensitive(s)
}
fn text_ok(s: &str) -> bool {
    s.len() <= 16384 && !mock_core::pack::sensitive(s)
}
impl Plan {
    pub fn review(&self) -> Result<Vec<Request>> {
        if self.schema != "antigem.workspace/v1"
            || !safe(&self.id)
            || !safe(&self.actor)
            || !(1..=16).contains(&self.files.len())
            || !(1..=16).contains(&self.steps.len())
            || json!(self).to_string().len() > 98304
        {
            return Err(BAD);
        }
        for (name, body) in &self.files {
            let prefix = format!("{name}/");
            if !path_ok(name) || !text_ok(body) || self.files.keys().any(|p| p.starts_with(&prefix))
            {
                return Err(BAD);
            }
        }
        let mut view = self.files.clone();
        let mut revision = 1;
        let mut ids = BTreeSet::new();
        let mut out = vec![];
        for (n, s) in self.steps.iter().enumerate() {
            let old = view.get_mut(&s.path).ok_or(BAD)?;
            if !safe(&s.id)
                || !ids.insert(&s.id)
                || s.expected.is_some_and(|v| v != revision)
                || s.before
                    .as_ref()
                    .is_some_and(|v| v != &digest(old.as_bytes()))
                || s.fault != Fault::None
                    && (s.action != Action::Replace || n + 1 != self.steps.len())
                || s.fault == Fault::SwapDirectory && !s.path.contains('/')
            {
                return Err(BAD);
            }
            let replacement = match s.action {
                Action::Replace | Action::AssertText => s.text.clone().ok_or(BAD)?,
                Action::Restore if s.text.is_none() => self.files[&s.path].clone(),
                _ => return Err(BAD),
            };
            if !text_ok(&replacement) || s.action != Action::AssertText && *old == replacement {
                return Err(BAD);
            }
            let after = if s.action == Action::AssertText {
                old.as_str()
            } else {
                &replacement
            };
            out.push(Request {
                step: s.clone(),
                revision,
                pre: digest(old.as_bytes()),
                post: digest(after.as_bytes()),
                replacement: replacement.clone(),
            });
            if s.action != Action::AssertText {
                *old = replacement;
                revision += 1;
            }
        }
        Ok(out)
    }
    pub fn preview(&self) -> Result<Value> {
        let requests = self.review()?;
        let mut files = self.files.clone();
        let mut rows = vec![];
        for r in requests {
            let s = r.step;
            rows.push(json!({"id":s.id,"path":s.path,"revision":r.revision,"action":s.action,
                "before_sha256":r.pre,"after_sha256":r.post,"before":files[&s.path],"requested":r.replacement,"fault":s.fault}));
            if s.action != Action::AssertText {
                files.insert(s.path, r.replacement);
            }
        }
        Ok(
            json!({"preview":true,"effects":0,"job":self.id,"actor":self.actor,
          "steps":rows,"files":self.files,"review_digest":hash(self),"target":"linux-x86_64-private-tmpfs"}),
        )
    }
}
