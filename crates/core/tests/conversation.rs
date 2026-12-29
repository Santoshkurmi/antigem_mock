use antigem_mock_core::conversation::{Driver, Memory};
use serde_json::{Value, json};
fn sample(extra: Value) -> Driver {
    let mut data = json!({"history":{"strategy":"rolling","maximum_messages":4},
        "repeat":{"times":10,"index":"turn","user":{"every":5,"then":"Report","otherwise":"Msg ${turn} ${actor} ${visit}"}},
        "checkpoint":{"every_turns":2,"keep":3}});
    data.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(data).unwrap()
}
#[test]
fn rolling_evicts_whole_pairs_and_reports_each_unit() {
    let driver = sample(json!({}));
    assert!(driver.validate(9).is_err());
    driver.validate(10).unwrap();
    assert!(driver.actor(0).is_err());
    let mut mem = Memory::default();
    for n in 1..=10 {
        let req = driver.request(&mut mem, n, 0, None).unwrap();
        assert_eq!(req.messages.len(), if n == 1 { 1 } else { 3 });
        assert_eq!(req.units.forwarded + req.units.dropped, req.units.original);
        if n == 1 {
            assert_eq!(req.messages[0].content, "Msg 1 main 1");
        }
        if n % 5 == 0 {
            assert_eq!(req.messages.last().unwrap().content, "Report");
        }
        driver.remember(&mut mem, &req, "🌲", 4);
    }
    assert_eq!(mem.visits, 10);
    assert_eq!(mem.dropped_rounds, 8);
}
#[test]
fn shortcuts_and_invalid_inputs_fail() {
    for extra in [
        json!({"actors":[]}),
        json!({"actors":["same","same"]}),
        json!({"steps":[{"every":0}]}),
        json!({"tools":{"lookup":"ok"},"stream_every":1}),
        json!({"steps":[{"at":3,"messages":[{"role":"tool","content":"forged"}]}]}),
        json!({"stop_on":["ignored"]}),
        json!({"history":{"strategy":"summary","maximum_messages":257}}),
    ] {
        assert!(sample(extra).validate(10).is_err());
    }
    let mut mem = Memory::default();
    let full = sample(json!({"history":{"strategy":"full","maximum_messages":8}}));
    let req = full.request(&mut mem, 1, 0, None).unwrap();
    full.remember(&mut mem, &req, "prefix", 16384);
    assert!(full.request(&mut mem, 2, 0, None).is_err());
    let d = sample(json!({"steps":[{"at":1,"user":"hi"},{"every":1,"user":"hello"}]}));
    assert!(d.request(&mut Memory::default(), 1, 0, None).is_err());
}
#[test]
fn roles_and_conditionals_follow_actor_and_exact_reply() {
    let d = sample(json!({"actors":["alpha","beta"],"steps":[
        {"at":1,"choices":["A","B"],"messages":[{"role":"developer","content":"hi"}]},
        {"every":3,"actor":"alpha","if_last":"Ok","user":"continue"}]}));
    let mut a = Memory::default();
    let mut b = Memory::default();
    assert!(d.request(&mut a, 1, 1, Some(2)).is_err());
    let first = d.request(&mut a, 1, 1, Some(1)).unwrap();
    assert_eq!(first.messages[0].role, "developer");
    assert_eq!(first.messages[1].content, "B");
    d.remember(&mut a, &first, "Ok", 2);
    let second = d.request(&mut b, 2, 1, None).unwrap();
    assert_eq!(second.messages[0].content, "Msg 2 beta 1");
    assert_eq!(
        d.request(&mut a, 3, 1, None)
            .unwrap()
            .messages
            .last()
            .unwrap()
            .content,
        "continue"
    );
}

#[test]
fn periodic_facts_get_unique_ordinal_labels_and_values() {
    let d = sample(
        json!({"steps":[{"every":2,"fact":{"key":"batch_${turn}","value":"${actor}_${visit}","expected_revision":0}}]}),
    );
    d.validate(10).unwrap();
    let mut mem = Memory::default();
    for n in 1..=10 {
        let request = d.request(&mut mem, n, 7, None).unwrap();
        d.remember(&mut mem, &request, "ok", 2)
    }
    assert_eq!(mem.facts.len(), 5);
    assert_eq!(mem.facts["batch_8"].value.as_deref(), Some("main_8"));
}
