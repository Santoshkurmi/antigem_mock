use antigem_mock_core::generation::{Limits, Program};
use serde_json::{Value, json};
use std::sync::Arc;

fn program(recipe: Value) -> Arc<Program> {
    Arc::new(Program::compile(recipe, Limits::default(), 42).unwrap())
}
fn collect(p: &Arc<Program>, size: usize) -> String {
    let mut output = String::new();
    let mut cursor = p.start(u64::MAX).unwrap();
    while let Some(chunk) = cursor.chunk(size).unwrap() {
        assert!(chunk.len() <= size);
        output.push_str(&chunk)
    }
    assert_eq!(cursor.bytes as usize, output.len());
    assert!(cursor.summary()["complete"] == true);
    output
}

#[test]
fn repeat_strides_and_nested_jumps() {
    let p = program(
        json!({"kind":"utf8_text","range":{"start":4,"end":0,"step":-1,"index":"i","body":[
            {"continue":{"index":"i","eq":3}},
            {"for_each":{"index":"label","values":["a","b","c"],"body":[
                {"break":{"index":"i","eq":1,"target":"i"}},
                {"text":"${i}${label}"}
            ]}}
        ]}}),
    );
    assert_eq!(collect(&p, 4), "4a4b4c2a2b2c");
    let p =
        program(json!({"kind":"utf8_text","repeat":{"times":0,"index":"i","body":[{"text":"x"}]}}));
    assert_eq!(collect(&p, 40), "");
}

#[test]
fn bounded_conditions_and_scopes() {
    let p = program(
        json!({"kind":"markdown","repeat":{"times":1,"index":"doc","body":[
            {"while":{"index":"i","start":1,"step":1,"limit":5,"condition":{"index":"i","lt":4},"body":[{"text":"${i}"}]}},
            {"until":{"index":"j","start":3,"step":-1,"limit":3,"condition":{"index":"j","eq":1},"body":[{"text":"${j}"}]}}
        ]}}),
    );
    assert_eq!(collect(&p, 4), "123321");
    for bad in [
        json!({"kind":"utf8_text","range":{"start":1,"end":15,"step":0,"index":"i","body":[{"text":"x"}]}}),
        json!({"kind":"utf8_text","repeat":{"times":u64::MAX,"index":"i","body":[{"text":"x"}]}}),
        json!({"kind":"utf8_text","repeat":{"times":10,"index":"i","body":[]}}),
        json!({"kind":"utf8_text","repeat":{"times":10,"index":"i","body":[{"repeat":{"times":1,"index":"i","body":[{"text":"x"}]}}]}}),
        json!({"kind":"utf8_text","until":{"start":1,"step":-1,"limit":3,"condition":{"index":"i","eq":5},"index":"i","body":[{"text":"x"}]}}),
    ] {
        assert!(Program::compile(bad, Limits::default(), 42).is_err())
    }
}

#[test]
fn structured_writers_and_checkpoint() {
    let p = program(
        json!({"kind":"json","repeat":{"times":12,"index":"i","body":[
            {"record":{"number":{"$index":"i"},"text":"line \"${i}\" 🌲\n"}}
        ]}}),
    );
    let mut cursor = p.start(10000).unwrap();
    let prefix = cursor.chunk(17).unwrap().unwrap();
    let mut checkpoint = cursor.clone();
    let mut suffix = String::new();
    while let Some(s) = cursor.chunk(7).unwrap() {
        suffix.push_str(&s)
    }
    while checkpoint.chunk(65536).unwrap().is_some() {}
    assert_eq!(checkpoint.digest(), cursor.digest());
    let parsed: Value = serde_json::from_str(&(prefix + &suffix)).unwrap();
    assert_eq!(parsed[11]["number"], 12);
    assert_eq!(parsed[0]["text"], "line \"1\" 🌲\n");
    let csv = program(
        json!({"kind":"csv","repeat":{"times":2,"index":"i","body":[{"row":["\"","${i}"]}]}}),
    );
    assert_eq!(collect(&csv, 64), "\"\"\"\",\"1\"\n\"\"\"\",\"2\"\n");
    let source = program(
        json!({"kind":"source","fence":"rust","repeat":{"times":1,"index":"i","body":[{"text":"fn main() {}"}]}}),
    );
    assert_eq!(collect(&source, 4), "```rust\nfn main() {}\n```\n")
}

#[test]
fn budgets_and_tokenizer_are_chunk_invariant() {
    let p = program(
        json!({"kind":"utf8_text","exact_tokens":6,"tokenizer":"unicode-whitespace/v1",
        "repeat":{"index":"i","times":3,"body":[{"marker":{"name":"latest","text":"🌲 "}},{"text":"a\u{301}\n"}]}}),
    );
    assert_eq!(collect(&p, 4), collect(&p, 1024));
    let mut cursor = p.start(2).unwrap();
    assert!(cursor.chunk(16).is_err());
    assert!(cursor.chunk(16).is_err());
    let lines = program(
        json!({"kind":"utf8_text","repeat":{"index":"i","times":2,"body":[
            {"fixed_line":{"bytes_including_lf":1,"prefix":"x","fill":"-","suffix":"y"}}
        ]}}),
    );
    assert!(lines.start(1).is_err());
    assert!(lines.start(2).unwrap().chunk(100).is_err());
    let p = program(json!({"kind":"json","repeat":{"times":0,"index":"i","body":[{"record":1}]}}));
    assert_eq!(collect(&p, 4), "[]");
}

#[test]
fn zip_and_product_preserve_typed_fields_and_plateaus() {
    let p = program(
        json!({"kind":"json_lines","for_each":{"index":"pair","zip":{"code":[1,2],"town":["青森","B"]},
        "body":[{"repeat":{"index":"copy","times":2,"body":[{"record":{"town":"${pair.town}","number":{"$index":"pair.code"},"copy":{"$index":"copy"}}}]}}]}}),
    );
    let records: Vec<Value> = collect(&p, 11)
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(records.len(), 4);
    assert_eq!(records[1], json!({"town":"青森","number":1,"copy":2}));
    assert_eq!(records[2]["number"], 2);
    let bad = json!({"kind":"utf8_text","for_each":{"index":"pair","zip":{"a":[1,2],"b":[1]},"body":[{"text":"test"}]}});
    assert!(Program::compile(bad, Limits::default(), 1).is_err());
    let zero = program(
        json!({"kind":"utf8_text","repeat":{"index":"i","times":10000,"body":[{"continue":{"index":"i","gte":1}},{"text":"no"}]}}),
    );
    assert!(zero.start(1).unwrap().chunk(4096).is_err());
}
