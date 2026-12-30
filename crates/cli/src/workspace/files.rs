//! All resolution after bootstrap is relative to checked directory handles.
use super::*;
use rustix::fs::{self, AtFlags, Mode, OFlags, RenameFlags, ResolveFlags};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::Path,
};

pub(super) const CHANGED: Diagnostic = Diagnostic("workspace_identity_changed");
pub(super) const AMBIGUOUS: Diagnostic = Diagnostic("ambiguous_delivery");
const LINK: Diagnostic = Diagnostic("unsafe_workspace_entry");
pub(super) type Identity = (u64, u64);
pub(super) fn key(file: &File) -> Result<Identity> {
    let s = file.metadata().map_err(|_| IO)?;
    Ok((s.dev(), s.ino()))
}
fn resolve(dir: &File, path: &str, flags: OFlags, mode: Mode) -> Result<File> {
    let scope = ResolveFlags::BENEATH
        | ResolveFlags::NO_SYMLINKS
        | ResolveFlags::NO_MAGICLINKS
        | ResolveFlags::NO_XDEV;
    fs::openat2(
        dir,
        path,
        flags | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        mode,
        scope,
    )
    .map(File::from)
    .map_err(|e| match e {
        rustix::io::Errno::NOSPC => Diagnostic("workspace_full"),
        rustix::io::Errno::LOOP => LINK,
        rustix::io::Errno::NOENT => CHANGED,
        _ => IO,
    })
}
pub(super) fn dir(root: &File, path: &str) -> Result<File> {
    let fd = resolve(
        root,
        path,
        OFlags::RDONLY | OFlags::DIRECTORY,
        Mode::empty(),
    )?;
    let s = fd.metadata().map_err(|_| IO)?;
    if !s.is_dir() || s.uid() != 65534 || s.mode() & 0o777 != 0o700 {
        return Err(CHANGED);
    }
    Ok(fd)
}
fn file(root: &File, name: &str) -> Result<File> {
    let fd = resolve(root, name, OFlags::RDONLY, Mode::empty())?;
    let s = fd.metadata().map_err(|_| IO)?;
    if !s.is_file() || s.nlink() != 1 || s.uid() != 65534 {
        return Err(LINK);
    }
    if s.mode() & 0o777 != 0o600 {
        return Err(Diagnostic("workspace_permission_changed"));
    }
    Ok(fd)
}
fn contents(fd: &File) -> Result<Vec<u8>> {
    let mut b = vec![];
    fd.take(32769).read_to_end(&mut b).map_err(|_| IO)?;
    if b.len() > 32768 {
        return Err(IO);
    }
    Ok(b)
}
fn create(d: &File, name: &str) -> Result<File> {
    resolve(
        d,
        name,
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY,
        Mode::RUSR | Mode::WUSR,
    )
}
fn put(d: &File, name: &str, data: &[u8]) -> Result<File> {
    let mut output = create(d, name)?;
    output
        .write_all(data)
        .and_then(|_| output.sync_all())
        .map_err(|e| {
            if e.raw_os_error() == Some(libc::ENOSPC) {
                Diagnostic("workspace_full")
            } else {
                IO
            }
        })?;
    Ok(output)
}
pub(super) fn write(d: &File, name: &str, value: &Value) -> Result<()> {
    let tmp = format!(".{name}.new");
    put(d, &tmp, value.to_string().as_bytes())?;
    fs::renameat_with(d, &tmp, d, name, RenameFlags::NOREPLACE).map_err(|_| IO)?;
    d.sync_all().map_err(|_| IO)
}
pub(super) fn read(d: &File, name: &str) -> Result<Value> {
    let b = contents(&file(d, name)?)?;
    mock_core::decode(&b, mock_core::Format::Json)
}
pub(super) fn roots() -> Result<(File, File)> {
    let home = File::open("/work").map_err(|_| IO)?;
    Ok((dir(&home, "tree")?, dir(&home, "ledger")?))
}
pub(super) fn initialize(plan: &Plan, run: &str) -> Result<(File, File)> {
    // The mount is fresh, empty, mode 0700, and no untrusted process can
    // write here. Each accepted relative path has already passed review.
    if std::fs::read_dir("/work").map_err(|_| IO)?.next().is_some() {
        return Err(CHANGED);
    }
    let build = |path: &Path| {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
            .map_err(|_| IO)
    };
    build(Path::new("tree"))?;
    build(Path::new("ledger"))?;
    let (tree, ledger) = roots()?;
    for (path, text) in &plan.files {
        if !plan::path_ok(path) {
            return Err(BAD);
        }
        if let Some((parent, _)) = path.rsplit_once('/') {
            build(&Path::new("tree").join(parent))?;
        }
        put(&tree, path, text.as_bytes())?;
    }
    tree.sync_all().map_err(|_| IO)?;
    write(
        &ledger,
        "workspace",
        &json!({"run":run,"root":key(&tree)?,"plan":hash(plan)}),
    )?;
    Ok((tree, ledger))
}
pub(super) struct Target {
    pub parent: File,
    pub leaf: String,
    pub handle: File,
    pub hash: String,
}
impl Target {
    pub fn open(root: &File, path: &str) -> Result<Self> {
        if !plan::path_ok(path) {
            return Err(BAD);
        }
        let (parent, leaf) = match path.rsplit_once('/') {
            Some((d, n)) => (dir(root, d)?, n),
            None => (root.try_clone().map_err(|_| IO)?, path),
        };
        let handle = file(&parent, leaf)?;
        let hash = digest(&contents(&handle)?);
        Ok(Self {
            parent,
            leaf: leaf.to_owned(),
            handle,
            hash,
        })
    }
    pub fn before(&self, grant: &worker::Permit, req: &Request) -> Result<()> {
        if key(&self.parent)? != grant.parent
            || key(&self.handle)? != grant.file
            || self.hash != req.pre
        {
            return Err(CHANGED);
        }
        Ok(())
    }
    pub fn stage(&self, body: &str) -> Result<Identity> {
        let staged = put(&self.parent, ".pending", body.as_bytes())?;
        key(&staged)
    }
    pub fn commit(&self, new: Identity) -> Result<()> {
        let swap = || {
            fs::renameat_with(
                &self.parent,
                ".pending",
                &self.parent,
                &self.leaf,
                RenameFlags::EXCHANGE,
            )
        };
        swap().map_err(|_| IO)?;
        // The exchange preserves the old inode for a second, handle-based
        // comparison. An unexpected prior inode cannot count as success.
        let previous = file(&self.parent, ".pending")?;
        let delivered = file(&self.parent, &self.leaf)?;
        if key(&previous)? != key(&self.handle)?
            || key(&delivered)? != new
            || digest(&contents(&previous)?) != self.hash
        {
            swap().map_err(|_| AMBIGUOUS)?;
            return Err(CHANGED);
        }
        self.parent.sync_all().map_err(|_| AMBIGUOUS)?;
        fs::unlinkat(&self.parent, ".pending", AtFlags::empty()).map_err(|_| AMBIGUOUS)?;
        self.parent.sync_all().map_err(|_| AMBIGUOUS)
    }
    pub fn inject(&self, root: &File, r: &Request) -> Result<()> {
        let d = &self.parent;
        let path = &self.leaf;
        match r.step.fault {
            Fault::SwapFile => {
                let source = file(d, path)?;
                put(d, ".swap", &contents(&source)?)?;
                fs::renameat_with(d, ".swap", d, path, RenameFlags::EXCHANGE).map_err(|_| IO)?
            }
            Fault::SwapDirectory => {
                let (top, _) = r.step.path.split_once('/').ok_or(BAD)?;
                fs::renameat_with(root, top, root, ".previous", RenameFlags::NOREPLACE)
                    .map_err(|_| IO)?;
                fs::mkdirat(root, top, Mode::RWXU).map_err(|_| IO)?
            }
            Fault::ReadOnly => fs::fchmod(&self.handle, Mode::RUSR).map_err(|_| IO)?,
            Fault::Link => {
                fs::renameat_with(d, path, d, ".original", RenameFlags::NOREPLACE)
                    .map_err(|_| IO)?;
                fs::symlinkat("/sim", d, path).map_err(|_| IO)?
            }
            Fault::HardLink => {
                fs::linkat(d, path, d, ".linked", AtFlags::empty()).map_err(|_| IO)?
            }
            Fault::DiskFull => {
                let mut filler = create(root, ".quota")?;
                let block = [0u8; 4096];
                for _ in 0..256 {
                    if let Err(e) = filler.write_all(&block) {
                        return if e.raw_os_error() == Some(libc::ENOSPC) {
                            Ok(())
                        } else {
                            Err(IO)
                        };
                    }
                }
                return Err(IO);
            }
            Fault::Hold => std::thread::sleep(std::time::Duration::from_secs(4)),
            _ => (),
        }
        Ok(())
    }
    pub fn make_ambiguous(&self) -> Result<()> {
        put(&self.parent, ".unknown", b"unrelated synthetic edit")?;
        fs::renameat_with(
            &self.parent,
            ".unknown",
            &self.parent,
            &self.leaf,
            RenameFlags::EXCHANGE,
        )
        .map_err(|_| IO)
    }
}
