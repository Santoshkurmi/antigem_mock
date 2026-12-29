use antigem_mock_core::graph::{Controls, Program, duplicate};
use serde_json::{Value, json};

fn team() -> Value {
    serde_json::from_str(include_str!("../../../examples/join.graph.json")).unwrap()
}
fn repair() -> Value {
    serde_json::from_str(include_str!("../../../examples/repair.graph.json")).unwrap()
}

#[test]
fn joins_are_isolated_and_layout_is_inert() {
    let p = Program::compile(team()).unwrap();
    let baseline = p.run(Default::default()).unwrap();
    assert_eq!(baseline.clock_ms, 37);
    assert_eq!(baseline.result, Some(json!("Status verified.")));
    assert_eq!(
        baseline
            .events
            .iter()
            .find(|e| e["kind"] == "join")
            .unwrap()["value"],
        json!({"research":37,"review":15})
    );
    let mut moved = team();
    moved["layout"]["main/read"] = json!([123, 700]);
    let second = Program::compile(moved.clone())
        .unwrap()
        .run(Default::default())
        .unwrap();
    assert_eq!(baseline.compare(&second)["same_behavior"], true);
    assert_eq!(baseline.compare(&second)["same_events"], true);
    moved["flows"]["main"]["nodes"]["gather"]["timeout_ms"] = 37.into();
    let late = Program::compile(moved)
        .unwrap()
        .run(Default::default())
        .unwrap();
    assert_eq!(late.result, Some(json!("Timed out")));
    assert_eq!(late.covered["main/gather:timeout"], 1);
    assert!(baseline.compare(&late)["first"].is_number());
}
#[test]
fn finite_repair_and_checkpoint() {
    let original = Program::compile(repair())
        .unwrap()
        .run(Default::default())
        .unwrap();
    assert_eq!(original.result, Some(json!("ready")));
    assert_eq!(original.covered["main/retry:body"], 2);
    assert_eq!(original.covered["main/inspect:otherwise"], 1);
    let mut doc = repair();
    doc["breakpoints"] = json!(["main/repair"]);
    let p = Program::compile(doc.clone()).unwrap();
    let at = p.run(Controls::default()).unwrap();
    assert_eq!(at.disposition, "paused");
    assert_eq!(at.next.unwrap(), "main/repair");
    let one = p
        .run(Controls {
            single_step: true,
            checkpoint: Some(at.checkpoint.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(one.checkpoint.steps, at.checkpoint.steps + 1);
    let later = p
        .run(Controls {
            checkpoint: Some(one.checkpoint),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(later.disposition, "paused");
    let final_run = p
        .run(Controls {
            checkpoint: Some(later.checkpoint.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(final_run.checkpoint.prefix, original.checkpoint.prefix);
    doc["fixtures"]["main/repair"][1]["value"] = json!("still broken");
    let fork = Controls {
        fork: true,
        checkpoint: Some(later.checkpoint),
        ..Default::default()
    };
    assert_eq!(
        Program::compile(doc.clone())
            .unwrap()
            .run(fork)
            .unwrap()
            .result,
        Some(json!("Unconfirmed"))
    );
    doc["fixtures"]["main/permission"][0]["value"] = json!(false);
    assert_eq!(
        Program::compile(doc)
            .unwrap()
            .run(Controls {
                fork: true,
                checkpoint: Some(at.checkpoint),
                ..Default::default()
            })
            .unwrap_err()
            .0,
        "checkpoint_diverged"
    );
}
#[test]
fn reject_broken_wiring_invalid_types_recursion_and_budgets() {
    for (pointer, replacement, error) in [
        (
            "/flows/main/nodes/gather/timeout_ms",
            json!(0),
            "missing_timeout",
        ),
        (
            "/flows/main/nodes/think/links/next",
            json!("none"),
            "missing_target",
        ),
        (
            "/flows/main/nodes/think/links/next",
            json!("failed"),
            "missing_join",
        ),
        (
            "/flows/main/nodes/verify/links/next",
            json!("verify"),
            "unbounded_cycle",
        ),
        (
            "/flows/main/nodes/verify/equals",
            json!(false),
            "graph_type_mismatch",
        ),
        (
            "/flows/main/nodes/summarize/bind/note",
            json!(3),
            "graph_type_mismatch",
        ),
        ("/flows/main/nodes/read/links", json!({}), "dead_end"),
        (
            "/flows/main/nodes/verify/links/next",
            json!("done"),
            "unreachable_node",
        ),
    ] {
        let mut doc = team();
        *doc.pointer_mut(pointer).unwrap() = replacement;
        assert_eq!(Program::compile(doc).err().unwrap().0, error);
    }
    let mut doc = team();
    doc["flows"]["main"]["nodes"]["summarize"]["flow"] = json!("main");
    doc["flows"]["main"]["nodes"]["summarize"]["bind"] = json!({"task":"test"});
    assert_eq!(Program::compile(doc).err().unwrap().0, "recursive_subflow");
    let mut doc = repair();
    doc["budget"]["steps"] = 2.into();
    assert_eq!(
        Program::compile(doc)
            .unwrap()
            .run(Default::default())
            .unwrap_err()
            .0,
        "step_budget"
    );
    let mut doc = repair();
    doc["flows"]["main"]["nodes"]["inspect"]["cases"]
        .as_array_mut()
        .unwrap()
        .push(json!({"port":"copy","equals":"ready"}));
    assert_eq!(Program::compile(doc).err().unwrap().0, "overlapping_choice");
}
#[test]
fn copies_keep_original_external_references() {
    let mut doc = repair();
    let names = duplicate(&mut doc, "main", &["retry".into(), "repair".into()]).unwrap();
    let copied = &doc["flows"]["main"]["nodes"][&names["retry"]];
    assert_eq!(copied["links"]["body"], names["repair"]);
    assert_eq!(copied["links"]["done"], "failed");
    assert_eq!(
        doc["fixtures"]["main/repair"],
        doc["fixtures"]["main/repair_1"]
    );
    assert_eq!(Program::compile(doc).err().unwrap().0, "unreachable_node");
}
