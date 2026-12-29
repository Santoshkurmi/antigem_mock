use antigem_mock_core::{
    choice::{Identity, Selection},
    matching::Hints,
};
use serde_json::{Value, json};

fn config(extra: Value) -> Selection {
    let mut base = json!({"mode":"weighted","labels":["answer","limited","refusal","never"],"weights":[70,20,10,0]});
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).unwrap()
}
fn id(h: &Hints) -> Identity<'_> {
    Identity {
        scenario: "suite",
        seed: 42,
        rule: "first",
        hints: h,
    }
}

#[test]
fn independent_vector_and_distribution() {
    let selection = config(json!({}));
    selection.validate(4).unwrap();
    let delays = config(json!({"delay_ms":[40,80],"distribution":"triangular"}));
    let h = Hints::default();
    let vector = [
        32, 41, 48, 53, 24, 60, 87, 73, 71, 12, 90, 99, 20, 92, 89, 46,
    ];
    let mut counts = [0usize; 4];
    for i in 0..10000 {
        let (slot, r) = selection.draw(id(&h), i).unwrap();
        let (slot2, delayed) = delays.draw(id(&h), i).unwrap();
        assert_eq!(slot, slot2);
        assert!((40..=80).contains(&delayed.delay_ms));
        if let Some(expected) = vector.get(i) {
            assert_eq!(r.bucket, *expected)
        }
        counts[slot] += 1;
    }
    for (total, expected) in counts.iter().zip([7000, 2000, 1000, 0]) {
        assert!(total.abs_diff(expected) <= 150)
    }
    assert_eq!(counts, [7053, 1989, 958, 0]);
}

#[test]
fn reject_invalid_distributions_and_tape() {
    for extra in [
        json!({"weights":[0,0,0,0]}),
        json!({"weights":[1,2,3]}),
        json!({"weights":[u64::MAX,1,1,0]}),
        json!({"scope":"region"}),
        json!({"tape":["never"]}),
        json!({"delay_ms":[500,100]}),
    ] {
        assert!(config(extra).validate(4).is_err())
    }
    let a = config(json!({"tape":["refusal","answer"]}));
    let h = Hints::default();
    assert_eq!(a.draw(id(&h), 0).unwrap().0, 2);
    assert!(a.draw(id(&h), 2).is_err());
    for weight in [json!(-1), json!(0.2)] {
        assert!(
            serde_json::from_value::<Selection>(
                json!({"mode":"weighted","weights":[weight],"labels":["x"]})
            )
            .is_err()
        );
    }
}

#[test]
fn shuffle_and_scopes() {
    let deck = config(json!({"mode":"shuffle","weights":[]}));
    deck.validate(4).unwrap();
    let h = Hints::default();
    for base in [0, 4, 8] {
        let mut drawn = (base..base + 4)
            .map(|i| deck.draw(id(&h), i).unwrap().0)
            .collect::<Vec<_>>();
        drawn.sort();
        assert_eq!(drawn, [0, 1, 2, 3]);
    }
    for scope in ["operation", "session", "attempt", "event", "region"] {
        let options =
            config(json!({"scope":scope,"window_ms":if scope=="region"{Some(10)}else{None}}));
        options.validate(4).unwrap();
        let h = Hints {
            group: Some("bundle".into()),
            event: Some(2),
            attempt: 5,
            time_ms: 9,
            ..Hints::default()
        };
        assert_eq!(
            options.draw(id(&h), 0).unwrap().1.bucket,
            options.draw(id(&h), 7).unwrap().1.bucket
        )
    }
}

#[test]
fn exhaustion_and_malformed_public_inputs() {
    let h = Hints::default();
    for (mode, expected) in [
        ("fixed", vec![Some(0), Some(0), Some(0)]),
        ("once", vec![Some(0), None, None]),
        ("ordered", vec![Some(0), Some(1), None]),
        ("cycle", vec![Some(0), Some(1), Some(0)]),
    ] {
        let labels = if matches!(mode, "fixed" | "once") {
            vec!["a"]
        } else {
            vec!["a", "b"]
        };
        let s = config(json!({"mode":mode,"labels":labels,"weights":[]}));
        for (i, slot) in expected.into_iter().enumerate() {
            assert_eq!(s.draw(id(&h), i).ok().map(|pair| pair.0), slot)
        }
    }
    for extra in [
        json!({"weights":[0,0,0,0]}),
        json!({"mode":"cycle","weights":[],"labels":[]}),
        json!({"scope":"region"}),
    ] {
        assert!(config(extra).draw(id(&h), 0).is_err());
    }
}
