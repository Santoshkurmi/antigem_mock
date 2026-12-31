//! CI entry point to the same instance-pinned runner as Studio and MCP.
use super::*;
use serde_json::{Value, json};
use std::{
    thread,
    time::{Duration, Instant},
};
const BAD: Diagnostic = Diagnostic("usage_suite");
pub fn run(args: &[String]) -> Result<ExitCode> {
    if args == ["--help"] {
        println!(
            "antigem-mock suite READY SUITE.json [--format text|json|junit|markdown] [--only CASE-ROW | --shard INDEX/TOTAL] [--expected REVISION] [--profile PROFILE.json]"
        );
        return Ok(ExitCode::SUCCESS);
    }
    let [ready, file, options @ ..] = args else {
        return Err(BAD);
    };
    let pin = client::service_instance(ready)?;
    let send = |packet: Value| -> Result<Value> {
        let (ok, response) = client::service_control(ready, &pin, &packet)?;
        if !ok {
            return Err(Diagnostic("suite_rejected"));
        }
        Ok(response)
    };
    let status = send(json!({"action":"status"}))?;
    let (bytes, format) = read_input(file)?;
    let suite = decode(&bytes, format)?;
    let mut batch = json!({"expected":status["revision"],"suite":suite});
    let mut display = "text";
    let mut names = std::collections::BTreeSet::new();
    for pair in options.chunks(2) {
        let [flag, value] = pair else { return Err(BAD) };
        if !names.insert(flag) {
            return Err(BAD);
        }
        match flag.as_str() {
            "--format" if matches!(value.as_str(), "text" | "markdown" | "json" | "junit") => {
                display = value
            }
            "--profile" => {
                let (bytes, format) = read_input(value)?;
                batch["profile"] = decode(&bytes, format)?;
            }
            "--only" => batch["only"] = json!(value),
            "--shard" => {
                let (i, n) = value.split_once('/').ok_or(BAD)?;
                batch["shard"] = json!({"index":i.parse::<usize>().map_err(|_|BAD)?,"total":n.parse::<usize>().map_err(|_|BAD)?})
            }
            "--expected" => batch["expected"] = json!(value.parse::<u64>().map_err(|_| BAD)?),
            _ => return Err(BAD),
        }
    }
    let view = send(json!({"action":"client_suite_validate","batch":batch}))?;
    let job = send(json!({"action":"client_suite_run","batch":batch,"reviewed":view["review"]}))?;
    let id = job["id"].as_u64().ok_or(BAD)?;
    let start = Instant::now();
    loop {
        let row = send(json!({"action":"client_suite_status","id":id}))?;
        if row["state"] != "running" {
            break;
        }
        if start.elapsed() > Duration::from_secs(95) {
            let _ = send(json!({"action":"client_suite_cancel","id":id}));
            return Err(Diagnostic("suite_timeout"));
        }
        thread::sleep(Duration::from_millis(50))
    }
    let report = send(json!({"action":"client_suite_report","id":id,"format":display}))?;
    let text = report["text"].as_str().ok_or(BAD)?;
    io::stdout()
        .write_all(text.as_bytes())
        .map_err(|_| Diagnostic("write_failed"))?;
    Ok(if report["passed"] == true {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
