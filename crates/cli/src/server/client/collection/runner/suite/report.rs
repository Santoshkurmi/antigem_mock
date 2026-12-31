use super::*;
use std::fmt::Write;
fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
pub(super) fn render(report: &Value, format: &str) -> Result<Value> {
    let state = report["state"].as_str().ok_or(BAD)?;
    let suite = report["suite"].as_str().ok_or(BAD)?;
    let partial = state != "done";
    let rows = report["results"].as_array().ok_or(BAD)?;
    let measured = report["measurement"].is_object();
    let over = measured && report["measurement"]["within_budget"] != true;
    let failed = rows.iter().filter(|r| r["passed"] != true).count() + usize::from(over);
    let xml = format == "junit";
    let mut out = String::new();
    let environment = report["environment"].as_str().ok_or(BAD)?;
    let command = report["command"].as_str().ok_or(BAD)?;
    let pin = report["pin"]["digest"].as_str().ok_or(BAD)?;
    match format {
        "json" => out = report.to_string(),
        "text" | "markdown" => {
            let _ = writeln!(
                out,
                "{}{}  {state}  {}/{} cases  {failed} failed\nRevision {}  Seed {}  Shard {}/{}\n{}",
                if format == "markdown" { "# " } else { "" },
                suite,
                rows.len(),
                report["selected"],
                report["revision"],
                report["seed"],
                report["shard"]["index"],
                report["shard"]["total"],
                report["digest"].as_str().unwrap_or_default()
            );
            let _ = writeln!(out, "Environment {environment}  Project {pin}\n{command}");
        }
        "junit" => {
            let _ = writeln!(
                out,
                r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuite name="{}" tests="{}" failures="{}" errors="{}">"#,
                escape(suite),
                rows.len() + usize::from(partial) + usize::from(measured),
                failed,
                usize::from(partial)
            );
            let _ = writeln!(
                out,
                r#"<properties><property name="environment" value="{}"/><property name="project" value="{}"/><property name="revision" value="{}"/><property name="seed" value="{}"/><property name="command" value="{}"/></properties>"#,
                escape(environment),
                pin,
                report["revision"],
                report["seed"],
                escape(command)
            );
            if partial {
                let _ = writeln!(
                    out,
                    r#"<testcase name="incomplete"><error message="{}"/></testcase>"#,
                    escape(state)
                );
            }
        }
        _ => return Err(WRONG),
    }
    if format != "json" {
        if measured {
            let m = &report["measurement"];
            if xml {
                let _ = writeln!(out, r#"<testcase name="performance">"#);
                if over {
                    let _ = writeln!(
                        out,
                        r#"<failure message="{}"/>"#,
                        escape(&m["limits_failed"].to_string())
                    );
                }
                let _ = writeln!(
                    out,
                    "<system-out>{}</system-out></testcase>",
                    escape(&m.to_string())
                );
            } else {
                let _ = writeln!(
                    out,
                    "Requests {}/{} · {:.2} requests/s · client p95 {} µs · dispatch p95 {} µs · failed checks {}",
                    m["received"],
                    m["requested"],
                    m["rps"].as_f64().unwrap_or_default(),
                    m["client_us"]["p95"],
                    m["dispatch_us"]["p95"],
                    m["limits_failed"]
                );
            }
        }
        for row in rows {
            let id = row["id"].as_str().ok_or(WRONG)?;
            let passed = row["passed"] == true;
            let first = &row["difference"];
            let detail = if first.is_null() {
                "".into()
            } else {
                format!(
                    "{} {} {} expected {} received {}",
                    first["step"].as_str().unwrap_or("case"),
                    first["code"].as_str().unwrap_or("failure"),
                    first["path"].as_str().unwrap_or_default(),
                    first["expected"],
                    first["actual"]
                )
            };
            let case = row["case"].as_str().unwrap_or(id);
            let cmd = format!(
                "antigem-mock suite READY SUITE.json --only {case} --expected {}",
                report["revision"]
            );
            let trace = row["steps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["bookmark"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            if xml {
                let _ = writeln!(
                    out,
                    r#"<testcase classname="{}" name="{}" time="{:.6}">"#,
                    escape(suite),
                    escape(id),
                    row["elapsed_us"].as_f64().unwrap_or_default() / 1e6
                );
                if !passed {
                    let _ = writeln!(out, r#"<failure message="{}"/>"#, escape(&detail));
                }
                let _ = writeln!(
                    out,
                    "<system-out>{}</system-out></testcase>",
                    escape(&format!("{cmd}\n{trace}\n{detail}"))
                );
            } else {
                let _ = writeln!(
                    out,
                    "\n- {} {id}  {detail}",
                    if passed && row["negative"] == true {
                        "DETECTED"
                    } else if passed {
                        "PASS"
                    } else {
                        "FAIL"
                    }
                );
                if !trace.is_empty() {
                    let _ = writeln!(out, "  Trace {trace}");
                }
                if !passed {
                    let _ = writeln!(out, "  {cmd}");
                }
            }
        }
        if xml {
            out.push_str("</testsuite>\n")
        }
    }
    if out.len() > 524288 || credentials_in(&out) {
        return Err(DENIED);
    }
    Ok(json!({"format":format,"text":out,"partial":partial,"passed":report["passed"]}))
}
