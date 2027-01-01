//! Only these embedded, reviewed documents can be selected by name.
//! A project cannot inject a path, credential, worker or startup flag.
use super::*;

macro_rules! example {
    ($id:literal) => {
        (
            $id,
            include_bytes!(concat!(
                "../../../../../../examples/starters/",
                $id,
                ".json"
            ))
            .as_slice(),
        )
    };
}
const ITEMS: [(&str, &[u8]); 7] = [
    example!("inventory"),
    example!("shop"),
    example!("chat"),
    example!("media"),
    example!("saas"),
    example!("ledger"),
    example!("telemetry"),
];

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    ITEMS.iter().map(|(key, _)| *key)
}

fn available(id: &str) -> bool {
    id != "telemetry" || cfg!(feature = "realtime")
}
pub(super) fn list() -> Result<Value> {
    let mut rows = vec![];
    for (id, bytes) in ITEMS {
        let item = decode(bytes, Format::Json)?;
        rows.push(
            json!({"id":id,"title":item["title"],"detail":item["detail"],
        "requires":item["requires"],"available":available(id),"bytes":bytes.len()}),
        );
    }
    Ok(json!(rows))
}
pub(super) fn get(id: &str) -> Result<Value> {
    let bytes = ITEMS.iter().find(|(key, _)| *key == id).ok_or(INVALID)?.1;
    if !available(id) {
        return Err(Diagnostic("starter_requires_realtime"));
    }
    decode(bytes, Format::Json)
}
