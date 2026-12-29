use super::{
    State,
    routes::{Reply, error, json_reply},
};
use mock_core::{
    Diagnostic, Format, Result, decode,
    graph::{Controls, Program, duplicate},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Default)]
pub struct Workspace {
    revision: u64,
    document: Option<Value>,
}
impl Workspace {
    pub fn view(&self) -> Value {
        json!({"revision":self.revision,"document":self.document})
    }
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Edit {
    action: String,
    document: Value,
    expected: u64,
    controls: Controls,
    name: String,
    compare: Value,
    flow: String,
    ids: Vec<String>,
    source: Vec<String>,
    format: String,
}
fn apply(s: &State, mut edit: Edit) -> Result<Value> {
    let bad = Diagnostic("invalid_graph_command");
    match edit.action.as_str() {
        "example" => {
            let bytes: &[u8] = match edit.name.as_str() {
                "repair" => include_bytes!("../../../../examples/repair.graph.json"),
                "join" => include_bytes!("../../../../examples/join.graph.json"),
                _ => return Err(bad),
            };
            return decode(bytes, Format::Json);
        }
        "parse" => {
            let format = match edit.format.as_str() {
                "yaml" => Format::Yaml,
                "json" => Format::Json,
                _ => return Err(bad),
            };
            let v = decode(edit.source.concat().as_bytes(), format)?;
            Program::compile(v.clone())?;
            return Ok(v);
        }
        "duplicate" => {
            let ids = duplicate(&mut edit.document, &edit.flow, &edit.ids)?;
            return Ok(json!({"document":edit.document,"remapped":ids}));
        }
        _ => {}
    }
    let plan = Program::compile(edit.document.clone())?;
    match edit.action.as_str() {
        "check" => Ok(plan.review()),
        "run" => Ok(json!(plan.run(edit.controls)?)),
        "compare" => {
            let right = Program::compile(edit.compare)?;
            let full = || Controls {
                ignore_breakpoints: true,
                ..Default::default()
            };
            Ok(plan.run(full())?.compare(&right.run(full())?))
        }
        "save" => {
            let mut data = s.graph.lock().unwrap();
            if data.revision != edit.expected {
                return Err(Diagnostic("stale_revision"));
            }
            data.revision = data.revision.checked_add(1).ok_or(bad)?;
            data.document = Some(edit.document);
            Ok(json!({"revision":data.revision,"digest":plan.fingerprint}))
        }
        _ => Err(bad),
    }
}
pub fn control(s: &State, bytes: &[u8]) -> Reply {
    let Ok(c) = mock_core::parse(bytes, Format::Json) else {
        return error(400, "invalid_graph_command");
    };
    match apply(s, c) {
        Ok(v) => json_reply(200, v),
        Err(e) => error(if e.0 == "stale_revision" { 409 } else { 400 }, e.0),
    }
}
