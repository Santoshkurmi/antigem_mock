use antigem_mock_core::{
    schedule::{Fault, Injection, Kind},
    streaming::{Mode, Stream, Transport},
    timeline::Archive,
};
use serde_json::json;

fn project() -> Stream {
    serde_json::from_value(json!({"schema":"antigem.stream/v1","family":"chat","transport":"sse","mode":"valid",
        "schedule":{"interval_ms":0,"headers_ms":7,"split_utf8":true},
        "records":[{"id":"first","kind":"text","bytes":"data: {\"choices\":[{\"delta\":{\"content\":\"hi 🌲\"}}]}\n\n"},
        {"id":"end","kind":"end","bytes":"data: [DONE]\n\n"}]})).unwrap()
}
#[test]
fn export_preserves_invalid_utf8_prefix() {
    let mut d = project();
    let live = d.preview().unwrap();
    assert_eq!(live.frames[1].at_ms, 7);
    assert_eq!(live.frames[1].pieces, 2);
    let offset = live.frames[1].boundaries[0];
    d.schedule.fault = Some(Injection {
        at: Kind::Text,
        occurrence: 1,
        effect: Fault::CutBytes,
        bytes: Some(offset),
    });
    assert_eq!(d.preview().unwrap_err().0, "fault_mode_required");
    d.mode = Mode::Fault;
    let broken = d.preview().unwrap();
    assert!(broken.interrupted);
    assert!(broken.result.text.is_empty());
    let raw = Archive::record(broken.timeline()).unwrap().playback();
    assert!(std::str::from_utf8(&raw).is_err());
    assert_eq!(raw.len(), offset);
    assert_eq!(broken.difference(&live)["same_payload"], false);
}
#[test]
fn strict_and_unsupported_surfaces() {
    let mut d = project();
    d.records.pop();
    assert_eq!(d.preview().unwrap_err().0, "missing_terminal");
    let mut d = project();
    d.records.reverse();
    assert_eq!(d.preview().unwrap_err().0, "invalid_event_order");
    let mut d = project();
    d.bookmarks.push("missing".into());
    assert_eq!(d.preview().unwrap_err().0, "missing_marker");
    d.transport = Transport::Json;
    assert_eq!(d.preview().unwrap_err().0, "unsupported_byte_edit");
}
#[test]
fn stable_ids_trace_time_without_changing_body() {
    let mut doc = project();
    let before = doc.preview().unwrap();
    doc.schedule.first_text_ms = 30;
    let after = doc.preview().unwrap();
    assert_eq!(before.digest, after.digest);
    let diff = before.difference(&after);
    assert_eq!(diff["same_payload"], true);
    assert!(
        diff["changed"]
            .as_array()
            .unwrap()
            .contains(&json!("event_first_1"))
    );
}
