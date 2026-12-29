use antigem_mock_core::timeline::{Archive, Command, Timeline, compare, fork};
use serde_json::{Value, json};
fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../examples/timeline.json")).unwrap()
}

#[test]
fn scheduler_is_explicit_and_bounded() {
    let mut t = Timeline::new(serde_json::from_value(fixture()).unwrap()).unwrap();
    let s = t.command(&Command::Pause).unwrap();
    assert_eq!((s.now_ms, s.pending), (0, 11));
    assert_eq!(t.command(&Command::Step).unwrap().pending, 10);
    assert_eq!(t.command(&Command::Advance { ms: 19 }).unwrap().steps, 2);
    assert_eq!(t.command(&Command::Step).unwrap().now_ms, 20);
    assert_eq!(
        t.command(&Command::Until {
            event: "observed".into()
        })
        .unwrap()
        .steps,
        8
    );
    assert_eq!(t.command(&Command::Idle).unwrap().now_ms, 70);
    assert_eq!(t.command(&Command::Step).unwrap_err().0, "clock_idle");
    assert_eq!(
        t.command(&Command::Advance { ms: u64::MAX }).unwrap_err().0,
        "time_limit"
    );
    assert_eq!(t.frames()[2].id, "fast_result");
    assert_eq!(t.frames()[3].id, "expires");
    assert_eq!(t.frames()[4].id, "late");
    assert_eq!(t.frames()[5].id, "slow_result");
    assert_eq!(t.frames()[6].causes, ["fast_result", "slow_result"]);
}

#[test]
fn fail_closed_on_missing_evidence_or_a_blocked_peer() {
    for (at, v, fail) in [
        ("/events/6/barrier", json!("absent"), "missing_barrier"),
        ("/barriers/both/0", json!("lost"), "lost_participant"),
        ("/events/3/kind", json!("lost"), "lost_participant"),
        ("/events/6/depends", json!(["done"]), "stalled_wait"),
        ("/step_limit", json!(10), "step_limit"),
        ("/artifacts", json!({}), "missing_artifact"),
        ("/events/9/committed", json!(19), "invalid_timeline"),
    ] {
        let mut v2 = fixture();
        let (object, key) = at.rsplit_once('/').unwrap();
        let target = v2.pointer_mut(object).unwrap();
        if let Some(obj) = target.as_object_mut() {
            obj.insert(key.into(), v);
        } else {
            target[key.parse::<usize>().unwrap()] = v;
        }
        assert_eq!(Archive::record(v2).err().unwrap().0, fail);
    }
    let mut v = fixture();
    v["step_limit"] = 11.into();
    let a = Archive::record(v).unwrap();
    let data = a.encode().unwrap();
    for n in [0, 1, 100, data.len() / 2, data.len() - 1] {
        assert!(Archive::open(&data[..n]).is_err());
    }
    let b = Archive::open(&data).unwrap();
    assert_eq!(a.playback(), b.playback());
    assert!(
        !String::from_utf8(a.playback())
            .unwrap()
            .contains("unconfirmed")
    );
}
#[test]
fn semantic_substitutions_preserve_links_and_checkpoint_prefixes() {
    let a = Archive::record(fixture()).unwrap();
    let mut b = fixture();
    b["events"][2]["output"]["call_id"] = json!("other");
    b["events"][8]["input"]["reply_to"] = json!("other");
    let c = Archive::record(b.clone()).unwrap();
    assert_eq!(compare(&a, &c, false).unwrap_err().field, "output");
    compare(&a, &c, true).unwrap();
    b["events"][8]["input"]["reply_to"] = json!("f1");
    assert_eq!(
        compare(&a, &Archive::record(b).unwrap(), true)
            .unwrap_err()
            .field,
        "input"
    );
    let mut b = fixture();
    b["events"][10]["bytes"] = json!("later");
    let c = fork(&a, Archive::record(b).unwrap(), "observed").unwrap();
    assert_eq!(
        compare(&a, &c, false).unwrap_err().event.as_deref(),
        Some("done")
    );
    assert!(c.playback().ends_with(b"later"));
    assert!(fork(&a, c, "done").is_err());
}
