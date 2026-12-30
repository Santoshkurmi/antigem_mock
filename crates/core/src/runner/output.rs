use super::*;
use std::fmt::Write;
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
impl Report {
    pub fn export(&self, format: &str) -> Result<String> {
        self.verify()?;
        let mut out = String::new();
        let failures = self.failures();
        let n = self.cases.len();
        let attempts = self.cases.iter().map(|r| r.attempts.len()).sum::<usize>();
        match format {
            "json" => out = json!(self).to_string(),
            "text" => {
                writeln!(
                    out,
                    "{} · seed {} · {}/{} completed · {} attempts",
                    if self.pass() {
                        "PASS"
                    } else if self.interrupted {
                        "INTERRUPTED"
                    } else {
                        "FAIL"
                    },
                    self.seed,
                    n,
                    self.total,
                    attempts
                )
                .unwrap();
                for row in &self.cases {
                    writeln!(
                        out,
                        "{}  {:?}  {}  {} ms  attempts={}",
                        row.id,
                        row.status,
                        row.case.provider,
                        row.virtual_ms,
                        row.attempts.len()
                    )
                    .unwrap();
                }
            }
            "junit" => {
                let partial = usize::from(self.interrupted);
                writeln!(
                    out,
                    "<testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"{partial}\">",
                    escape(&self.title),
                    n + partial,
                    failures.len()
                )
                .unwrap();
                for row in &self.cases {
                    writeln!(
                        out,
                        "  <testcase name=\"{}\" classname=\"{}\" time=\"{:.3}\">",
                        row.id,
                        row.case.provider,
                        row.virtual_ms as f64 / 1000.0
                    )
                    .unwrap();
                    if row.status != Status::Passed {
                        writeln!(out, "    <failure message=\"{:?}\"/>", row.status).unwrap();
                    }
                    writeln!(
                        out,
                        "    <system-out>attempts={}</system-out>\n  </testcase>",
                        row.attempts.len()
                    )
                    .unwrap();
                }
                if self.interrupted {
                    out.push_str("  <testcase name=\"partial\"><error message=\"interrupted\"/></testcase>\n")
                }
                out.push_str("</testsuite>");
            }
            "spans" => {
                out=json!({"schema":"antigem.spans/v1","counts":{"attempts":attempts,"cases":n,"failed":failures.len()},
                    "spans":self.cases.iter().map(|row|json!({"id":row.id,"virtual_ms":row.virtual_ms,"status":row.status,"attempts":row.attempts.len()})).collect::<Vec<_>>()}).to_string();
            }
            _ => return Err(BAD),
        }
        Ok(out)
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Validate {},
    DryRun {},
    Run {
        shard: Option<Shard>,
        until: Option<usize>,
        resume: Option<Report>,
    },
    Replay {
        id: String,
    },
    Compare {
        left: Report,
        right: Report,
    },
    Coverage {
        report: Report,
    },
    Minimize {
        id: String,
    },
    Export {
        report: Report,
        format: String,
    },
    Reset {},
}
pub fn command(
    plan: Value,
    pack: Value,
    command: Value,
    stop: impl Fn(usize) -> bool,
) -> Result<Value> {
    let action: Command = serde_json::from_value(command).map_err(|_| BAD)?;
    match action {
        Command::Compare { left, right } => left.compare(&right),
        Command::Export { report, format } => {
            Ok(json!({"format":format,"content":report.export(&format)?}))
        }
        Command::Reset {} => Ok(json!({"reset":true})),
        action => {
            let mut runner = Runner::new(
                serde_json::from_value(plan).map_err(|_| BAD)?,
                Pack::load(pack)?,
            )?;
            Ok(match action {
                Command::Validate {} => runner.validate(),
                Command::DryRun {} => runner.dry_run(),
                Command::Run {
                    shard,
                    until,
                    resume,
                } => json!(runner.run(
                    shard.unwrap_or(Shard { index: 0, count: 1 }),
                    resume,
                    |n| until.is_some_and(|k| n >= k) || stop(n)
                )?),
                Command::Replay { id } => json!(runner.replay(&id)?),
                Command::Coverage { report } => runner.coverage(&report)?,
                Command::Minimize { id } => json!(runner.minimize(&id)?),
                _ => return Err(BAD),
            })
        }
    }
}
