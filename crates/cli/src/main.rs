mod assertions;
#[cfg(feature = "server")]
mod client;
#[cfg(feature = "server")]
mod fault_peer;
mod generate;
mod journey;
#[cfg(feature = "server")]
mod operator;
use antigem_mock::{load_scenario, packs, read_input};
mod projects;
#[cfg(feature = "server")]
mod suite;
mod tests_cli;
#[cfg(feature = "server")]
use antigem_mock::server;
mod timeline;
#[cfg(all(feature = "effects", target_os = "linux", target_arch = "x86_64"))]
mod workspace;

use mock_core::{
    Diagnostic, Event, Outcome, Plan, Result, Sink, VirtualClock, decode,
    input::{Mode, Profile, Turn},
    rules::{Position, Scenario},
};
use std::{
    fs::File,
    io::{self, Read, Write},
    ops::ControlFlow,
    process::ExitCode,
};

struct JsonLines<W>(W);
impl<W: Write> JsonLines<W> {
    fn line(&mut self, line: &str) -> Result<()> {
        writeln!(self.0, "{line}").map_err(|_| Diagnostic("output_io"))
    }
}
impl<W: Write> Sink for JsonLines<W> {
    fn send(&mut self, event: &Event) -> Result<ControlFlow<()>> {
        self.line(&serde_json::to_string(event).map_err(|_| Diagnostic("event_encoding"))?)?;
        Ok(ControlFlow::Continue(()))
    }
}

