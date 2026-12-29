use antigem_mock_core::billing::{Book, Outcome, Policy, Request, Work};
use serde_json::{Value, json};

fn config(extra: Value) -> Policy {
    let mut p = json!({"limits":{"window_ms":1000,"budget":1000,"streams":1,"requests":4,"tokens":60},
        "usage":{"kind":"fixed","input":12,"output":3,"reserve_output":7},
        "prices":{"openai/demo-a":{"input":2,"output":5,"cache_write":3,"cache_read":1}},
        "cache":{"prefix_messages":1,"ttl_ms":500}});
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(p).unwrap()
}
fn ask(account: &str) -> Request {
    Request {
        account: account.into(),
        model: "openai/demo-a".into(),
        work: Work::Request,
        attempt: 1,
        stream: true,
        estimate: 120,
        prefix_units: 12,
        hit: false,
    }
}
#[test]
fn transaction_units_and_limit_order() {
    let mut b = Book::default();
    b.add("a", config(json!({}))).unwrap();
    let t = b.reserve(ask("a")).unwrap();
    assert_eq!(t.reserved, 71);
    assert_eq!(b.reserve(ask("a")).unwrap_err().0, "stream_limit");
    let cost = b.finish(t.id, Outcome::Success, 520, Some([1, 2])).unwrap();
    assert_eq!((cost.cost, cost.released, cost.write), (51, 20, 12));
    assert!(b.finish(t.id, Outcome::Success, 0, None).is_err());
    let u = b
        .reserve(Request {
            hit: true,
            ..ask("a")
        })
        .unwrap();
    let second = b.finish(u.id, Outcome::Success, 401, None).unwrap();
    assert_eq!((second.cost, second.released, second.read), (27, 20, 12));
    let a = &b.accounts["a"];
    assert_eq!(
        (a.spent, a.held, a.tokens, a.balance),
        (78, 0, 30, Some(922))
    );
    b.advance(999);
    assert_eq!(b.accounts["a"].requests, 2);
    b.advance(1000);
    assert_eq!(b.accounts["a"].requests, 0);
}
#[test]
fn shared_hold_is_atomic_and_old_window_cannot_refund_new_usage() {
    let mut b = Book::default();
    b.add_group(
        "team",
        serde_json::from_value(
            json!({"window_ms":50,"budget":71,"refill":{"every_ms":100,"credits":50}}),
        )
        .unwrap(),
    )
    .unwrap();
    for a in ["a", "b"] {
        b.add(a, config(json!({"group":"team"}))).unwrap();
    }
    let t = b.reserve(ask("a")).unwrap();
    assert_eq!(b.reserve(ask("b")).unwrap_err().0, "budget_limit");
    assert_eq!((b.accounts["b"].held, b.accounts["b"].requests), (0, 0));
    b.advance(50);
    b.finish(t.id, Outcome::Success, 10, None).unwrap();
    assert_eq!(b.groups["team"].tokens, 0);
    assert_eq!(b.groups["team"].balance, Some(20));
    b.advance(100);
    assert_eq!(b.groups["team"].balance, Some(70));
    assert!(b.reserve(ask("b")).is_err());
    b.advance(200);
    let other = b.reserve(ask("b")).unwrap();
    assert!(b.reset("b").is_err());
    b.finish(other.id, Outcome::Canceled, 0, None).unwrap();
    assert_eq!(b.groups["team"].balance, Some(71));
}
#[test]
fn conservative_recovery_and_unpriced_rejection() {
    let mut b = Book::default();
    b.add("unknown", config(json!({"prices":{}}))).unwrap();
    assert_eq!(b.reserve(ask("unknown")).unwrap_err().0, "unpriced_model");
    assert_eq!(b.seq, 0);
    b.add("fixed", config(json!({}))).unwrap();
    let t = b.reserve(ask("fixed")).unwrap();
    assert!(b.finish(t.id, Outcome::RecoveredRelease, 0, None).is_err());
    b.pending.get_mut(&t.id).unwrap().unknown = true;
    assert!(b.finish(t.id, Outcome::Success, 0, None).is_err());
    let release = b.finish(t.id, Outcome::RecoveredRelease, 0, None).unwrap();
    assert_eq!((release.cost, release.released), (0, 71));
    for bad in [
        json!({"limits":{"window_ms":0}}),
        json!({"limits":{"window_ms":10,"refill":{"every_ms":0,"credits":1}}}),
        json!({"usage":{"kind":"fixed","input":0,"output":4,"reserve_output":3}}),
        json!({"prices":{"openai/demo-a":{"input":u64::MAX,"output":0}}}),
    ] {
        assert!(config(bad).validate().is_err());
    }
}
