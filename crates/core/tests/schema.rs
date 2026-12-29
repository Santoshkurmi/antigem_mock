use antigem_mock_core::schema::Schema;
use serde_json::json;

#[test]
fn local_reference_and_escaped_data() {
    let value = json!({"type":"object","$defs":{"v":{"type":"string","enum":["\"🌲\"\n"]}},
        "properties":{"name":{"$ref":"#/$defs/v"},"rank":{"type":"integer","minimum":3.4}},
        "required":["name","rank"],"additionalProperties":false});
    let s = Schema::compile(&value).unwrap();
    assert_eq!(s.example().unwrap(), json!({"name":"\"🌲\"\n","rank":4}));
    assert!(!s.matches(&json!({"name":"a","rank":3})));
    assert!(!s.matches(&json!({"name":"\"🌲\"\n","rank":4,"extra":0})));
}

#[test]
fn fail_closed_on_recursion_unsupported_and_impossible() {
    for schema in [
        json!({"$ref":"https://example.invalid/shape"}),
        json!({"$defs":{"loop":{"$ref":"#/$defs/loop"}},"$ref":"#/$defs/loop"}),
        json!({"$ref":"#/$defs/not_there"}),
        json!({"properties":{"unused":{"unknown":true}}}),
        json!({"type":"array","items":{"pattern":"."}}),
        json!({"type":"array","minItems":2048}),
    ] {
        assert!(Schema::compile(&schema).is_err())
    }
    for schema in [
        json!({"type":"integer","minimum":3.3,"maximum":3.5}),
        json!({"type":"array","minItems":1024,"items":{"type":"string","minLength":1000}}),
    ] {
        assert!(Schema::compile(&schema).unwrap().example().is_err())
    }
}
#[test]
fn precise_string_array_and_object_bounds() {
    let s = Schema::compile(
        &json!({"type":"array","minItems":1,"maxItems":2,"items":{"type":"string","maxLength":1}}),
    )
    .unwrap();
    assert!(s.matches(&json!(["🌲"])));
    assert!(!s.matches(&json!(["a", "b", "c"])));
    assert!(!s.matches(&json!(["🌲g"])));
    assert!(s.matches(&s.example().unwrap()));
}
