use antigem_mock_core::{
    pack::Pack,
    runner::{Runner, Shard, Status, Suite},
};
use serde_json::json;
fn example() -> (Suite, Pack) {
    let suite = serde_json::from_str(include_str!("../../../examples/suite.json")).unwrap();
    let value =
        serde_json::from_str(include_str!("../../../examples/conversation.pack.json")).unwrap();
    (suite, Pack::load(value).unwrap())
}
#[test]
fn typed_runner_restarts_at_the_first_unfinished_case() {
    let (s, p) = example();
    let mut r = Runner::new(s, p).unwrap();
    assert_eq!(r.validate()["selected"], 8);
    assert_eq!(r.dry_run()["eligible_pairs"], 52);
    let shard = Shard { index: 0, count: 1 };
    let partial = r.run(shard, None, |n| n == 3).unwrap();
    assert!(partial.interrupted && !partial.pass());
    assert_eq!(r.last().unwrap().cases.len(), 3);
    let resumed = r
        .run(shard, Some(partial), |n| {
            assert!(n >= 3);
            false
        })
        .unwrap();
    let direct = r.run(shard, None, |_| false).unwrap();
    assert!(resumed.pass() && direct.compare(&resumed).unwrap()["match"] == true);
    assert_eq!(r.coverage(&resumed).unwrap()["attempts"], 12);
    assert_eq!(resumed.cases[0].id, "case-01709cba676e9584");
    assert_eq!(
        r.replay(&resumed.cases[0].id).unwrap().attempts,
        ["retryable", "ok"]
    );
    assert!(resumed.export("junit").unwrap().contains("failures=\"0\""));
    r.reset();
    assert!(r.last().is_none())
}
#[test]
fn case_failure_is_preserved_by_reduction() {
    let (suite, p) = example();
    let mut raw = json!(suite);
    raw["faults"] = json!(["wrong_reply"]);
    raw["mandatory"] = json!([]);
    let mut r = Runner::new(serde_json::from_value(raw).unwrap(), p.clone()).unwrap();
    let report = r
        .run(Shard { count: 1, index: 0 }, None, |_| false)
        .unwrap();
    let row = &report.cases[0];
    assert_eq!(row.status, Status::Failed);
    assert_eq!(row.failed_turns, ["turn_1"]);
    let reduced = Runner::new(r.minimize(&row.id).unwrap(), p).unwrap();
    assert_eq!(reduced.validate()["selected"], 1);
    assert_eq!(reduced.replay(&row.id).unwrap().trace, row.trace)
}
