//! New-file-only handoff. Do not remove a replacement left by the operator.
use mock_core::{Diagnostic, Result};
use std::path::{Path, PathBuf};

pub struct Handoff {
    path: PathBuf,
    #[cfg(unix)]
    identity: (u64, u64),
    #[cfg(unix)]
    _file: std::fs::File,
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
#[cfg(not(unix))]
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
