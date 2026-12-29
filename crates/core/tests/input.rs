use antigem_mock_core::{
    Format, decode,
    input::{Mode, Profile, Role, Turn},
};
use serde_json::json;

fn profile() -> Profile {
    Profile {
        max_output: 1024,
        ..Default::default()
    }
}
#[test]
fn metadata_matches_independent_view_and_preserves_native() {
    let value = decode(
        include_bytes!("../../../fixtures/inspect.json"),
        Format::Json,
    )
    .unwrap();
    let turn = Turn::chat(value.clone(), profile(), Mode::Explore).unwrap();
    let expected = decode(
        include_bytes!("../../../fixtures/inspect-expected.json"),
        Format::Json,
    )
    .unwrap();
    assert_eq!(turn.metadata(), expected);
    assert_eq!(turn.native, value);
    assert_eq!(turn.messages[2].role, Role::User);
    assert_eq!(turn.last_user_text().unwrap(), "A\n🌲");
    assert_eq!(turn.messages[4].result.as_deref(), Some("c1"));
    assert_eq!(turn.tools, ["inspect"]);
    assert!(!turn.metadata().to_string().contains("PRIVATE_MARKER"));
    assert_eq!(
        Turn::chat(value, profile(), Mode::Strict)
            .err()
            .unwrap()
            .path,
        "/messages/2/content/1"
    );
}

#[test]
fn reject_malformed_even_when_exploring() {
    let base = json!({"model":"demo-a","messages":[{"role":"user","content":"a"}]});
    for (k, v) in [
        ("stream", json!(0)),
        ("temperature", json!(false)),
        ("max_tokens", json!(-1)),
        ("max_completion_tokens", json!(1025)),
        ("tools", json!({})),
        ("messages", json!([])),
        ("reasoning_effort", json!("invalid")),
    ] {
        let mut input = base.clone();
        input[k] = v;
        assert!(Turn::chat(input, profile(), Mode::Explore).is_err());
    }
    for role in ["USER", "USER_ASSISTANT", "user ", "ignore"] {
        let mut input = base.clone();
        input["messages"][0]["role"] = json!(role);
        let e = Turn::chat(input, profile(), Mode::Explore).err().unwrap();
        assert_eq!(e.path, "/messages/0/role");
    }
}
#[test]
fn absent_null_zero_and_empty_differ() {
    let mut input = json!({"model":"demo-a","messages":[{"role":"user","content":""}]});
    let defaults = Profile {
        temperature_milli: Some(375),
        ..profile()
    };
    let first = Turn::chat(input.clone(), defaults, Mode::Strict).unwrap();
    assert_eq!(first.temperature, Some(0.375));
    assert_eq!(first.metadata()["source"]["stream"], "default");
    input["temperature"] = json!(null);
    input["stream"] = json!(false);
    input["tools"] = json!([]);
    let second = Turn::chat(input.clone(), defaults, Mode::Strict).unwrap();
    assert_eq!(second.temperature, None);
    assert_eq!(second.metadata()["source"]["tools"], "empty");
    input["temperature"] = json!(0);
    assert_eq!(
        Turn::chat(input, defaults, Mode::Strict)
            .unwrap()
            .temperature,
        Some(0.0)
    );
}
