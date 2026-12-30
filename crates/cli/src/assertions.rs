use mock_core::{Diagnostic, Result, assertions::Reviewed};
use serde_json::json;
use std::{
    io::{self, Write},
    process::ExitCode,
};
const BAD: Diagnostic = Diagnostic("assertion_usage");
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [action, plan, extra @ ..] = args else {
        return Err(BAD);
    };
    let plan = Reviewed::compile(crate::packs::read(plan)?)?;
    let mut out = io::stdout().lock();
    let io_error = |_| Diagnostic("assertion_io");
    match (action.as_str(), extra) {
        ("review", []) => {
            writeln!(out, "{}", json!({"expected_sha256":plan.digest})).map_err(io_error)?;
            Ok(ExitCode::SUCCESS)
        }
        ("check", [trace, flag, hash, tail @ ..])
            if flag == "--reviewed" && (tail.is_empty() || tail == ["--text"]) =>
        {
            let report = plan.check(crate::packs::read(trace)?, hash)?;
            if tail.is_empty() {
                writeln!(out, "{report}").map_err(io_error)?
            } else {
                writeln!(
                    out,
                    "{} · seed {}",
                    report["status"].as_str().unwrap_or("invalid"),
                    report["seed"]
                )
                .map_err(io_error)?;
                for row in report["assertions"].as_array().ok_or(BAD)? {
                    writeln!(
                        out,
                        "{}  {}  {}  {}",
                        row["status"], row["id"], row["reason"], row["segment"]
                    )
                    .map_err(io_error)?
                }
                writeln!(
                    out,
                    "First divergence {}\nCoverage {}\nUntouched {}\nLeaks {}",
                    report["first"], report["coverage"], report["untouched"], report["leaks"]
                )
                .map_err(io_error)?;
            }
            Ok(ExitCode::from(u8::from(report["status"] != "pass")))
        }
        _ => Err(BAD),
    }
}
