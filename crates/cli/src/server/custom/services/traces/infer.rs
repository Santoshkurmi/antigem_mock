use super::*;
use mock_core::validation::Schema;
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Object(_) => "object",
        Value::Array(_) => "array",
    }
}
fn output(spec: Option<&Value>) -> Result<Value> {
    spec.and_then(|s| s.get("output"))
        .map(|v| Schema::compile(v).map(|s| s.expanded().clone()))
        .transpose()
        .map(|s| s.unwrap_or(Value::Null))
}
fn increment(map: &mut BTreeMap<String, u64>, name: &str) {
    *map.entry(name.to_owned()).or_default() += 1
}
fn observed_variants(schema: &Value, rows: &[&Record]) -> Vec<Value> {
    let mut results = vec![];
    for key in ["oneOf", "anyOf"] {
        if let Some(variants) = schema[key].as_array() {
            for (index, option) in variants.iter().enumerate() {
                let Ok(compiled) = Schema::compile(option) else {
                    continue;
                };
                let usable = rows
                    .iter()
                    .filter(|r| r.complete && r.masked_outputs == 0 && r.status < 300)
                    .collect::<Vec<_>>();
                let count = usable
                    .iter()
                    .filter(|r| {
                        compiled
                            .validate(&r.response, "", 1)
                            .is_ok_and(|issues| issues.is_empty())
                    })
                    .count();
                results.push(json!({"keyword":key,"index":index,"hits":count,"eligible":usable.len(),"unobserved":count==0}))
            }
        }
    }
    results
}
pub(super) fn summary(plan: &Plan, h: &History, service: &str, revision: u64) -> Result<Value> {
    let Service::Http {
        document,
        behaviors,
        contracts,
        ..
    } = http_service(plan, service)?
    else {
        return Err(ACCESS);
    };
    let mut list = vec![];
    let mut unused = vec![];
    for route in &document.routes {
        let rows = h
            .rows
            .iter()
            .filter(|r| {
                r.project == plan.source.id
                    && r.service == service
                    && r.route == route.id
                    && r.revision == revision
            })
            .collect::<Vec<_>>();
        let mut status = BTreeMap::new();
        let mut errors = BTreeMap::new();
        let mut branches = BTreeMap::new();
        let mut times = vec![];
        for row in &rows {
            if !row.complete {
                continue;
            }
            increment(&mut status, &row.status.to_string());
            for code in &row.codes {
                increment(&mut errors, code)
            }
            if let Some(key) = &row.branch {
                increment(&mut branches, key)
            }
            times.push(row.elapsed_us)
        }
        let declared = behaviors
            .get(&route.id)
            .and_then(|b| b["branches"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|b| b["id"].as_str())
            .collect::<Vec<_>>();
        let missed = declared
            .iter()
            .filter(|name| !branches.contains_key(**name))
            .collect::<Vec<_>>();
        times.sort();
        if times.is_empty() {
            unused.push(&route.id)
        }
        let quantile = |percent: usize| {
            times
                .get((times.len() * percent).div_ceil(100).saturating_sub(1))
                .copied()
        };
        let variants = observed_variants(&output(contracts.get(&route.id))?, &rows);
        list.push(json!({"route":route.id,"method":route.method,"samples":times.len(),"incomplete":rows.len()-times.len(),
            "status":status,"validation":errors,"branches":branches,"unobserved_branches":missed,"variants":variants,
            "p50_us":quantile(50),"p95_us":quantile(95)}))
    }
    let view = json!({"project":plan.source.id,"revision":revision,"service":service,"routes":list,"unused":unused,
        "retention":"bounded synthetic sample","latency":"producer_us"});
    if view.to_string().len() > 131072 {
        return Err(LIMIT);
    }
    Ok(view)
}
fn accepts(declared: &Value, ty: &str) -> bool {
    let matches = |typ: &str| typ == ty || typ == "number" && ty == "integer";
    match &declared["type"] {
        Value::String(s) => matches(s),
        Value::Array(a) => a.iter().filter_map(Value::as_str).any(matches),
        _ => true,
    }
}
fn generated(route: &Route) -> Value {
    let mut fields = json!({});
    if let Some(m) = route.response.records.first().and_then(Value::as_object) {
        for (k, v) in m {
            if field(k) {
                fields[k] = if v.get("$get").is_some() {
                    json!({})
                } else {
                    json!({"type":kind(v)})
                };
            }
        }
    }
    json!({"type":"object","properties":fields})
}
fn infer_fields(
    rows: &[&Record],
    definition: &Value,
    example: &Value,
    input: bool,
) -> Result<Value> {
    let visible = if input {
        &rows[0].observed
    } else {
        &rows[0].allowed
    };
    let mut props = json!({});
    let mut fields = vec![];
    let mut issues = vec![];
    let mut candidates = vec![];
    for key in visible {
        let mut types = BTreeMap::new();
        let mut observed = 0;
        let mut example_value = None;
        for row in rows {
            let data = if input {
                row.request.as_ref()
            } else {
                Some(&row.response)
            };
            if let Some(v) = data.and_then(|s| s.get(key)) {
                increment(&mut types, kind(v));
                observed += 1;
                if example_value.is_none() && v.to_string().len() <= 256 {
                    example_value = Some(v)
                }
            }
        }
        let required = definition["required"]
            .as_array()
            .is_some_and(|a| a.contains(&json!(key)));
        let declared = &definition["properties"][key];
        let reference = &example["properties"][key];
        let optional = observed > 0 && observed < rows.len();
        if required && observed < rows.len() {
            issues.push(json!({"field":key,"kind":"missing_required","breaking":true}))
        } else if optional {
            issues.push(json!({"field":key,"kind":"optional_observed","breaking":false}))
        }
        if observed == 0 && !reference.is_null() {
            issues.push(json!({"field":key,"kind":"missing_example","breaking":false}))
        }
        if !types.is_empty() {
            let names = types.keys().map(String::as_str).collect::<Vec<_>>();
            if names.iter().any(|v| !accepts(declared, v)) {
                issues.push(json!({"field":key,"kind":"type_changed","breaking":true}))
            }
            if !reference.is_null() && names.iter().any(|v| !accepts(reference, v)) {
                issues.push(json!({"field":key,"kind":"example_type_changed","breaking":false}))
            }
            if definition["additionalProperties"] == false && declared.is_null() {
                issues.push(json!({"field":key,"kind":"undeclared_field","breaking":true}))
            }
            if names.len() > 1 {
                issues.push(json!({"field":key,"kind":"ambiguous_types","breaking":false}))
            }
            props[key] = if names.len() == 1 {
                json!({"type":names[0]})
            } else {
                json!({"type":names})
            };
            if observed == rows.len() && observed >= 2 {
                candidates.push(key)
            }
        }
        fields.push(json!({"field":key,"samples":rows.len(),"present":observed,"types":types,"optional":optional,
            "confidence":if observed<2{"insufficient"}else if types.len()>1{"mixed"}else{"consistent_sample"},
            "example":example_value,"declared_type":declared["type"],"template_type":reference["type"]}))
    }
    let schema = json!({"type":"object","properties":props});
    Schema::compile(&schema)?;
    let unobserved = definition["properties"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.keys())
        .filter(|v| field(v) && !visible.contains(*v))
        .collect::<Vec<_>>();
    Ok(
        json!({"fields":fields,"issues":issues,"draft":schema,"required_candidates":candidates,"outside_projection":unobserved}),
    )
}
pub(super) fn infer(plan: &Plan, h: &History, ids: &[u64]) -> Result<Value> {
    let rows = super::compare::select(h, &plan.source.id, ids)?;
    let base = rows[0];
    let Service::Http {
        document,
        contracts,
        behaviors,
        conditions,
        ..
    } = http_service(plan, &base.service)?
    else {
        return Err(ACCESS);
    };
    let route = document
        .routes
        .iter()
        .find(|r| r.id == base.route)
        .ok_or(STALE)?;
    if rows.iter().any(|r| {
        r.route != base.route
            || r.service != base.service
            || r.allowed != base.allowed
            || r.observed != base.observed
            || r.status != base.status
            || r.revision != base.revision
            || r.scope != base.scope
            || !r.codes.is_empty()
    }) {
        return Err(INCOMPLETE);
    }
    let contract = contracts.get(&base.route);
    let current = hash(
        json!([
            route,
            contract,
            behaviors.get(&route.id),
            conditions.get(&route.id)
        ])
        .to_string()
        .as_bytes(),
    );
    let request = contract
        .and_then(|v| v.pointer("/inputs/body"))
        .cloned()
        .unwrap_or_default();
    let response = output(contract)?;
    let example = generated(route);
    let input = infer_fields(&rows, &request, &Value::Null, true)?;
    let output = infer_fields(&rows, &response, &example, false)?;
    let view = json!({"schema":"antigem.inference/v1","service":base.service,"route":base.route,"samples":rows.len(),
        "status":base.status,"template_status":route.response.status,"status_changed":base.status!=route.response.status,
        "definition_changed":current!=base.contract,"review_required":true,"enabled":false,
        "input":input,"output":output,"variants":observed_variants(&response,&rows)});
    if view.to_string().len() > 131072 {
        return Err(LIMIT);
    }
    Ok(view)
}
