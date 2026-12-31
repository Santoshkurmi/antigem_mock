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
    let failed = rows.iter().filter(|r| r["passed"] != true).count();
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
                rows.len() + usize::from(partial),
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
            let cmd = format!(
                "antigem-mock suite READY SUITE.json --only {id} --expected {}",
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
