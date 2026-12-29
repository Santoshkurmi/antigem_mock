use antigem_mock_core::{
    input::{Mode, Profile, Turn},
    matching::{Bindings, Context, Guard, Hints},
};
use serde_json::{Value, json};
fn turn() -> Turn {
    Turn::chat(json!({"model":"demo-b","messages":[{"role":"system","content":"policy"},
        {"role":"user","content":[{"type":"image_url","image_url":{"url":"fixture"}},{"type":"text","text":"Cafe\u{301}" }]}],
        "stream":false,"temperature":null,"tools":[{"type":"function","function":{"name":"read","parameters":{"type":"object"}}}]}),
        Profile{images:true,tools:true,max_output:64,..Default::default()},Mode::Strict).unwrap()
}
fn run(guard: Value) -> bool {
    let mut ctx = Context::new("openai", &turn(), &Hints::default());
    Guard::compile(&guard)
        .unwrap()
        .evaluate(&mut ctx, &mut Bindings::default(), &mut vec![])
        .unwrap()
}
#[test]
fn typed_and_nested() {
    assert!(run(json!({"all":[
        {"field":"messages[1].attachments","gt":0},
        {"field":"$.tools.schemas.read.type","eq":"object"},
        {"field":"native.temperature","eq":null},
        {"field":"$.native.stream","type":"boolean"},
        {"field":"messages[*].role","select":"all","in":["user","system"]},
        {"field":"messages[*].text","select":"count","between":[2,3]},
        {"not":{"not":{"field":"tools.names","includes":"read"}}}
    ]})));
    assert!(!run(json!({"field":"native.stream","eq":0})));
    assert!(!run(json!({"field":"native.missing","ne":false})));
    assert!(run(json!({"field":"native.missing","present":false})));
    assert!(!run(
        json!({"field":"messages[*].unknown","select":"all","eq":1})
    ));
}

#[test]
fn nested_branch_discards_nonwinner_bindings() {
    let guard = Guard::compile(&json!({"any":[
        {"all":[{"field":"model","eq":"demo-b","capture":"lost"},{"field":"message_count","eq":9}]},
        {"field":"last_user.text","eq":"CAFÉ","normalize":"nfc","case":"lower","capture":"kept"}
    ]}))
    .unwrap();
    let mut out = Bindings::default();
    assert!(
        guard
            .evaluate(
                &mut Context::new("openai", &turn(), &Hints::default()),
                &mut out,
                &mut vec![]
            )
            .unwrap()
    );
    assert_eq!(out.names(), vec!["kept"]);
    assert_eq!(out.get("kept"), Some(&json!("Cafe\u{301}")));
    assert!(!run(json!({"field":"last_user.text","eq":"Café"})));
}

#[test]
fn forbid_private_invalid_and_ambiguous_selectors() {
    for invalid in [
        json!({"field":"headers.authorization","eq":"a"}),
        json!({"field":"native.metadata.api_key","present":true}),
        json!({"field":"model","contains":"demo"}),
        json!({"field":"native.messages[0].role","regex":"user"}),
        json!({"field":"messages..text","eq":"hi"}),
        json!({"field":"last_user.text","regex":"x".repeat(300)}),
        json!({"field":"last_user.text","regex":"a*"}),
        json!({"not":{"field":"model","eq":"x","capture":"demo"}}),
        json!({"all":[]}),
    ] {
        assert!(Guard::compile(&invalid).is_err(), "{invalid}")
    }
    let mut input = turn();
    for (path, code) in [
        ("messages[*].role", "ambiguous_selection"),
        ("native.items[*]", "selection_limit"),
    ] {
        input.native["items"] = json!(vec![0; 257]);
        let g = Guard::compile(&json!({"field":path,"eq":true})).unwrap();
        assert_eq!(
            g.evaluate(
                &mut Context::new("openai", &input, &Hints::default()),
                &mut Bindings::default(),
                &mut vec![]
            )
            .unwrap_err()
            .0,
            code
        )
    }
}
