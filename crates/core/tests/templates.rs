use antigem_mock_core::{Diagnostic, matching::Bindings, template::Library};
use serde_json::{Value, json};

fn lib(v: Value) -> Library {
    serde_json::from_value(v).unwrap()
}

#[test]
fn deterministic_iteration_preserves_types_and_literal_source() {
    let doc = json!({"clock_ms":400,"seed":19,
        "parameters":{"n":{"type":"integer","default":42}},
        "fixtures":{"rows":[{"x":1},{"x":"${params.n}"},{"x":null}]},
        "snippets":{"item":{"$get":"arg.v"}}});
    let template = lib(doc);
    template.validate().unwrap();
    let expr = json!({"n":{"$get":"params.n"},"at":{"$clock":"ms"},"missing":{"$get":"capture.unknown","default":false},
        "values":{"$each":{"as":"i","from":{"$get":"fixtures.rows"},"do":{"$call":"item","with":{"v":{"$get":"local.i.x"}}}}},
        "id":{"$id":"item"},"name":{"$fake":"name"}});
    let render = || template.render(&expr, &Bindings::default(), 0).unwrap();
    let s = render();
    assert_eq!(s, render());
    let result: Value = serde_json::from_str(&s).unwrap();
    assert_eq!(result["values"], json!([1, "${params.n}", null]));
    assert_eq!(result["n"], 42);
    assert_eq!(result["at"], 400);
    assert_eq!(result["missing"], false);
}

#[test]
fn invalid_sources_and_unsafe_scope_are_rejected() {
    for invalid in [
        json!({"parameters":{"v":{"type":"number","default":"wrong"}}}),
        json!({"values":{"unknown":true}}),
        json!({"snippets":{"one":{"$call":"two"},"two":{"$call":"one"}}}),
        json!({"snippets":{"leak":{"$get":"env.HOME"}}}),
        json!({"snippets":{"external":{"$sample":{"$ref":"https://example.invalid/schema"}}}}),
        json!({"snippets":{"shadow":{"$each":{"as":"x","from":[],"do":{"$each":{"as":"x","from":[],"do":null}}}}}}),
    ] {
        assert!(lib(invalid).validate().is_err())
    }
    let none = Library::default();
    for invalid in [
        json!({"$shell":"echo hello"}),
        json!({"$text":"${headers.authorization}"}),
        json!({"$get":"capture.secret"}),
        json!({"$get":"capture.missing"}),
        json!({"$call":"absent"}),
    ] {
        assert!(none.render(&invalid, &Bindings::default(), 0).is_err());
    }
}

#[test]
fn prevent_expansion_and_unbounded_intermediate_data() {
    let library = lib(
        json!({"fixtures":{"rows":vec![1;1024],"long":vec![true;1025],"blob":"x".repeat(2000)}}),
    );
    let render = |source: Value| library.render(&source, &Bindings::default(), 0);
    let rows =
        render(json!({"$each":{"from":{"$get":"fixtures.rows"},"as":"i","do":{"$get":"local.i"}}}))
            .unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<i32>>(&rows).unwrap(),
        vec![1; 1024]
    );
    for bad in [
        json!({"$each":{"as":"x","from":{"$get":"fixtures.long"},"do":0}}),
        json!({"$each":{"as":"x","from":{"$get":"fixtures.rows"},"do":{"$get":"fixtures.blob"}}}),
        json!({"$each":{"as":"x","from":{"$get":"fixtures.rows"},"do":{"$each":{"as":"y","from":[1,2,3,4,5,6,7,8],"do":0}}}}),
    ] {
        assert_eq!(render(bad), Err(Diagnostic("template_limit")))
    }
}
