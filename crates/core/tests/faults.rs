use antigem_mock_core::{
    faults::{Campaign, Fault, Policy},
    matching::Hints,
};
use serde_json::{Value, json};
fn policy(rules: Value) -> Campaign {
    serde_json::from_value::<Policy>(
        json!({"schema":"antigem.faults/v1","revision":1,"seed":42,"rules":rules}),
    )
    .unwrap()
    .compile()
    .unwrap()
}
#[test]
fn scoped_precedence_and_limits() {
    let mut campaign = policy(json!([
        {"id":"slow","priority":1,"kind":"delay_body","delay_ms":14,"first":2,"every":2},
        {"id":"top","priority":3,"kind":"throttle","start_ms":5,"duration_ms":10,"limit":2,"cooldown_ms":4},
        {"id":"recover","priority":5,"kind":"timeout","attempt":3,"state":"running"}
    ]));
    let mut request = |key, time_ms, attempt, state| {
        let hints = Hints {
            time_ms,
            attempt,
            ..Default::default()
        };
        campaign
            .select(key, "openai", state, None, &hints)
            .unwrap()
            .map(|hit| hit.kind)
    };
    assert_eq!(request(1, 4, 1, None), None);
    assert_eq!(request(1, 5, 1, None), Some(Fault::Throttle));
    assert_eq!(request(1, 6, 1, None), None);
    assert_eq!(request(1, 8, 1, None), Some(Fault::DelayBody));
    assert_eq!(request(1, 9, 1, None), Some(Fault::Throttle));
    assert_eq!(request(1, 14, 1, None), Some(Fault::DelayBody));
    assert_eq!(request(2, 14, 1, None), Some(Fault::Throttle));
    assert_eq!(request(3, 15, 1, None), None);
    assert_eq!(request(1, 19, 3, Some("running")), Some(Fault::Timeout));
}
#[test]
fn peers_never_activate_as_api_faults() {
    for bad in [
        json!({"kind":"tls"}),
        json!({"kind":"reset"}),
        json!({"kind":"delay_body"}),
        json!({"kind":"throttle","chance_ppm":1000001}),
        json!({"kind":"loss","every":0}),
        json!({"kind":"loss","retry_after_ms":1000}),
    ] {
        let mut entry = json!({"id":"test","priority":0});
        entry
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let p = serde_json::from_value::<Policy>(
            json!({"schema":"antigem.faults/v1","revision":1,"rules":[entry]}),
        )
        .unwrap();
        assert!(p.compile().is_err())
    }
    let mut p = policy(json!([{"id":"off","priority":1,"kind":"timeout","chance_ppm":0}]));
    let h = Hints::default();
    for i in 0..512 {
        assert!(p.select(i, "gemini", None, None, &h).unwrap().is_none())
    }
    assert!(p.select(512, "gemini", None, None, &h).is_err());
    p.retain(|id| id != 0);
    assert!(p.select(512, "gemini", None, None, &h).unwrap().is_none())
}
