//! The desktop CLI looks only in the current user's per-instance handoff directory.
use mock_core::{Diagnostic, Result};
use std::{env, fs, path::PathBuf};

const STORAGE: Diagnostic = Diagnostic("private_session_directory_unavailable");
fn home() -> Result<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(".antigem_mock"))
        .ok_or(STORAGE)
}
fn check(path: PathBuf) -> Result<PathBuf> {
    let meta = path.symlink_metadata().map_err(|_| STORAGE)?;
    if !meta.is_dir() {
        return Err(STORAGE);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(STORAGE);
        }
    }
    Ok(path)
}
pub fn prepare() -> Result<PathBuf> {
    let path = home()?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(&path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(STORAGE),
    }
    check(path)
}

pub fn default_ready() -> Result<String> {
    const NO_SESSION: Diagnostic = Diagnostic("no_local_session_start_antigem_mock_ui");
    let folder = home()?;
    if !folder.try_exists().map_err(|_| STORAGE)? {
        return Err(NO_SESSION);
    }
    let mut selected = None;
    for entry in fs::read_dir(check(folder)?).map_err(|_| STORAGE)? {
        let entry = entry.map_err(|_| STORAGE)?;
        if !entry.file_type().is_ok_and(|ty| ty.is_file()) {
            continue;
        }
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_prefix("instance-"))
            .and_then(|s| s.strip_suffix(".ready.json"))
        else {
            continue;
        };
        if id.len() != 48 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if selected.is_some() {
            return Err(Diagnostic("multiple_local_sessions_specify_ready_file"));
        }
        selected = entry.path().to_str().map(str::to_owned);
    }
    selected.ok_or(NO_SESSION)
}
