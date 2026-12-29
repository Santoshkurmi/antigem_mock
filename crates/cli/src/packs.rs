use mock_core::{
    Diagnostic, Format, Result,
    pack::{Pack, review},
};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

const BAD: Diagnostic = Diagnostic("pack_usage");
const IO: Diagnostic = Diagnostic("pack_io");
pub const HELP: &str = "antigem-mock pack review RECORDING
antigem-mock pack seal RECORDING --reviewed --out NEW_PACK
antigem-mock pack inspect|run|rules PACK
antigem-mock pack compare LEFT RIGHT [--strict]
antigem-mock pack branch PACK TURN
antigem-mock pack minimize PACK FAILURE_ID --out NEW_PACK";

pub fn read(path: &str) -> Result<Value> {
    let meta = Path::new(path).symlink_metadata().map_err(|_| IO)?;
    if !meta.is_file() {
        return Err(Diagnostic("pack_regular_file_required"));
    }
    let file = File::open(path).map_err(|_| IO)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let stat = file.metadata().map_err(|_| IO)?;
        if stat.ino() != meta.ino() || stat.dev() != meta.dev() {
            return Err(IO);
        }
    }
    let mut data = Vec::new();
    file.take(mock_core::MAX_INPUT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| IO)?;
    mock_core::decode(&data, Format::Json)
}
fn write(path: &str, pack: &Pack) -> Result<Value> {
    let data = serde_json::to_vec(pack).map_err(|_| BAD)?;
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| IO)?;
    file.write_all(&data)
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.sync_all())
        .map_err(|_| IO)?;
    pack.inspect()
}
pub fn run(args: &[String]) -> Result<ExitCode> {
    let [action, path, extra @ ..] = args else {
        return Err(BAD);
    };
    let value = read(path)?;
    let pack = || Pack::load(value.clone());
    let response = match (action.as_str(), extra) {
        ("review", []) => json!(review(&value)?),
        ("seal", [a, key, dest]) if a == "--reviewed" && key == "--out" => {
            let assessment = review(&value)?;
            if !assessment.exportable {
                return Err(Diagnostic("unresolved_sensitive_data"));
            }
            write(dest, &assessment.recording.seal()?)?
        }
        ("inspect", []) => pack()?.inspect()?,
        ("run", []) => pack()?.run()?,
        ("rules", []) => pack()?.rules()?.clone(),
        ("compare", [right]) => pack()?.compare(&Pack::load(read(right)?)?, false)?,
        ("compare", [right, flag]) if flag == "--strict" => {
            pack()?.compare(&Pack::load(read(right)?)?, true)?
        }
        ("branch", [turn]) => json!(pack()?.branch(turn.parse().map_err(|_| BAD)?)?),
        ("minimize", [target, key, dest]) if key == "--out" => {
            write(dest, &pack()?.minimize(target)?)?
        }
        _ => return Err(BAD),
    };
    let failed = ["match", "pass", "exportable"]
        .iter()
        .any(|k| response[k] == false);
    writeln!(std::io::stdout().lock(), "{response}").map_err(|_| IO)?;
    Ok(ExitCode::from(u8::from(failed)))
}
