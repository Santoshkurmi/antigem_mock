//! Headless runner. Standard output is reserved for the selected artifact.
use crate::packs::read;
use mock_core::{
    Diagnostic, Result,
    runner::{self, Report},
};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub const HELP:&str="antigem-mock test validate|dry-run|run SUITE PACK [--shard I/N] [--until N] [--resume REPORT] [--format json|text|junit|spans]
antigem-mock test replay|minimize SUITE PACK CASE
antigem-mock test coverage SUITE PACK REPORT
antigem-mock test compare LEFT RIGHT
antigem-mock test export REPORT FORMAT
antigem-mock test reset";
const BAD: Diagnostic = Diagnostic("runner_usage");

fn execute(suite: Value, pack: Value, command: Value) -> Result<Value> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let work = move || runner::command(suite, pack, command, |_| signal.load(Ordering::Acquire));
    #[cfg(feature = "server")]
    {
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|BAD)?.block_on(async move{
            let mut task=tokio::task::spawn_blocking(work);
            tokio::select!{
                result=&mut task=>result.map_err(|_|BAD)?,
                _=tokio::signal::ctrl_c()=>{stop.store(true,Ordering::Release);task.await.map_err(|_|BAD)?}
            }
        })
    }
    #[cfg(not(feature = "server"))]
    work()
}
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [action, rest @ ..] = args else {
        return Err(BAD);
    };
    let mut suite = Value::Null;
    let mut pack = Value::Null;
    let mut command = json!({"action":action.replace('-',"_")});
    let mut format = "json";
    match (action.as_str(), rest) {
        #[cfg(feature = "server")]
        ("serve", [file]) => {
            return crate::server::serve_pack(mock_core::pack::Pack::load(read(file)?)?)
                .map(|_| ExitCode::SUCCESS);
        }
        ("reset", []) => {}
        ("compare", [left, right]) => {
            command["left"] = read(left)?;
            command["right"] = read(right)?;
        }
        ("export", [report, f]) => {
            command["report"] = read(report)?;
            command["format"] = json!(f);
        }
        (kind, [s, p, options @ ..]) => {
            suite = read(s)?;
            pack = read(p)?;
            match (kind, options) {
                ("run", args) => {
                    let mut flags = std::collections::BTreeSet::new();
                    for pair in args.chunks(2) {
                        let [flag, value] = pair else { return Err(BAD) };
                        if !flags.insert(flag) {
                            return Err(BAD);
                        }
                        let number = |s: &str| s.parse::<usize>().map_err(|_| BAD);
                        match flag.as_str() {
                            "--format"
                                if matches!(
                                    value.as_str(),
                                    "json" | "text" | "junit" | "spans"
                                ) =>
                            {
                                format = value
                            }
                            "--shard" => {
                                let (i, n) = value.split_once('/').ok_or(BAD)?;
                                command["shard"] = json!({"index":number(i)?,"count":number(n)?})
                            }
                            "--until" => command["until"] = json!(number(value)?),
                            "--resume" => command["resume"] = read(value)?,
                            _ => return Err(BAD),
                        }
                    }
                }
                ("replay" | "minimize", [id]) => command["id"] = json!(id),
                ("coverage", [r]) => command["report"] = read(r)?,
                ("validate" | "dry-run", []) => {}
                _ => return Err(BAD),
            }
        }
        _ => return Err(BAD),
    }
    let result = execute(suite, pack, command)?;
    let mut code = 0;
    let data = if action == "run" {
        let report: Report = serde_json::from_value(result).map_err(|_| BAD)?;
        if report.interrupted {
            code = 3
        } else if !report.pass() {
            code = 1
        }
        report.export(format)?
    } else if action == "export" {
        result["content"].as_str().ok_or(BAD)?.to_string()
    } else {
        if result["match"] == false || action == "replay" && result["status"] != "passed" {
            code = 1
        }
        result.to_string()
    };
    if data.len() > mock_core::MAX_OUTPUT {
        return Err(BAD);
    }
    writeln!(io::stdout().lock(), "{data}").map_err(|_| Diagnostic("runner_io"))?;
    Ok(ExitCode::from(code))
}