fn run() -> Result<ExitCode> {
    let mut args = std::env::args_os()
        .skip(1)
        .map(|v| v.into_string().map_err(|_| Diagnostic("invalid_arg")))
        .collect::<Result<Vec<_>>>()?;
    #[cfg(feature = "server")]
    if args == ["__action_worker"] {
        return server::services::actions::worker().map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "server")]
    if args == ["__script_worker"] {
        return server::services::scripts::worker().map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "updates")]
    {
        use antigem_mock::updates;
        match args.first().map(String::as_str).unwrap_or("") {
            "update" => return updates::command(&args[1..]).map(|()| ExitCode::SUCCESS),
            "__update-background" => return updates::background().map(|()| ExitCode::SUCCESS),
            op => updates::startup(op),
        }
    }
    if args == ["--version"] || args == ["-V"] {
        println!(
            "antigem-mock {} {}",
            antigem_mock::VERSION,
            antigem_mock::TARGET
        );
        return Ok(ExitCode::SUCCESS);
    }
    if args.first().is_some_and(|v| v == "example") {
        return antigem_mock::handbook::example(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    if args.first().is_some_and(|v| v == "docs") {
        return antigem_mock::handbook::command(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    #[cfg(all(feature = "studio", feature = "yaml"))]
    if args.first().is_some_and(|v| v == "ui") {
        return server::ui(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "server")]
    if args
        .first()
        .is_some_and(|v| matches!(v.as_str(), "ask" | "api"))
    {
        return client::run(&args);
    }
    #[cfg(feature = "server")]
    if args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "run" | "transcript"))
    {
        return server::drive::run(&args);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|s| s == "fault-peer") {
        return fault_peer::run(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|v| v == "suite") {
        return suite::run(&args[1..]);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|s| s == "serve") {
        return server::run(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|k| k == "acp") {
        return server::acp_stdio(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|k| k == "services") {
        return operator::files(&args[1..]);
    }
    #[cfg(feature = "server")]
    if args.first().is_some_and(|k| k == "mcp") {
        if args.get(1).is_some_and(|s| s == "--operator") {
            return operator::run(&args[2..]).map(|_| ExitCode::SUCCESS);
        }
        return server::stdio(&args[1..]).map(|_| ExitCode::SUCCESS);
    }
    if args.first().is_some_and(|k| k == "workspace") {
        #[cfg(all(feature = "effects", target_os = "linux", target_arch = "x86_64"))]
        return workspace::run(&args[1..]);
        #[cfg(not(all(feature = "effects", target_os = "linux", target_arch = "x86_64")))]
        {
            println!(
                "{}",
                serde_json::json!({"available":false,"mode":"virtual","reason":"effects_feature_or_target_unavailable"})
            );
            return Ok(ExitCode::from(2));
        }
    }
    if args.first().is_some_and(|k| k == "test") {
        return tests_cli::run(&args[1..]);
    }
    if args.first().is_some_and(|k| k == "assert") {
        return assertions::run(&args[1..]);
    }
    if args.first().is_some_and(|k| k == "journey") {
        return journey::run(&args[1..]);
    }
    if args.first().is_some_and(|k| k == "project") {
        return projects::run(&args[1..]);
    }
    if args.first().is_some_and(|k| k == "pack") {
        return packs::run(&args[1..]);
    }
    if args.first().is_some_and(|k| k == "generate") {
        return generate::run(&args[1..]);
    }
    if args
        .first()
        .is_some_and(|k| matches!(k.as_str(), "timeline" | "trace" | "compare"))
    {
        return timeline::run(&args);
    }
    if let [command, path, mode @ ..] = args.as_slice()
        && command == "graph"
    {
        let (bytes, format) = read_input(path)?;
        let graph = mock_core::graph::Program::compile(decode(&bytes, format)?)?;
        let mut options = mock_core::graph::Controls::default();
        match mode {
            [] => {}
            [v] if v == "--step" => options.single_step = true,
            [v] if v == "--all" => options.ignore_breakpoints = true,
            _ => return Err(Diagnostic("usage")),
        }
        let run = graph.run(options)?;
        JsonLines(io::stdout().lock())
            .line(&serde_json::to_string(&run).map_err(|_| Diagnostic("graph_encoding"))?)?;
        return Ok(ExitCode::from(u8::from(
            run.disposition == "assertion_failed",
        )));
    }
    let metrics = args.last().is_some_and(|x| x == "--metrics");
    if metrics {
        args.pop();
    }
    if args.is_empty() || matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        #[cfg(feature = "server")]
        println!(
            "AntiGem API Mock {} · simulate APIs, AI models and network protocols\n",
            antigem_mock::VERSION
        );
        #[cfg(not(feature = "server"))]
        println!(
            "AntiGem API Mock {} · offline replay\n",
            antigem_mock::VERSION
        );
        #[cfg(all(feature = "studio", feature = "yaml"))]
        println!(
            "antigem-mock ui [--services] [--host 127.0.0.1|0.0.0.0] [--require-key] [--ready NEW_FILE] [--scenario FILE]\n  Start the AI chat demo, or use --services for API Studio and network examples."
        );
        println!(
            "antigem-mock docs [list|get PAGE|search TEXT] [--json]\nantigem-mock example [NAME]\nTry antigem-mock docs quick_start\n"
        );
        #[cfg(feature = "server")]
        println!(
            "antigem-mock ask [READY_FILE] TEXT [--json]\nantigem-mock api [READY_FILE] GET|POST|PUT|PATCH|DELETE /PATH [JSON|@FILE|-]\nantigem-mock mcp --stdio --docs\nantigem-mock mcp --operator READY_FILE [--write] [--projects] [--sync] [--identities] [--manual] | --delegate NAME\nantigem-mock services ROOT init|init-store|open|validate SLOT\nantigem-mock services ROOT exec JSON|@FILE|-"
        );
        #[cfg(feature = "updates")]
        println!("{}", antigem_mock::updates::HELP);
        println!("{}", tests_cli::HELP);
        #[cfg(feature = "server")]
        println!("antigem-mock test serve PACK");
        println!("{}", generate::HELP);
        println!("{}", timeline::HELP);
        println!("{}", packs::HELP);
        println!("{}", projects::HELP);
        println!(
            "antigem-mock assert review PLAN\nantigem-mock assert check PLAN TRACE --reviewed DIGEST [--text]"
        );
        println!(
            "antigem-mock journey PACK --scripted|--stdio [--until TURN] [--choice TURN:INDEX] [--resume CHECKPOINT] [--retry]"
        );
        #[cfg(feature = "server")]
        println!(
            "antigem-mock acp agent|client --allow|--deny\nantigem-mock mcp --stdio --revision 2026-07-28|2025-11-25 --sample|--config FILE"
        );
        #[cfg(all(feature = "effects", target_os = "linux", target_arch = "x86_64"))]
        println!(
            "antigem-mock workspace probe|preview JOB|run JOB --grant REVIEW_DIGEST (opt-in Linux effects feature)"
        );
        println!("antigem-mock graph FILE [--step|--all]");
        #[cfg(feature = "yaml")]
        println!("antigem-mock <validate|replay> <SCRIPT.json|SCRIPT.yaml> [--metrics]");
        #[cfg(not(feature = "yaml"))]
        println!("antigem-mock <validate|replay> SCRIPT.json [--metrics]");
        println!(
            "antigem-mock validate RULES\nantigem-mock preview RULES --request REQUEST\nantigem-mock explain RULES --request REQUEST [--versus SECOND]"
        );
        #[cfg(feature = "server")]
        println!(
            "{}\n{}\n{}",
            server::HELP,
            server::drive::HELP,
            fault_peer::HELP
        );
        return Ok(ExitCode::SUCCESS);
    }
    if let [op, path, flag, request, extra @ ..] = args.as_slice()
        && matches!(op.as_str(), "explain" | "preview")
        && flag == "--request"
    {
        let scenario = load_scenario(path)?;
        let evaluate = |file: &str| -> Result<mock_core::rules::Decision> {
            let (bytes, format) = read_input(file)?;
            let turn = Turn::chat(
                decode(&bytes, format)?,
                Profile {
                    images: true,
                    tools: true,
                    reasoning: true,
                    stream: true,
                    max_output: 1024,
                    ..Default::default()
                },
                Mode::Strict,
            )
            .map_err(|e| Diagnostic(e.code))?;
            let hints = mock_core::matching::Hints {
                account: Some("default".into()),
                route: Some("chat".into()),
                ..Default::default()
            };
            Ok(scenario.scoped("openai", &turn, &mut Position::default(), false, &hints))
        };
        let left = evaluate(request)?;
        let result = match extra {
            [] if op == "preview" => serde_json::json!({"decision":left,"plan":left.plan}),
            [] => serde_json::json!(left),
            [key, other] if key == "--versus" => {
                let right = evaluate(other)?;
                serde_json::json!({"different_winner":left.winner!=right.winner,"left":left,"right":right})
            }
            _ => return Err(Diagnostic("usage")),
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&result).map_err(|_| Diagnostic("explain_encoding"))?
        );
        return Ok(ExitCode::from(u8::from(left.plan.is_none())));
    }
    let [command, path] = args.as_slice() else {
        return Err(Diagnostic("usage"));
    };
    if !matches!(command.as_str(), "validate" | "replay") {
        return Err(Diagnostic("usage"));
    }
    let (bytes, format) = read_input(path)?;
    let mut sink = JsonLines(io::stdout().lock());
    let value = decode(&bytes, format)?;
    if command == "validate" && value["schema"] == "antigem.graph/v1" {
        mock_core::graph::Program::compile(value)?;
        sink.line("valid")?;
        return Ok(ExitCode::SUCCESS);
    }
    if value["schema"] == "antigem.faults/v1" && command == "validate" {
        let policy: mock_core::faults::Policy =
            serde_json::from_value(value).map_err(|_| Diagnostic("invalid_policy"))?;
        policy.compile()?;
        sink.line("valid")?;
        return Ok(ExitCode::SUCCESS);
    }
    if value["schema"] == "antigem.timeline/v1" && command == "validate" {
        mock_core::timeline::Archive::record(value)?;
        sink.line("valid")?;
        return Ok(ExitCode::SUCCESS);
    }
    let plan = if value["schema"] == "antigem.rules/v1" && command == "validate" {
        let checked = Scenario::compile(value)?;
        for warning in checked.lint {
            eprintln!("lint: {warning}")
        }
        sink.line("valid")?;
        return Ok(ExitCode::SUCCESS);
    } else {
        let script = serde_json::from_value(value).map_err(|_| Diagnostic("invalid_contract"))?;
        Plan::compile(script, mock_core::SUPPORTED)?
    };
    if command == "validate" {
        sink.line("valid")?;
        return Ok(ExitCode::SUCCESS);
    }
    let receipt = plan.execute(&mut VirtualClock::default(), &mut sink)?;
    sink.line(&serde_json::to_string(&receipt).map_err(|_| Diagnostic("receipt_encoding"))?)?;
    if metrics {
        let status = std::fs::read_to_string("/proc/self/status")
            .map_err(|_| Diagnostic("metrics_unavailable"))?;
        let kib = status
            .lines()
            .find_map(|s| s.strip_prefix("VmHWM:"))
            .and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok())
            .ok_or(Diagnostic("metrics_unavailable"))?;
        eprintln!("{}", serde_json::json!({"peak_rss_kib":kib}));
    }
    Ok(ExitCode::from(u8::from(
        receipt.outcome != Outcome::Completed,
    )))
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("{error}");
        ExitCode::from(2)
    })
}
