use crate::{packs, read_input};
use mock_core::{
    Diagnostic, Result, parse,
    project::{Diff, Fixture, Project, Request, Script},
};
use serde_json::json;
use std::io::Write;
use std::process::ExitCode;

pub const HELP: &str = "antigem-mock project inspect FIXTURE
antigem-mock project run FIXTURE STEPS [--diff]
antigem-mock project verify FIXTURE DIFF";
const BAD: Diagnostic = Diagnostic("project_usage");

pub fn run(args: &[String]) -> Result<ExitCode> {
    let [action, path, extra @ ..] = args else {
        return Err(BAD);
    };
    let (bytes, format) = read_input(path)?;
    let fixture: Fixture = parse(&bytes, format)?;
    let output = match (action.as_str(), extra) {
        ("verify", [diff]) => {
            let file: Diff = serde_json::from_value(packs::read(diff)?).map_err(|_| BAD)?;
            json!(file.verify(fixture)?).to_string()
        }
        ("inspect", []) => Project::open(fixture)?
            .request(None, Request::View)?
            .to_string(),
        ("run", [file, flags @ ..]) if flags.is_empty() || flags == ["--diff"] => {
            let (bytes, format) = read_input(file)?;
            let script: Script = parse(&bytes, format)?;
            if script.schema != "antigem.project-run/v1"
                || script.steps.is_empty()
                || script.steps.len() > 256
            {
                return Err(BAD);
            }
            let mut project = Project::open(fixture)?;
            let mut events = vec![];
            let mut size = 0;
            for step in script.steps {
                let value = project.request(None, step)?;
                if flags.is_empty() {
                    size += value.to_string().len();
                    if size > mock_core::MAX_OUTPUT {
                        return Err(Diagnostic("project_report_limit"));
                    }
                    events.push(value)
                }
            }
            let diff = project.diff()?;
            if flags.is_empty() {
                json!({"synthetic":true,"events":events,"diff":diff}).to_string()
            } else {
                json!(diff).to_string()
            }
        }
        _ => return Err(BAD),
    };
    if output.len() + 1 > mock_core::MAX_OUTPUT {
        return Err(Diagnostic("project_report_limit"));
    }
    writeln!(std::io::stdout().lock(), "{output}").map_err(|_| Diagnostic("project_output"))?;
    Ok(ExitCode::SUCCESS)
}
