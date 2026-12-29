use super::*;

fn sample() -> Value {
    serde_json::from_str(include_str!(
        "../../../../examples/conversation.recording.json"
    ))
    .unwrap()
}
fn seal(source: Value) -> Pack {
    review(&source).unwrap().recording.seal().unwrap()
}

#[test]
fn migrated_turns_retain_links_and_drop_private_sources() {
    let mut v = sample();
    v["turns"][0]["headers"] = json!({"Authorization":"Bearer SECRET_SENTINEL"});
    v["turns"][1]["metadata"] = json!({"expression":"SECRET_SENTINEL"});
    let a = review(&v).unwrap();
    assert!(a.exportable);
    assert!(!json!(a).to_string().contains("SECRET_SENTINEL"));
    assert_eq!(a.recording.turns[1].previous.as_deref(), Some("turn_1"));
    let legacy =
        json!({"schema":"antigem.recording/v0","requests":v["turns"],"artifacts":v["artifacts"]});
    let normal = seal(v.clone());
    let other = seal(legacy);
    assert_eq!(normal.compare(&other, true).unwrap()["match"], true);
    v["turns"][1]["previous"] = json!("out_of_order");
    assert!(review(&v).is_err());
    v["turns"][1]["previous"] = json!("request-a");
    v["turns"][1]["id"] = json!("answer-a");
    assert!(review(&v).is_err())
}
#[test]
fn fragmented_secrets_do_not_survive_review() {
    for value in [
        "SECRET_SENTINEL",
        "mock-test-forbidden",
        "Bearer pretend",
        "sk-no",
        "https://example.invalid",
        "private_marker",
        "[REVIEW]",
    ] {
        let mut v = sample();
        v["turns"][1]["parts"] = json!([&value[..3], &value[3..]]);
        let view = review(&v).unwrap();
        assert!(!view.exportable);
        assert_eq!(view.unresolved, vec!["/turns/1/parts"]);
        assert_eq!(view.recording.turns[1].parts, vec!["[REVIEW]"]);
        assert!(view.recording.seal().is_err());
    }
    let mut v = sample();
    v["artifacts"][0]["name"] = json!("SECRET_SENTINEL.txt");
    assert!(review(&v).is_err());
}
#[test]
fn missing_artifact_and_foreign_pins_are_inspection_only() {
    let mut p = seal(sample());
    assert_eq!(p.run().unwrap()["pass"], true);
    let f = p.artifacts.pop().unwrap();
    assert_eq!(p.inspect().unwrap()["missing"], json!(["order.txt"]));
    assert!(p.run().is_err() && p.rules().is_err() && p.branch(1).is_err());
    p.artifacts.push(f);
    p.manifest
        .dependencies
        .insert("adapter".into(), "text-v2".into());
    assert!(p.inspect().is_err());
    p.checksum = hash(&p.manifest);
    assert_eq!(p.inspect().unwrap()["missing"], json!(["version_pins"]));
    assert!(p.run().is_err());
    p.manifest.dependencies = pins();
    p.rules["rules"][0]["actions"] = json!([{"text":"mismatch"},{"finish":"stop"}]);
    p.manifest.rules_sha256 = hash(&p.rules);
    p.checksum = hash(&p.manifest);
    assert!(p.inspect().is_err())
}
#[test]
fn semantic_projection_drops_thought_and_unsupported_blocks() {
    assert_eq!(wire(br#"{"candidates":[{"content":{"parts":[{"thought":true,"text":"hidden"},{"text":"ok"}]}}]}"#,200).unwrap(),["ok"]);
    assert_eq!(
        wire(
            b"data: {\"delta\":{\"text\":\"visible\"}}\n\ndata: [DONE]\n\n",
            200
        )
        .unwrap(),
        ["visible"]
    );
    assert!(wire(b"data: {\"delta\":{\"thinking\":\"x\"}}\n", 200).is_err());
    assert!(wire(&[1; 65537], 200).is_err());
    assert_eq!(wire(b"private", 429).unwrap(), Vec::<String>::new())
}
#[test]
fn response_selection_comparison_and_causal_reduction() {
    let mut v = sample();
    let mut repeat = v["turns"][0].clone();
    repeat["id"] = json!("last");
    repeat["response"] = json!("Updated");
    repeat["previous"] = json!("request-b");
    repeat["expected"] = json!({"status":200,"text":"different"});
    v["turns"].as_array_mut().unwrap().push(repeat);
    let p = seal(v.clone());
    assert_eq!(p.run().unwrap()["failures"], json!(["turn_4"]));
    let reduced = p.minimize("turn_4").unwrap();
    assert_eq!(reduced.turns.len(), 3);
    assert_eq!(reduced.run().unwrap()["failures"], json!(["turn_4"]));
    assert!(p.minimize("turn_1").is_err());
    assert_eq!(p.branch(2).unwrap().turns.len(), 2);
    assert!(p.branch(0).is_err() && p.branch(5).is_err());
    v["turns"][1]["parts"] = json!(["The order is ready for pickup."]);
    let b = seal(v);
    assert_eq!(p.compare(&b, false).unwrap()["match"], true);
    assert_eq!(p.compare(&b, true).unwrap()["first"]["field"], "segments")
}
