use crate::load_scenario;
use mock_core::{Diagnostic, Format, Result, decode};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
    time::Instant,
};

pub const HELP: &str = "antigem-mock generate RULES NAME [--chunk BYTES] [--measure|--preview|--artifact NEW_FILE] [--resume RECORD] [--pause-after CHUNKS]";
const BAD: Diagnostic = Diagnostic("invalid_generate_option");
const IO: Diagnostic = Diagnostic("generator_io");
struct Artifact<'a> {
    path: &'a Path,
    file: File,
    ready: bool,
}
impl<'a> Artifact<'a> {
    fn new(path: &'a Path) -> Result<Self> {
        let mut options = File::options();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| IO)?;
        Ok(Self {
            path,
            file,
            ready: false,
        })
    }
}
impl Drop for Artifact<'_> {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !self.ready
                && let (Ok(a), Ok(b)) = (self.file.metadata(), self.path.symlink_metadata())
                && a.dev() == b.dev()
                && a.ino() == b.ino()
            {
                let _ = std::fs::remove_file(self.path);
            }
        }
    }
}

pub fn run(args: &[String]) -> Result<ExitCode> {
    let [source, name, options @ ..] = args else {
        return Err(BAD);
    };
    let scenario = load_scenario(source)?;
    let program = scenario
        .generators
        .get(name)
        .ok_or(Diagnostic("unknown_generator"))?;
    let mut chunk = program.emit.target_chunk_bytes;
    let mut measure = false;
    let mut preview = false;
    let mut pause = None;
    let mut artifact = None;
    let mut resume = None;
    let mut opts = options.iter();
    while let Some(arg) = opts.next() {
        match arg.as_str() {
            "--chunk" => chunk = opts.next().ok_or(BAD)?.parse().map_err(|_| BAD)?,
            "--measure" => measure = true,
            "--preview" => preview = true,
            "--pause-after" => {
                pause = Some(opts.next().ok_or(BAD)?.parse::<u64>().map_err(|_| BAD)?)
            }
            "--artifact" => artifact = Some(Path::new(opts.next().ok_or(BAD)?)),
            "--resume" => resume = Some(opts.next().ok_or(BAD)?),
            _ => return Err(BAD),
        }
    }
    if (measure as usize + preview as usize + artifact.is_some() as usize) > 1
        || !(4..=65536).contains(&chunk)
    {
        return Err(BAD);
    }
    if preview {
        println!("{}", program.preview());
        return Ok(ExitCode::SUCCESS);
    }
    let start = Instant::now();
    let limit = if artifact.is_some() {
        program.limits.private_spool_bytes
    } else {
        program.limits.payload_bytes_per_reply
    };
    let mut cursor = program.start(limit)?;
    let mut n = 0u64;
    let deadline = || {
        if start.elapsed().as_millis() > u128::from(program.limits.wall_ms) {
            Err(Diagnostic("generator_timeout"))
        } else {
            Ok(())
        }
    };
    if let Some(record) = resume {
        let mut bytes = vec![];
        File::open(record)
            .map_err(|_| IO)?
            .take(32769)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        if bytes.len() > 32768 {
            return Err(BAD);
        }
        let checkpoint = decode(&bytes, Format::Json)?;
        let bad = Diagnostic("cursor_mismatch");
        if checkpoint["recipe"] != program.fingerprint || checkpoint["chunk_size"] != chunk {
            return Err(bad);
        }
        let target = checkpoint["chunks"].as_u64().ok_or(bad)?;
        while n < target {
            deadline()?;
            cursor.chunk(chunk)?.ok_or(bad)?;
            n += 1;
        }
        if checkpoint["sha256"] != cursor.digest() || checkpoint["bytes"] != cursor.bytes {
            return Err(bad);
        }
    }
    let mut output = artifact.map(Artifact::new).transpose()?;
    let mut stdout = io::stdout().lock();
    let mut produced = 0;
    loop {
        deadline()?;
        if pause == Some(produced) {
            break;
        }
        let Some(piece) = cursor.chunk(chunk)? else {
            break;
        };
        if let Some(file) = &mut output {
            file.file.write_all(piece.as_bytes()).map_err(|_| IO)?;
        } else if !measure {
            stdout.write_all(piece.as_bytes()).map_err(|_| IO)?;
        }
        n += 1;
        produced += 1;
    }
    stdout.flush().map_err(|_| IO)?;
    let mut record = cursor.summary();
    record["chunks"] = n.into();
    record["chunk_size"] = chunk.into();
    if let Some(file) = &mut output
        && record["complete"] == true
    {
        file.file.sync_all().map_err(|_| IO)?;
        file.ready = true;
    }
    eprintln!("{record}");
    Ok(ExitCode::from(if record["complete"] == true {
        0
    } else {
        3
    }))
}
