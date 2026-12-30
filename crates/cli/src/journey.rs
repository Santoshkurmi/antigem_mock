use mock_core::{
    Diagnostic, Format, Result,
    journey::{Journey, Options},
    parse,
};
use std::{
    io::{self, BufRead, Read, Write},
    process::ExitCode,
};

const USAGE: Diagnostic = Diagnostic("journey_usage");
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [path, mode, rest @ ..] = args else {
        return Err(USAGE);
    };
    let scripted = match mode.as_str() {
        "--scripted" => true,
        "--stdio" => false,
        _ => return Err(USAGE),
    };
    let mut options = Options::default();
    let mut args = rest.iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--until" if options.until.is_none() => {
                options.until = Some(args.next().ok_or(USAGE)?.parse().map_err(|_| USAGE)?)
            }
            "--resume" if options.resume.is_none() => {
                options.resume = Some(
                    serde_json::from_value(crate::packs::read(args.next().ok_or(USAGE)?)?)
                        .map_err(|_| USAGE)?,
                )
            }
            "--retry" if !options.retry => options.retry = true,
            "--choice" if options.choice.is_none() => {
                let (t, i) = args.next().ok_or(USAGE)?.split_once(':').ok_or(USAGE)?;
                options.choice =
                    Some((t.parse().map_err(|_| USAGE)?, i.parse().map_err(|_| USAGE)?));
            }
            _ => return Err(USAGE),
        }
    }
    let pack = Journey::compile(crate::packs::read(path)?)?;
    let mut stdin = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut emit = |v: &serde_json::Value| {
        writeln!(out, "{v}")
            .and_then(|_| out.flush())
            .map_err(|_| Diagnostic("journey_io"))
    };
    let report = pack.run(options, scripted, |v| {
        emit(v)?;
        let mut line = vec![];
        (&mut stdin)
            .take(4097)
            .read_until(b'\n', &mut line)
            .map_err(|_| Diagnostic("journey_io"))?;
        if line.len() > 4096 {
            return Err(USAGE);
        }
        if line.last() != Some(&b'\n') {
            return Ok(None);
        }
        parse(&line, Format::Json).map(Some)
    })?;
    emit(&report)?;
    Ok(ExitCode::from(u8::from(report["status"] == "interrupted")))
}
