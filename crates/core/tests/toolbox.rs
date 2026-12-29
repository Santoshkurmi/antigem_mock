use antigem_mock_core::{Diagnostic, toolbox::*};
use serde_json::{Value, json};

fn scope() -> Scope {
    Scope {
        key_id: 1,
        run: "check".into(),
        actor: "writer".into(),
    }
}
fn sample() -> Value {
    serde_json::from_str(include_str!("../../../examples/toolbox.json")).unwrap()
}
fn op(world: &mut Registry, scope: &Scope, v: Value, now: u64) -> antigem_mock_core::Result<Value> {
    world.act(scope, serde_json::from_value(v).unwrap(), now)
}
fn installed() -> Registry {
    let mut world = Registry::default();
    world
        .control(
            Control::Install {
                expected: 0,
                inventory: serde_json::from_value(sample()).unwrap(),
            },
            0,
        )
        .unwrap();
    let info = op(
        &mut world,
        &scope(),
        json!({"action":"discover","ttl_ms":500}),
        0,
    )
    .unwrap();
    assert_eq!(info["tools"].as_array().unwrap().len(), 7);
    assert!(info["tools"][0].get("handler").is_none());
    world
}
fn request(name: &str, args: Value) -> Value {
    json!({"action":"propose","request":{"offer":1,"tool":name,"turn":1,"call_id":"one","revision":1,"arguments":args}})
}
fn decide(
    w: &mut Registry,
    row: &Value,
    allow: bool,
    now: u64,
) -> antigem_mock_core::Result<Value> {
    w.control(
        Control::Decide {
            target: scope().target("one"),
            binding: row["binding"].as_str().unwrap().into(),
            allow,
        },
        now,
    )
}
fn act(w: &mut Registry, action: &str, now: u64) -> antigem_mock_core::Result<Value> {
    op(w, &scope(), json!({"action":action,"call_id":"one"}), now)
}

