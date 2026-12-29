use antigem_mock_core::{
    generation::{Limits, Program},
    rules::Scenario,
};
use serde_json::json;
use std::sync::Arc;

#[test]
fn unicode_regions_are_complete_and_cancellable() {
    let program=Arc::new(Program::compile(json!({"kind":"utf8_text","repeat":{"times":200,"index":"row","body":[{"text":"🌲हिमाल\n"}]}}),Limits::default(),13).unwrap());
    let examples = program.samples(|| false).unwrap();
    let full = "🌲हिमाल\n".repeat(200);
    for item in examples["regions"].as_array().unwrap() {
        let offset = item["offset"].as_u64().unwrap() as usize;
        let text = item["text"].as_str().unwrap();
        assert!(text.len() <= 512);
        assert_eq!(&full[offset..offset + text.len()], text);
    }
    assert_eq!(program.samples(|| true).unwrap_err().0, "sample_timeout");
}
#[test]
fn unknown_namespaces_are_inert_or_rejected() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/hello.json")).unwrap();
    value["extensions"] = json!({"x-studio":{"color":"green","flags":[true,false]}});
    let plan = Scenario::compile(value.clone()).unwrap();
    assert_eq!(plan.source(), &value);
    value["extensions"] = json!({"reserved":{}});
    assert_eq!(
        Scenario::compile(value).err().unwrap().0,
        "invalid_extension_name"
    );
}
