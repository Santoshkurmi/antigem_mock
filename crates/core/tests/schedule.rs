use antigem_mock_core::{
    Diagnostic,
    schedule::{Kind, Schedule, Send, Tick},
};
use serde_json::{Value, json};

const KINDS: &[Kind] = &[Kind::Start, Kind::Text, Kind::Text, Kind::Usage, Kind::End];

fn schedule(v: Value) -> Schedule {
    serde_json::from_value(v).unwrap()
}

#[test]
fn deterministic_absolute_offsets() {
    let s = schedule(json!({"headers_ms":25,"first_text_ms":50,"interval_ms":10,
        "usage_ms":15,"close_ms":2,"pauses":[{"before":"text","occurrence":2,"ms":20}]}));
    let expected = [0, 50, 80, 105, 115, 117];
    assert_eq!(
        s.compile(KINDS, true)
            .unwrap()
            .iter()
            .map(|t| t.at_ms)
            .collect::<Vec<_>>(),
        expected
    );
    let s = schedule(json!({"seed":71,"burst":2,"jitter_ms":19,"interval_ms":30}));
    let a = s.compile(KINDS, true).unwrap();
    assert_eq!(a, s.compile(KINDS, true).unwrap());
    assert_eq!(a[0].at_ms, a[1].at_ms);
    assert!((30..50).contains(&a[2].at_ms));
    assert_ne!(
        a,
        schedule(json!({"seed":72,"burst":2,"jitter_ms":19,"interval_ms":30}))
            .compile(KINDS, true)
            .unwrap()
    );
}

#[test]
fn heartbeats_do_not_change_due_time() {
    let s = schedule(json!({"first_text_ms":45,"heartbeat_ms":15}));
    let items = s.compile(KINDS, true).unwrap();
    assert_eq!(
        items[1],
        Tick {
            at_ms: 15,
            action: Send::Heartbeat
        }
    );
    assert_eq!(
        items[2],
        Tick {
            at_ms: 30,
            action: Send::Heartbeat
        }
    );
    assert_eq!(
        items[3],
        Tick {
            at_ms: 45,
            action: Send::Record(1)
        }
    );
    assert_eq!(
        s.compile(KINDS, false).unwrap_err(),
        Diagnostic("heartbeat_requires_sse")
    );
}

#[test]
fn precise_mutations() {
    for (action, order) in [
        ("swap", vec![0, 2, 1, 3, 4]),
        ("duplicate", vec![0, 1, 1, 2, 3, 4]),
        ("drop", vec![0, 2, 3, 4]),
    ] {
        let s = schedule(json!({"fault":{"at":"text","effect":action}}));
        let generated = s
            .compile(KINDS, true)
            .unwrap()
            .into_iter()
            .filter_map(|t| match t.action {
                Send::Record(i) => Some(i),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(generated, order);
    }
    let s = schedule(json!({"fault":{"at":"text","occurrence":2,"effect":"abort_after"}}));
    assert_eq!(s.compile(KINDS, true).unwrap()[3].action, Send::Abort);
}

#[test]
fn no_unbounded_schedule_or_unmatched_injection() {
    for invalid in [
        json!({"fault":{"at":"arguments","effect":"drop"}}),
        json!({"fault":{"at":"end","effect":"swap"}}),
        json!({"fault":{"at":"text","effect":"partial_arguments"}}),
        json!({"slice_bytes":0}),
        json!({"interval_ms":30000}),
        json!({"burst":0}),
        json!({"pauses":[{"before":"text","occurrence":0,"ms":1}]}),
    ] {
        assert!(schedule(invalid).compile(KINDS, true).is_err())
    }
}
