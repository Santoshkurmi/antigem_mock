use antigem_mock_core::*;
use std::ops::ControlFlow;

const JSON: &[u8] = include_bytes!("../../../fixtures/turn.json");
const YAML: &[u8] = include_bytes!("../../../fixtures/turn.yaml");
const LINES: &str = include_str!("../../../fixtures/expected.jsonl");

#[derive(Default)]
struct Capture {
    events: Vec<Event>,
    stop: Option<usize>,
}
impl Sink for Capture {
    fn send(&mut self, e: &Event) -> Result<ControlFlow<()>> {
        if self.stop == Some(self.events.len()) {
            return Ok(ControlFlow::Break(()));
        }
        self.events.push(e.clone());
        Ok(ControlFlow::Continue(()))
    }
}
fn plan() -> Plan {
    Plan::from_bytes(JSON, Format::Json).unwrap()
}
fn script() -> Script {
    plan().script().clone()
}

#[test]
fn deterministic_round_trip() {
    for _ in 0..2 {
        let mut sink = Capture::default();
        let receipt = plan()
            .execute(&mut VirtualClock::default(), &mut sink)
            .unwrap();
        let mut lines = LINES.lines();
        for event in &sink.events {
            let line = lines.next().unwrap();
            assert_eq!(serde_json::to_string(event).unwrap(), line);
            assert_eq!(
                parse::<Event>(line.as_bytes(), Format::Json).unwrap(),
                *event
            );
        }
        assert_eq!(
            serde_json::to_string(&receipt).unwrap(),
            lines.next().unwrap()
        );
        assert!(lines.next().is_none());
        assert_eq!(receipt.outcome, Outcome::Completed);
        assert_eq!(receipt.virtual_ms, 20);
    }
}
#[test]
fn sink_can_cancel_even_terminal_delivery() {
    for stop in 0..3 {
        let mut sink = Capture {
            stop: Some(stop),
            ..Capture::default()
        };
        let result = plan()
            .execute(&mut VirtualClock::default(), &mut sink)
            .unwrap();
        assert_eq!(result.outcome, Outcome::Canceled);
        assert_eq!(result.accepted_events, stop as u32);
        assert_eq!(sink.events.len(), stop);
    }
}
#[test]
fn ambiguous_delivery_never_claims_success() {
    struct Lost;
    impl Sink for Lost {
        fn send(&mut self, _: &Event) -> Result<ControlFlow<()>> {
            Err(Diagnostic("lost"))
        }
    }
    assert_eq!(
        plan().execute(&mut VirtualClock::default(), &mut Lost),
        Err(Diagnostic("lost"))
    );
    for (fault, outcome) in [
        (Fault::Interrupted, Outcome::Interrupted),
        (Fault::Throttled, Outcome::Failed),
    ] {
        let mut s = script();
        s.requires.push(Capability::Fault);
        s.actions[2] = Action::Fail { fault };
        let receipt = Plan::compile(s, SUPPORTED)
            .unwrap()
            .execute(&mut VirtualClock::default(), &mut Capture::default())
            .unwrap();
        assert_eq!(receipt.outcome, outcome);
    }
}
#[test]
fn bad_update_leaves_plan_unchanged() {
    let mut active = plan();
    let mut raw = serde_json::to_value(script()).unwrap();
    for (pointer, bad) in [
        ("/schema", "v99"),
        ("/run", "a/b"),
        ("/request/actor", ""),
        ("/actions/0/type", "wait_more"),
    ] {
        let old = raw.pointer_mut(pointer).unwrap().take();
        *raw.pointer_mut(pointer).unwrap() = bad.into();
        assert_eq!(
            active.replace(&serde_json::to_vec(&raw).unwrap(), Format::Json),
            Err(Diagnostic("invalid_contract"))
        );
        assert_eq!(active.script(), &script());
        *raw.pointer_mut(pointer).unwrap() = old;
    }
    raw["actions"][2]["extra"] = true.into();
    assert!(
        active
            .replace(&serde_json::to_vec(&raw).unwrap(), Format::Json)
            .is_err()
    );
    assert_eq!(active.script(), &script());
}
#[test]
fn reject_invalid_actions_and_capability_escalation() {
    assert_eq!(
        Plan::compile(script(), &[Capability::Delay]).unwrap_err(),
        Diagnostic("unsupported_capability")
    );
    let mut s = script();
    s.requires.push(Capability::Tools);
    assert!(Plan::compile(s, SUPPORTED).is_err());
    let mut s = script();
    s.requires.clear();
    assert_eq!(
        Plan::compile(s, SUPPORTED).unwrap_err(),
        Diagnostic("undeclared_capability")
    );
    let mut s = script();
    s.actions.push(Action::Finish {});
    assert_eq!(
        Plan::compile(s, SUPPORTED).unwrap_err(),
        Diagnostic("invalid_terminal")
    );
    let mut s = script();
    s.actions.pop();
    assert_eq!(
        Plan::compile(s, SUPPORTED).unwrap_err(),
        Diagnostic("invalid_terminal")
    );
}
#[test]
fn virtual_time_and_output_limits() {
    let mut s = script();
    s.actions[0] = Action::Wait { ms: MAX_VIRTUAL_MS };
    assert!(Plan::compile(s.clone(), SUPPORTED).is_ok());
    s.actions.insert(1, Action::Wait { ms: u64::MAX });
    assert_eq!(
        Plan::compile(s, SUPPORTED).unwrap_err(),
        Diagnostic("duration_limit")
    );
    let mut s = script();
    s.actions = vec![
        Action::Text {
            value: "a".repeat(MAX_TEXT)
        };
        MAX_OUTPUT / MAX_TEXT + 1
    ];
    s.actions.push(Action::Finish {});
    assert_eq!(
        Plan::compile(s, SUPPORTED).unwrap_err(),
        Diagnostic("output_limit")
    );
}
#[test]
fn json_bounds_and_duplicates() {
    for (value, code) in [
        (
            r#"{"nested":[{"a":1,"\u0061":2}]}"#.to_owned(),
            "duplicate_key",
        ),
        (
            format!(
                "{}0{}",
                "[".repeat(MAX_DEPTH + 1),
                "]".repeat(MAX_DEPTH + 1)
            ),
            "depth_limit",
        ),
        (format!("[{}1]", "1,".repeat(MAX_NODES)), "node_limit"),
        (
            format!("\"{}\"", "é".repeat(MAX_TEXT / 2 + 1)),
            "scalar_limit",
        ),
        (" ".repeat(MAX_INPUT + 1), "input_limit"),
        ("{}{}".into(), "invalid_json"),
    ] {
        assert_eq!(
            decode(value.as_bytes(), Format::Json),
            Err(Diagnostic(code))
        )
    }
    assert_eq!(
        decode(&[0xff], Format::Json),
        Err(Diagnostic("invalid_utf8"))
    );
}
#[cfg(feature = "yaml")]
#[test]
fn yaml_matches_json_without_implicit_extensions() {
    assert_eq!(
        Plan::from_bytes(YAML, Format::Yaml).unwrap().script(),
        &script()
    );
    assert_eq!(
        decode(b"a: 1\na: 2", Format::Yaml),
        Err(Diagnostic("duplicate_key"))
    );
    for input in [
        "a: &a [one, two]\nb: [*a, *a]",
        "a: !!str 1",
        "!custom text",
        "a: 1\n---\nb: 2",
        "%YAML 1.2\n---\na: 1",
        "a: {<<: {b: 1}}",
        "a: \0x",
        "a: [b",
    ] {
        assert!(decode(input.as_bytes(), Format::Yaml).is_err(), "{input}");
    }
    assert_eq!(
        decode(&[b'['; MAX_DEPTH + 10], Format::Yaml),
        Err(Diagnostic("depth_limit"))
    );
}
#[cfg(not(feature = "yaml"))]
#[test]
fn minimal_build_never_loads_yaml() {
    assert_eq!(decode(YAML, Format::Yaml), Err(Diagnostic("yaml_disabled")));
}
