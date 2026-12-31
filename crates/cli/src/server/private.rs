//! New-file-only handoff. Do not remove a replacement left by the operator.
use mock_core::{Diagnostic, Result};
use std::path::{Path, PathBuf};

pub struct Handoff {
    path: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
    #[cfg(unix)]
    _file: std::fs::File,
    #[cfg(windows)]
    reader: Option<std::fs::File>,
}

#[cfg(unix)]
impl Handoff {
    pub fn create(path: &Path, content: &[u8]) -> Result<Self> {
        use std::{
            io::Write,
            os::unix::fs::{MetadataExt, OpenOptionsExt},
        };
        let err = |_| Diagnostic("credential_file");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(err)?;
        let meta = file.metadata().map_err(err)?;
        let mut out = Self {
            path: path.to_owned(),
            identity: (meta.dev(), meta.ino()),
            _file: file,
        };
        out._file.write_all(content).map_err(err)?;
        out._file.sync_all().map_err(err)?;
        Ok(out)
    }
}
// Readers can only open the handoff after access has been restricted.
// Restrict the new, still empty file before writing any key. An exclusive
// sharing mode prevents another process retaining a reader across the ACL change.
#[cfg(windows)]
impl Handoff {
    pub fn create(path: &Path, content: &[u8]) -> Result<Self> {
        use std::{io::Write, os::windows::fs::OpenOptionsExt, process::Command};
        const FAILED: Diagnostic = Diagnostic("credential_file");
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(FAILED)?
            .join("System32");
        let user = Command::new(root.join("whoami.exe"))
            .args(["/user", "/fo", "csv", "/nh"])
            .output()
            .map_err(|_| FAILED)?;
        let csv = String::from_utf8_lossy(&user.stdout);
        let sid = csv
            .rsplit(',')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if !user.status.success()
            || !sid.starts_with("S-1-")
            || !sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
        {
            return Err(FAILED);
        }
        let path = std::path::absolute(path).map_err(|_| FAILED)?;
        let mut file = std::fs::File::options()
            .create_new(true)
            .write(true)
            .share_mode(0)
            .open(&path)
            .map_err(|_| FAILED)?;
        let secured = Command::new(root.join("icacls.exe"))
            .arg(&path)
            .args(["/inheritance:r", "/grant:r", &format!("*{sid}:(F)")])
            .output()
            .is_ok_and(|o| o.status.success());
        if !secured
            || file
                .write_all(content)
                .and_then(|_| file.sync_all())
                .is_err()
        {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(FAILED);
        }
        drop(file);
        // Keep an open reader that denies replacement until shutdown.
        let reader = std::fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|_| FAILED)?;
        Ok(Self {
            path,
            reader: Some(reader),
        })
    }
}
#[cfg(windows)]
impl Drop for Handoff {
    fn drop(&mut self) {
        drop(self.reader.take());
        let _ = std::fs::remove_file(&self.path);
    }
}
#[cfg(not(any(unix, windows)))]
impl Handoff {
    pub fn create(_: &Path, _: &[u8]) -> Result<Self> {
        Err(Diagnostic("private_handoff_unsupported"))
    }
}
#[cfg(unix)]
impl Drop for Handoff {
    fn drop(&mut self) {
        use std::os::unix::fs::MetadataExt;
        if std::fs::symlink_metadata(&self.path).is_ok_and(|m| (m.dev(), m.ino()) == self.identity)
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
