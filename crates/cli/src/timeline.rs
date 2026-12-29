use super::{Diagnostic, ExitCode, File, Read, Result, Write, decode, io, read_input};
use mock_core::timeline::{ARCHIVE_LIMIT, Archive, compare, fork};
use std::fs::OpenOptions;

pub const HELP: &str =
    "antigem-mock timeline SCRIPT [--fork ARCHIVE --at EVENT] [--save NEW_ARCHIVE]
antigem-mock trace ARCHIVE [--bytes | --against SCRIPT [--semantic]]
antigem-mock compare ARCHIVE CANDIDATE_ARCHIVE [--semantic]";

fn script(path: &str) -> Result<Archive> {
    let (bytes, format) = read_input(path)?;
    Archive::record(decode(&bytes, format)?)
}
fn load(path: &str) -> Result<Archive> {
    let mut data = vec![];
    File::open(path)
        .and_then(|file| file.take(ARCHIVE_LIMIT as u64 + 1).read_to_end(&mut data))
        .map_err(|_| Diagnostic("trace_io"))?;
    Archive::open(&data)
}

fn save(path: &str, archive: &Archive) -> Result<()> {
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let data = archive.encode()?;
    let mut file = opts
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| Diagnostic("trace_create"))?;
    // Keep a partial file for diagnosis on failure. Only a sealed file is usable.
    file.write_all(&data)
        .and_then(|_| file.sync_all())
        .map_err(|_| Diagnostic("trace_io"))
}
fn report(v: serde_json::Value) -> Result<ExitCode> {
    writeln!(io::stdout().lock(), "{v}").map_err(|_| Diagnostic("output_io"))?;
    Ok(ExitCode::SUCCESS)
}
fn check(a: &Archive, b: &Archive, opts: &[String]) -> Result<ExitCode> {
    let semantic = match opts {
        [] => false,
        [s] if s == "--semantic" => true,
        _ => return Err(Diagnostic("usage")),
    };
    match compare(a, b, semantic) {
        Ok(()) => report(serde_json::json!({"match":true,"semantic":semantic})),
        Err(difference) => {
            report(serde_json::json!({"match":false,"semantic":semantic,"first":difference}))?;
            Ok(ExitCode::FAILURE)
        }
    }
}
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [op, path, rest @ ..] = args else {
        return Err(Diagnostic("usage"));
    };
    match op.as_str() {
        "timeline" => {
            let next = script(path)?;
            let (archive, extra) = match rest {
                [f, base, k, event, other @ ..] if f == "--fork" && k == "--at" => {
                    (fork(&load(base)?, next, event)?, other)
                }
                _ => (next, rest),
            };
            match extra {
                [] => (),
                [s, to] if s == "--save" => save(to, &archive)?,
                _ => return Err(Diagnostic("usage")),
            }
            report(archive.timeline().diagnostics())
        }
        "trace" => {
            let archive = load(path)?;
            match rest {
                [] => report(archive.timeline().diagnostics()),
                [flag] if flag == "--bytes" => {
                    io::stdout()
                        .lock()
                        .write_all(&archive.playback())
                        .map_err(|_| Diagnostic("output_io"))?;
                    Ok(ExitCode::SUCCESS)
                }
                [flag, second, options @ ..] if flag == "--against" => {
                    check(&archive, &script(second)?, options)
                }
                _ => Err(Diagnostic("usage")),
            }
        }
        "compare" => {
            let [second, options @ ..] = rest else {
                return Err(Diagnostic("usage"));
            };
            check(&load(path)?, &load(second)?, options)
        }
        _ => Err(Diagnostic("usage")),
    }
}
