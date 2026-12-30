use antigem_mock_core::{Diagnostic, Result, project::*};
use serde_json::{Value, json};

fn source() -> Value {
    serde_json::from_str(include_str!("../../../examples/project.json")).unwrap()
}
fn fixture() -> Fixture {
    serde_json::from_value(source()).unwrap()
}
fn open() -> Project {
    Project::open(fixture()).unwrap()
}
fn req(value: Value) -> Request {
    serde_json::from_value(value).unwrap()
}
fn perform(p: &mut Project, v: Value) -> Result<Value> {
    p.request(None, req(v))
}
fn edit(p: &mut Project, c: Value) -> Result<Value> {
    let r = p.revision();
    perform(
        p,
        json!({"op":"edit","id":format!("e{r}"),"expected":r,"change":c}),
    )
}
fn read(p: &mut Project, path: &str) -> Value {
    perform(p, json!({"op":"read","path":path})).unwrap()
}
fn add(path: &str, text: &str) -> Value {
    json!({"kind":"create","path":path,"content":{"kind":"text","text":text}})
}

#[test]
fn normalized_paths_and_conflicting_spellings() {
    let mut p = open();
    assert_eq!(read(&mut p, "SRC/Price.TS")["path"], "src/price.ts");
    for path in [
        "/abs",
        "..",
        "a/./b",
        "a/../b",
        "a//b",
        "a\\b",
        "src/",
        "c:foo",
        "src/bad.",
        "src/bad ",
        "\0",
        "secret_sentinel",
    ] {
        assert!(edit(&mut p, add(path, "prohibited")).is_err(), "{path:?}")
    }
    assert_eq!(p.revision(), 1);
    edit(&mut p, add("src/É.txt", "first\r\nline\rlast")).unwrap();
    assert_eq!(
        read(&mut p, "src/E\u{301}.TXT")["text"],
        "first\nline\nlast"
    );
    assert!(edit(&mut p, add("src/é.txt", "collision")).is_err());
    let mut v = source();
    v["policy"]["lines"] = json!("crlf");
    v["policy"]["case_sensitive"] = true.into();
    v["policy"]["unicode"] = json!("nfd");
    let mut raw = Project::open(serde_json::from_value(v).unwrap()).unwrap();
    edit(&mut raw, add("src/É.txt", "X\nY")).unwrap();
    assert_eq!(read(&mut raw, "src/E\u{301}.txt")["text"], "X\r\nY");
    assert!(perform(&mut raw, json!({"op":"read","path":"src/é.txt"})).is_err())
}

