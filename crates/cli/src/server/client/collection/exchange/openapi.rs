use super::*;
pub(super) fn requests(input: &Input, report: &mut Report) -> Result<Vec<Row>> {
    let doc = checked(&input.text)?;
    let review =
        crate::server::services::client_runs::openapi(&input.id, &input.service, doc.clone())?;
    let mut rows = vec![];
    for (path, operations) in doc["paths"].as_object().ok_or(INVALID_FORMAT)? {
        for (method, op) in operations.as_object().ok_or(INVALID_FORMAT)? {
            let id = text(&op["operationId"])?;
            let (status, response) = op["responses"]
                .as_object()
                .and_then(|v| v.iter().next())
                .ok_or(INVALID_FORMAT)?;
            let status = status.parse::<u16>().map_err(|_| INVALID_FORMAT)?;
            let mut request = json!({"method":method.to_ascii_uppercase(),"url":path,"path":{},"query":[],"headers":[]});
            for param in list(op, "parameters")? {
                let name = text(&param["name"])?;
                let Some(v) = input.values.get(name) else {
                    if param["required"] == true {
                        return Err(MISSING_VALUE);
                    }
                    report.kept(
                        &format!("/paths/{path}/{method}/parameters/{name}"),
                        "optional_parameter_unset",
                    );
                    continue;
                };
                match text(&param["in"])? {
                    "path" => request["path"][name] = json!(v),
                    "query" => request["query"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!([name, v])),
                    "header" => request["headers"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!([name, v])),
                    _ => return Err(UNSUPPORTED),
                }
            }
            if let Some(example) = review["samples"].get(id) {
                request["body"] = json!({"kind":"json","value":example})
            }
            let link = format!(
                "/paths/{}/{method}",
                path.replace('~', "~0").replace('/', "~1")
            );
            let example = &response["content"]["application/json"]["example"];
            rows.push(Row{path:link.clone(),raw:Value::Null,partial:json!({"id":id,"status":status,"request":request,
                "description":format!("OpenAPI operation {id}"),"examples":[{"status":status,"body":example}]})});
            report.mapped(&link, &format!("operation_id:{id}"))
        }
    }
    report.kept("/components", "schema_stays_in_contract_source");
    Ok(rows)
}