#[test]
fn discovery_visibility_validation_and_expiry() {
    let mut w = installed();
    let other = Scope {
        actor: "other".into(),
        ..scope()
    };
    let hidden = op(&mut w, &other, json!({"action":"discover"}), 0).unwrap();
    assert_eq!(hidden["tools"].as_array().unwrap().len(), 6);
    let mut v = request("issue", json!({"title":"A"}));
    assert!(op(&mut w, &other, v.clone(), 0).is_err());
    v["request"]["offer"] = json!(2);
    assert!(op(&mut w, &other, v, 0).is_err());
    for args in [
        json!({"id":"12"}),
        json!({"id":12,"extra":4}),
        json!({"id":14}),
        json!({}),
    ] {
        assert!(op(&mut w, &scope(), request("read_note", args), 0).is_err())
    }
    assert!(
        op(
            &mut w,
            &scope(),
            request("search", json!({"query":"SECRET_SENTINEL"})),
            0
        )
        .is_err()
    );
    assert!(
        op(
            &mut w,
            &scope(),
            request("read_note", json!({"id":12})),
            500
        )
        .is_err()
    );
    assert_eq!(w.overview(500)["calls"], json!([]));
}
#[test]
fn handler_timing_is_virtual_and_bounded() {
    for limit in [299, 300, 301] {
        let mut w = installed();
        let mut v = request("find", json!({"query":"ABC"}));
        v["request"]["timeout_ms"] = limit.into();
        op(&mut w, &scope(), v, 0).unwrap();
        assert_eq!(act(&mut w, "invoke", 0).unwrap()["stage"], "running");
        let partial = act(&mut w, "poll", 50).unwrap();
        assert!(partial["receipt"].is_null());
        assert_eq!(partial["events"][3]["stage"], "hosted_progress");
        let r = act(&mut w, "poll", 350).unwrap();
        assert_eq!(r["verified"], limit >= 300);
        if limit >= 300 {
            assert_eq!(r["receipt"]["content"]["title"], "Result for ABC");
            assert_eq!(r, act(&mut w, "invoke", 355).unwrap());
        } else {
            assert_eq!(r["stage"], "timed_out")
        }
    }
    let mut w = installed();
    op(
        &mut w,
        &scope(),
        request("search", json!({"query":"cancel"})),
        0,
    )
    .unwrap();
    act(&mut w, "invoke", 0).unwrap();
    act(&mut w, "cancel", 200).unwrap();
    let v = act(&mut w, "poll", 2000).unwrap();
    assert_eq!(v["stage"], "canceled");
    assert!(v["receipt"].is_null());
}
#[test]
fn exact_approval_and_lost_acknowledgment() {
    let mut w = installed();
    let p = request("inventory", json!({"sku":"K1"}));
    let row = op(&mut w, &scope(), p.clone(), 0).unwrap();
    assert_eq!(row, op(&mut w, &scope(), p, 1).unwrap());
    assert!(
        op(
            &mut w,
            &scope(),
            request("inventory", json!({"sku":"K2"})),
            1
        )
        .is_err()
    );
    assert!(act(&mut w, "invoke", 1).is_err());
    assert!(decide(&mut w, &json!({"binding":"wrong"}), true, 1).is_err());
    decide(&mut w, &row, true, 1).unwrap();
    assert_eq!(
        act(&mut w, "invoke", 2).unwrap_err(),
        Diagnostic("acknowledgment_lost")
    );
    w.control(
        Control::Disable {
            expected: 1,
            name: "reserve_stock".into(),
        },
        3,
    )
    .unwrap();
    let r = act(&mut w, "invoke", 4).unwrap();
    assert_eq!(r["stage"], "unknown");
    assert!(r["receipt"].is_null() && r["verified"] == false);
    let v = w
        .control(
            Control::Reconcile {
                target: scope().target("one"),
                binding: row["binding"].as_str().unwrap().into(),
            },
            500,
        )
        .unwrap();
    assert_eq!(v["attempt"], 1);
    assert_eq!(v["receipt"]["content"], json!({"reserved":"K1"}));
    assert_eq!(v["receipt"], act(&mut w, "invoke", 501).unwrap()["receipt"])
}
#[test]
fn reported_success_is_not_an_observation() {
    let mut w = installed();
    let call = op(
        &mut w,
        &scope(),
        request("client_edit", json!({"note":"go"})),
        0,
    )
    .unwrap();
    decide(&mut w, &call, true, 1).unwrap();
    act(&mut w, "invoke", 1).unwrap();
    let result = json!({"action":"return","call_id":"one","content":{"ok":true}});
    let v = op(&mut w, &scope(), result.clone(), 2).unwrap();
    assert_eq!(v, op(&mut w, &scope(), result, 900).unwrap());
    assert_eq!(v["stage"], "reported");
    assert_eq!(v["observation"], "unknown");
    assert!(!v["verified"].as_bool().unwrap() && v["receipt"].is_null());
}
#[test]
fn inventory_changes_are_atomic_and_monotonic() {
    let mut w = installed();
    let mut v = sample();
    v["revision"] = json!(2);
    v["tools"][0]["description"] = json!("Changed");
    let install = |w: &mut Registry, v: Value| {
        w.control(
            Control::Install {
                expected: 1,
                inventory: serde_json::from_value(v).unwrap(),
            },
            1,
        )
    };
    assert!(install(&mut w, v.clone()).is_err());
    v["tools"][0]["revision"] = json!(2);
    let mut wrong = v.clone();
    wrong["tools"][0]["expected"]["status"] = json!(401);
    assert!(install(&mut w, wrong).is_err());
    let mut collision = v.clone();
    collision["tools"][0]["aliases"] = json!(["find"]);
    assert!(install(&mut w, collision).is_err());
    assert_eq!(w.revision(), 1);
    install(&mut w, v).unwrap();
    assert_eq!(w.revision(), 2);
    assert!(op(&mut w, &scope(), request("read_note", json!({"id":12})), 1).is_err())
}