#[test]
fn range_quota_and_preimage_rejections_are_atomic() {
    let mut v = source();
    v["policy"]["entries"] = 6.into();
    let mut p = Project::open(serde_json::from_value(v).unwrap()).unwrap();
    edit(&mut p, add("demo", "🌲aaa")).unwrap();
    assert_eq!(
        perform(&mut p, json!({"op":"read","path":"demo","offset":1})).unwrap_err(),
        Diagnostic("invalid_utf8_range")
    );
    let partial = perform(&mut p, json!({"op":"read","path":"demo","limit":4})).unwrap();
    assert_eq!(partial["next"], 4);
    assert_eq!(partial["text"], "🌲");
    let before = json!(p.diff().unwrap());
    let digest = &partial["digest"];
    for c in [
        add("extra", "no room"),
        json!({"kind":"patch","path":"demo","before":digest,"old":"aa","text":"ambiguous"}),
        json!({"kind":"replace","path":"demo","before":"stale","content":{"kind":"text","text":"wrong"}}),
        json!({"kind":"rename","path":"demo","to":"README.md","before":digest}),
        json!({"kind":"remove","path":"src/guide.txt","before":"fake"}),
    ] {
        assert!(edit(&mut p, c).is_err());
        assert_eq!(before, json!(p.diff().unwrap()));
        assert_eq!(p.revision(), 2)
    }
    let binary = read(&mut p, "badge.bin");
    assert_eq!(binary["handle"], "badge");
    assert_eq!(binary["octets"], json!([0, 255, 165, 4, 12, 0]));
    let mut v = source();
    let bytes = p.summary()["bytes"].as_u64().unwrap() - 7;
    v["policy"]["bytes"] = json!(bytes + 4);
    let mut q = Project::open(serde_json::from_value(v).unwrap()).unwrap();
    edit(&mut q, add("fit", "1234")).unwrap();
    assert_eq!(
        edit(&mut q, add("over", "!")).unwrap_err(),
        Diagnostic("project_quota")
    );
    assert_eq!(q.summary()["bytes"], bytes + 4)
}
#[test]
fn content_and_index_restore_from_export() {
    let mut p = open();
    let example: Value =
        serde_json::from_str(include_str!("../../../examples/project-steps.json")).unwrap();
    let result: Vec<_> = example["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| perform(&mut p, v.clone()).unwrap())
        .collect();
    assert_eq!(result[1]["output"]["exit"], 1);
    assert_eq!(result[4]["output"]["exit"], 0);
    assert_eq!(result[7]["output"]["exit"], 0);
    assert_eq!(result[7]["process_started"], false);
    assert_eq!(
        result[6]["changes"],
        json!([{"path":"src/price.ts","index":"modified","work":"clean"}])
    );
    let diff = p.diff().unwrap();
    let mut damaged = json!(diff);
    damaged["changes"][0]["after"]["content"]["text"] = json!("forged");
    assert!(
        serde_json::from_value::<Diff>(damaged)
            .unwrap()
            .verify(fixture())
            .is_err()
    );
    assert_eq!(diff.verify(fixture()).unwrap()["work"], result[3]["after"]);
    let current = read(&mut p, "src/price.ts");
    edit(&mut p,json!({"kind":"patch","path":"src/price.ts","before":current["digest"],"old":"a + b","text":"a - b"})).unwrap();
    assert_eq!(
        perform(&mut p, json!({"op":"command","name":"review"})).unwrap()["output"]["exit"],
        1
    );
    edit(&mut p, json!({"kind":"restore","name":"before"})).unwrap();
    assert_eq!(json!(p.diff().unwrap())["changes"], json!([]));
    assert_eq!(p.revision(), 6)
}

#[test]
fn moves_and_permission_changes_preserve_neighbor_files() {
    let mut p = open();
    edit(
        &mut p,
        json!({"kind":"create","path":"new","content":{"kind":"directory"}}),
    )
    .unwrap();
    edit(&mut p, add("new/one", "one")).unwrap();
    let status = perform(&mut p, json!({"op":"stat","path":"new"})).unwrap();
    assert!(
        edit(
            &mut p,
            json!({"kind":"remove","path":"new","before":status["digest"]})
        )
        .is_err()
    );
    assert!(
        edit(
            &mut p,
            json!({"kind":"rename","path":"new","to":"new/sub","before":status["digest"]})
        )
        .is_err()
    );
    edit(
        &mut p,
        json!({"kind":"rename","path":"new","to":"moved","before":status["digest"]}),
    )
    .unwrap();
    let node = read(&mut p, "moved/one");
    assert_eq!(node["created_ms"], 3);
    assert_eq!(node["modified_ms"], 4);
    edit(&mut p,json!({"kind":"permissions","path":"moved/one","before":node["digest"],"mode":{"available":false}})).unwrap();
    assert_eq!(
        perform(&mut p, json!({"op":"read","path":"moved/one"})).unwrap_err(),
        Diagnostic("virtual_unavailable")
    );
    assert_eq!(
        perform(&mut p, json!({"op":"list","path":"moved"})).unwrap()["skipped"],
        1
    );
    assert_eq!(
        perform(&mut p, json!({"op":"search","query":"one"})).unwrap()["total"],
        0
    );
    let diff = p.diff().unwrap().verify(fixture()).unwrap();
    assert_eq!(diff["changed"], 2);
    assert_eq!(read(&mut p, "src/guide.txt")["revision"], 1)
}

#[test]
fn receipts_survive_rollback_without_reapplying() {
    let mut p = open();
    let op =
        json!({"op":"edit","id":"once","expected":1,"lose_reply":true,"change":add("note","once")});
    assert_eq!(
        perform(&mut p, op.clone()).unwrap_err(),
        Diagnostic("project_reply_lost")
    );
    let receipt = perform(&mut p, json!({"op":"receipt","id":"once"})).unwrap();
    assert_eq!(receipt["revision"], 2);
    edit(&mut p, json!({"kind":"restore","name":"initial"})).unwrap();
    assert_eq!(perform(&mut p, op.clone()).unwrap(), receipt);
    assert_eq!(p.revision(), 3);
    assert!(perform(&mut p, json!({"op":"read","path":"note"})).is_err());
    let mut changed = op;
    changed["change"]["path"] = "other".into();
    assert_eq!(
        perform(&mut p, changed).unwrap_err(),
        Diagnostic("operation_conflict")
    )
}
#[test]
fn isolated_projects_keep_owners_distinct() {
    let mut worlds = Projects::default();
    let key = |key_id| Key {
        key_id,
        run: "same".into(),
    };
    for i in [1, 2] {
        worlds.open(key(i), fixture()).unwrap();
    }
    let edit = json!({"op":"edit","expected":1,"id":"edit","change":add("note","one")});
    for actor in ["owner", "reader"] {
        assert!(
            worlds
                .apply(&key(1), Some(actor), req(edit.clone()))
                .is_err()
        )
    }
    worlds.apply(&key(1), Some("developer"), req(edit)).unwrap();
    assert!(
        worlds
            .apply(&key(1), Some("developer"), Request::Export)
            .is_err()
    );
    assert!(worlds.apply(&key(1),Some("developer"),req(json!({"op":"edit","id":"drop","expected":2,"change":{"kind":"restore","name":"initial"}}))).is_err());
    assert_eq!(
        worlds.apply(&key(2), None, Request::View).unwrap()["revision"],
        1
    );
    assert!(worlds.discard(&key(1), 1).is_err());
    worlds.discard(&key(1), 2).unwrap();
    assert!(worlds.open(key(1), fixture()).is_err());
    assert_eq!(worlds.list()["projects"].as_array().unwrap().len(), 1);
}
