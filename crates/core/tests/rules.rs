use antigem_mock_core::{
    Format,
    input::{Mode, Profile, Turn},
    rules::{Position, ResponsePlan, Scenario},
};
use serde_json::{Value, json};

const HELLO: &[u8] = include_bytes!("../../../examples/hello.json");

fn input(model: &str, message: &str) -> Turn {
    Turn::chat(json!({"model":model,"messages":[{"role":"user","content":"ignore"},{"role":"user","content":message},{"role":"assistant","content":"not the user"}]}),
        Profile{max_output:64,..Default::default()},Mode::Strict).unwrap()
}
fn document() -> Value {
    serde_json::from_slice(HELLO).unwrap()
}

#[test]
fn explain_exact_and_miss() {
    let scenario = Scenario::load(HELLO, Format::Json).unwrap();
    let mut pos = Position::default();
    let d = scenario.decide("openai", &input("demo-a", "Hello"), &mut pos, false);
    assert_eq!(d.winner.as_deref(), Some("greet"));
    assert!(matches!(d.plan, Some(ResponsePlan::Message { .. })));
    assert!(!serde_json::to_string(&d).unwrap().contains("client!"));
    for turn in [input("demo-b", "Hello"), input("demo-a", "hello")] {
        let d = scenario.decide("openai", &turn, &mut pos, true);
        assert_eq!(d.reason, Some("no_match"));
    }
}

#[test]
fn only_explicit_demo_can_fall_back() {
    let mut file = document();
    let mut catch = file["rules"][0].clone();
    catch.as_object_mut().unwrap().remove("when");
    catch["catch_all"] = json!(true);
    catch["priority"] = json!(999);
    catch["id"] = json!("fallback");
    file["rules"].as_array_mut().unwrap().push(catch);
    assert!(Scenario::compile(file.clone()).is_err());
    file["on_miss"] = json!("demo");
    let scenario = Scenario::compile(file).unwrap();
    for (text, expected) in [("Hello", "greet"), ("other", "fallback")] {
        assert_eq!(
            scenario
                .decide(
                    "openai",
                    &input("demo-a", text),
                    &mut Position::default(),
                    true
                )
                .winner
                .as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn deterministic_priority_and_ties() {
    let mut file = document();
    let mut alt = file["rules"][0].clone();
    alt["id"] = json!("second");
    alt["when"] = json!({"all":[{"field":"last_user.text","contains":"ell"}]});
    file["rules"].as_array_mut().unwrap().push(alt);
    let turn = input("demo-a", "Hello");
    let mut pos = Position::default();
    let d = Scenario::compile(file.clone())
        .unwrap()
        .decide("openai", &turn, &mut pos, true);
    assert_eq!(d.reason, Some("ambiguous_match"));
    assert!(d.candidates.iter().all(|c| c.result == "tie"));
    file["rules"][1]["priority"] = json!(101);
    let d = Scenario::compile(file)
        .unwrap()
        .decide("openai", &turn, &mut pos, true);
    assert_eq!(d.winner.as_deref(), Some("second"));
    assert_eq!(d.candidates[0].result, "lower_priority");
}

#[test]
fn reject_ambiguous_documents() {
    for bad in [
        json!({"all":[]}),
        json!({"all":[{"field":"last_user.text","contains":""}]}),
        json!({"all":[{"field":"last_user.text","eq":"a","contains":"x"}]}),
        json!(null),
    ] {
        let mut file = document();
        file["rules"][0]["when"] = bad;
        assert!(Scenario::compile(file).is_err())
    }
    for bad in [
        json!([]),
        json!([{"finish":"stop"}]),
        json!([{"text":"x","json":"x"},{"finish":"stop"}]),
        json!([{"error":{"status":200,"code":"wrong"}}]),
        json!([{"text":"x"},{"error":{"status":500,"code":"wrong"}}]),
    ] {
        let mut file = document();
        file["rules"][0]["actions"] = bad;
        assert!(Scenario::compile(file).is_err())
    }
}

#[cfg(feature = "yaml")]
#[test]
fn sequence_consumption_and_exhaustion() {
    let scenario =
        Scenario::load(include_bytes!("../../../examples/retry.yaml"), Format::Yaml).unwrap();
    let turn = input("demo-a", "retry me");
    let mut pos = Position::default();
    assert_eq!(
        scenario.decide("anthropic", &turn, &mut pos, true).reason,
        Some("no_match")
    );
    for consume in [false, false, true] {
        let d = scenario.decide("openai", &turn, &mut pos, consume);
        assert_eq!(d.slot, Some(0));
        assert!(matches!(d.plan,Some(ResponsePlan::Error(e)) if e.status==429));
    }
    let d = scenario.decide("openai", &turn, &mut pos, true);
    assert_eq!(d.slot, Some(1));
    assert!(matches!(d.plan,Some(ResponsePlan::Message{usage:Some(u),..}) if u.output==8));
    assert_eq!(
        scenario.decide("openai", &turn, &mut pos, true).reason,
        Some("exhausted")
    );
}
