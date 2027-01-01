//! Local contracts are derived from a compiled project, never from request history.
use super::*;
mod catalog;
mod formats;
mod pages;

const GENERATOR: &str = "antigem.reference/v1.0";
const BAD_DOC: Diagnostic = Diagnostic("invalid_reference");
const DENY_DOC: Diagnostic = Diagnostic("reference_denied");
const TYPES: [&str; 7] = [
    "index", "openapi", "schema", "asyncapi", "html", "markdown", "pdf",
];

#[derive(Default)]
pub(super) struct Desk {
    staged: Option<Book>,
    current: Option<Book>,
    previous: Option<Book>,
}

pub(super) struct Book {
    pub(super) index: Value,
    pub(super) id: String,
    pub(super) files: BTreeMap<String, String>,
}

pub(super) fn source(plan: &Plan) -> String {
    hash(json!(&plan.source).to_string().as_bytes())
}

impl Book {
    pub(super) fn generate(plan: &Plan, revision: u64) -> Result<Self> {
        let index = catalog::build(plan, revision)?;
        let serialized = index.to_string();
        if serialized.len() > 262_144 {
            return Err(LIMIT);
        }
        let mut files = formats::exports(&index)?;
        files.insert("index".into(), serialized);
        pages::render(&index, &mut files)?;
        if files.values().any(|v| v.len() > 524_288) {
            return Err(LIMIT);
        }
        let id = hash(json!(files).to_string().as_bytes());
        Ok(Self { index, id, files })
    }
    fn summary(&self, revision: u64, active: &str) -> Value {
        json!({"id":self.id,"project":self.index["project"],"source":self.index["source"],
            "revision":self.index["revision"],"generator":GENERATOR,
            "stale":self.index["source"]!=active||self.index["revision"]!=revision,
            "operations":self.index["operations"].as_array().unwrap().len(),
            "files":self.files.iter().map(|(k,v)|json!({"format":k,"bytes":v.len(),"sha256":hash(v.as_bytes())})).collect::<Vec<_>>()})
    }
}

pub(super) fn page(value: &str, offset: usize) -> Result<Value> {
    if !value.is_char_boundary(offset) {
        return Err(BAD_DOC);
    }
    let mut end = value.len().min(offset + 24_576);
    while !value.is_char_boundary(end) {
        end -= 1
    }
    Ok(
        json!({"offset":offset,"text":&value[offset..end],"next":(end<value.len()).then_some(end),
        "bytes":value.len(),"sha256":hash(value.as_bytes())}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Try {
    operation: String,
    id: Option<String>,
    body: Option<Value>,
    query: Option<String>,
    if_match: Option<String>,
}
impl Desk {
    pub(super) fn live(&self, plan: &Plan, revision: u64, id: &str) -> Result<&Book> {
        self.current
            .as_ref()
            .filter(|b| {
                b.id == id && b.index["revision"] == revision && b.index["source"] == source(plan)
            })
            .ok_or(STALE_PROJECT)
    }

    pub(super) fn act(&mut self, plan: &Plan, rev: u64, op: Operation) -> Result<Value> {
        let project = &plan.source.id;
        let active = source(plan);
        let same = |v: &&Book| v.index["project"] == *project;
        let summary = |b: &Book| b.summary(rev, &active);
        match op {
            Operation::ReferenceStatus {} => (),
            Operation::ReferencePrepare { expected } if expected == rev => {
                let book = Book::generate(plan, rev)?;
                if self.staged.as_ref().is_some_and(|b| {
                    b.index["project"] == *project && b.index["revision"] == rev && b.id != book.id
                }) {
                    return Err(STALE_PROJECT);
                }
                self.staged = Some(book);
            }
            Operation::ReferenceCommit { expected, ref id } if expected == rev => {
                if self.current.as_ref().is_some_and(|b| b.id == *id) {
                    self.live(plan, rev, id)?;
                    if self.staged.as_ref().is_some_and(|b| b.id == *id) {
                        self.staged.take();
                    }
                } else {
                    self.staged
                        .as_ref()
                        .filter(same)
                        .filter(|b| {
                            b.id == *id && b.index["revision"] == rev && b.index["source"] == active
                        })
                        .ok_or(STALE_PROJECT)?;
                    self.previous = self
                        .current
                        .take()
                        .filter(|b| b.index["project"] == *project);
                    self.current = self.staged.take();
                }
            }
            Operation::ReferenceCancel { expected, ref id } if expected == rev => {
                if let Some(b) = self.staged.as_ref().filter(same) {
                    if b.id != *id {
                        return Err(STALE_PROJECT);
                    }
                    self.staged.take();
                }
            }
            Operation::ReferenceRestore { expected, ref id } if expected == rev => {
                if !self.current.as_ref().is_some_and(|b| b.id == *id) {
                    self.previous
                        .as_ref()
                        .filter(same)
                        .filter(|b| b.id == *id)
                        .ok_or(STALE_PROJECT)?;
                    std::mem::swap(&mut self.current, &mut self.previous);
                }
            }
            Operation::ReferenceRead {
                ref id,
                ref format,
                offset,
            } => {
                let book = self
                    .current
                    .as_ref()
                    .filter(same)
                    .filter(|b| b.id == *id)
                    .ok_or(STALE_PROJECT)?;
                if !TYPES.contains(&format.as_str()) {
                    return Err(BAD_DOC);
                }
                let mut row = page(&book.files[format], offset.unwrap_or(0))?;
                row["reference"] = summary(book);
                return Ok(row);
            }
            Operation::ReferenceTry {
                expected,
                ref id,
                request,
            } if expected == rev => {
                let b = self.live(plan, rev, id)?;
                return attempt(plan, b, request);
            }
            _ => return Err(STALE_PROJECT),
        }
        Ok(
            json!({"revision":rev,"source":active,"generator":GENERATOR,"current":self.current.as_ref().filter(same).map(summary),
        "previous":self.previous.as_ref().filter(same).map(summary),"staged":self.staged.as_ref().filter(same).map(summary)}),
        )
    }
}

fn attempt(plan: &Plan, book: &Book, input: Try) -> Result<Value> {
    let op = book.index["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|op| op["id"] == input.operation && op["try"] == true)
        .ok_or(DENY_DOC)?;
    let service = op["service"].as_str().ok_or(BAD_DOC)?;
    let mut path = op["route"].as_str().ok_or(BAD_DOC)?.to_owned();
    if path.contains("{id}") {
        let id = input.id.as_deref().filter(|s| safe(s)).ok_or(BAD_DOC)?;
        path = path.replace("{id}", id);
    } else if input.id.is_some() {
        return Err(BAD_DOC);
    }
    if let Some(q) = input.query {
        if op["operation"] != "list" || q.len() > 1024 || q.contains(['#', '?', '/', '\\']) {
            return Err(BAD_DOC);
        }
        path.push('?');
        path.push_str(&q);
    }
    if let Some(body) = &input.body {
        files::screen(body)?
    }
    // No host database, network, cookies, sessions or authorization supplied by the caller.
    let mut fork = data::Store::default();
    fork.bind(plan)?;
    let call = json!({"service":service,"tenant":"default","run":"example","actor":"reader","method":op["method"],
        "path":path,"preview":true,"body":input.body,"if_match":input.if_match,"idempotency_key":"example"});
    let answer = fork.call(plan, serde_json::from_value(call).map_err(|_| BAD_DOC)?, 0)?;
    files::screen(&answer["body"])?;
    if answer.to_string().len() > 65_536 {
        return Err(LIMIT);
    }
    Ok(json!({"operation":input.operation,"isolated":true,"committed":false,"response":answer}))
}
