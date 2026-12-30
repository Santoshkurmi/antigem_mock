//! Launch only our fixed helpers under Bubblewrap. There are no writable
//! host mounts. The client and worker have different namespaces and pipes.
use super::*;
use rustix::process::{Resource, Rlimit, setrlimit};
use seccompiler::{BpfProgram, SeccompAction, SeccompFilter};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIBS: [&str; 5] = [
    "/lib64/ld-linux-x86-64.so.2",
    "/usr/lib/libc.so.6",
    "/usr/lib/libgcc_s.so.1",
    "/usr/lib/libm.so.6",
    "/usr/lib/libsqlite3.so.0",
];
const NS: [&str; 7] = ["user", "mnt", "pid", "net", "ipc", "uts", "cgroup"];
const HOST: Diagnostic = Diagnostic("workspace_isolation_unavailable");
const MAX: usize = 1 << 20;

fn namespaces() -> Result<Vec<u64>> {
    NS.iter()
        .map(|n| {
            fs::metadata(format!("/proc/self/ns/{n}"))
                .map(|m| m.ino())
                .map_err(|_| HOST)
        })
        .collect()
}
fn status() -> Result<String> {
    fs::read_to_string("/proc/self/status").map_err(|_| HOST)
}
fn proc_field<'a>(status: &'a str, key: &str) -> Result<&'a str> {
    status
        .lines()
        .find_map(|l| l.strip_prefix(key)?.split_whitespace().next())
        .ok_or(HOST)
}
pub fn guard(leaf: bool) -> Result<Value> {
    let info = status()?;
    if proc_field(&info, "Uid:")? != "65534"
        || proc_field(&info, "Gid:")? != "65534"
        || proc_field(&info, "CapEff:")? != "0000000000000000"
        || proc_field(&info, "NoNewPrivs:")? != "1"
        || std::env::vars_os().any(|(k, v)| k != "PWD" || v != "/work")
        || std::env::current_dir().map_err(|_| HOST)? != std::path::Path::new("/work")
    {
        return Err(HOST);
    }
    let mounted = fs::read_to_string("/proc/self/mountinfo").map_err(|_| HOST)?;
    let mut work = false;
    let mut root = false;
    for line in mounted.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let target = *fields.get(4).ok_or(HOST)?;
        let ro = fields.get(5).ok_or(HOST)?.split(',').any(|v| v == "ro");
        if target == "/work" {
            if !line.contains(" - tmpfs ") || !line.contains("size=1024k") || ro {
                return Err(HOST);
            }
            work = true;
        } else {
            if !ro || !matches!(target, "/" | "/proc" | "/sim") && !LIBS.contains(&target) {
                return Err(HOST);
            }
            if target == "/" {
                root = line.contains(" - tmpfs ")
            }
        }
    }
    let links = fs::read_to_string("/proc/net/dev").map_err(|_| HOST)?;
    if !work
        || !root
        || links.lines().skip(2).any(|l| !l.trim().starts_with("lo:"))
        || fs::read_dir("/proc/self/fd").map_err(|_| HOST)?.count() > 4
    {
        return Err(HOST);
    }
    let ids = namespaces()?;
    for (resource, n) in [
        (Resource::Cpu, 5),
        (Resource::Fsize, 1048576),
        (Resource::As, 268435456),
        (Resource::Nofile, 32),
        (Resource::Core, 0),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(n),
                maximum: Some(n),
            },
        )
        .map_err(|_| HOST)?;
    }
    if leaf {
        setrlimit(
            Resource::Nproc,
            Rlimit {
                current: Some(0),
                maximum: Some(0),
            },
        )
        .map_err(|_| HOST)?;
        filter()?;
        let root = fs::File::open("/work").map_err(|_| HOST)?;
        files::dir(&root, ".").map_err(|_| HOST)?;
        if proc_field(&status()?, "Seccomp:")? != "2"
            || std::os::unix::net::UnixDatagram::unbound()
                .err()
                .and_then(|e| e.raw_os_error())
                != Some(libc::EPERM)
        {
            return Err(HOST);
        }
    }
    Ok(
        json!({"namespaces":ids,"uid":65534,"root_read_only":root,"disk_bytes":1048576,
        "capabilities":0,"isolated":true,"seccomp":leaf,"external_interfaces":0,"leaf_processes":1}),
    )
}
// No socket, exec, clone, ptrace, unshare, mount, device or general ioctl
// capability. File writes still require a live exact grant and a checked FD.
fn filter() -> Result<()> {
    use libc::*;
    let calls = [
        SYS_read,
        SYS_write,
        SYS_readv,
        SYS_writev,
        SYS_pread64,
        SYS_lseek,
        SYS_close,
        SYS_openat,
        SYS_openat2,
        SYS_fstat,
        SYS_statx,
        SYS_newfstatat,
        SYS_fstatfs,
        SYS_fcntl,
        SYS_getdents64,
        SYS_readlink,
        SYS_readlinkat,
        SYS_fsync,
        SYS_fdatasync,
        SYS_renameat2,
        SYS_unlinkat,
        SYS_mkdirat,
        SYS_fchmod,
        SYS_symlinkat,
        SYS_linkat,
        SYS_getpid,
        SYS_gettid,
        SYS_getuid,
        SYS_geteuid,
        SYS_getgid,
        SYS_getegid,
        SYS_getrandom,
        SYS_exit,
        SYS_exit_group,
        SYS_brk,
        SYS_mmap,
        SYS_munmap,
        SYS_mremap,
        SYS_mprotect,
        SYS_madvise,
        SYS_futex,
        SYS_clock_gettime,
        SYS_clock_nanosleep,
        SYS_nanosleep,
        SYS_rt_sigreturn,
        SYS_rt_sigprocmask,
        SYS_sigaltstack,
        SYS_sched_yield,
        SYS_restart_syscall,
        SYS_getcwd,
    ];
    use seccompiler::{SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompRule};
    let mut rules: std::collections::BTreeMap<_, _> =
        calls.into_iter().map(|n| (n, vec![])).collect();
    let equal = |idx, n| {
        SeccompCondition::new(idx, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, n).map_err(|_| HOST)
    };
    rules.insert(
        SYS_kill,
        vec![
            SeccompRule::new(vec![
                equal(0, u64::from(std::process::id()))?,
                equal(1, libc::SIGKILL as u64)?,
            ])
            .map_err(|_| HOST)?,
        ],
    );
    let bpf: BpfProgram = SeccompFilter::new(
        rules,
        SeccompAction::Errno(libc::EPERM as u32),
        SeccompAction::Allow,
        seccompiler::TargetArch::x86_64,
    )
    .map_err(|_| HOST)?
    .try_into()
    .map_err(|_| HOST)?;
    seccompiler::apply_filter(&bpf).map_err(|_| HOST)
}

fn trusted(path: &str) -> Result<std::path::PathBuf> {
    let p = fs::canonicalize(path).map_err(|_| HOST)?;
    let meta = fs::metadata(&p).map_err(|_| HOST)?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return Err(HOST);
    }
    Ok(p)
}
pub fn launch(role: &str, input: &Value) -> Result<Value> {
    let namespaces = namespaces()?;
    let mut cmd = Command::new(trusted("/usr/bin/bwrap")?);
    cmd.env_clear()
        .current_dir("/")
        .args([
            "--unshare-user",
            "--uid",
            "65534",
            "--gid",
            "65534",
            "--disable-userns",
            "--assert-userns-disabled",
            "--unshare-ipc",
            "--unshare-pid",
            "--unshare-net",
            "--unshare-uts",
            "--unshare-cgroup",
            "--new-session",
            "--die-with-parent",
            "--clearenv",
            "--cap-drop",
            "ALL",
            "--hostname",
            "mock",
            "--proc",
            "/proc",
            "--remount-ro",
            "/proc",
            "--ro-bind",
        ])
        .arg(std::env::current_exe().map_err(|_| HOST)?)
        .arg("/sim");
    for lib in LIBS {
        cmd.arg("--ro-bind").arg(trusted(lib)?).arg(lib);
    }
    cmd.args([
        "--perms",
        "0700",
        "--size",
        "1048576",
        "--tmpfs",
        "/work",
        "--remount-ro",
        "/",
        "--chdir",
        "/work",
        "--",
        "/sim",
        "workspace",
        "_inside",
        role,
    ]);
    cmd.stderr(Stdio::null());
    let output = exchange(cmd, input, Duration::from_secs(15))?;
    let child = output["boundary"]["namespaces"].as_array().ok_or(HOST)?;
    if child.len() != NS.len()
        || namespaces
            .iter()
            .zip(child)
            .any(|(a, b)| Some(*a) == b.as_u64())
    {
        return Err(HOST);
    }
    Ok(output)
}
pub fn child(role: &str, input: &Value) -> Result<Value> {
    let mut cmd = Command::new("/sim");
    cmd.env_clear().args(["workspace", "_inside", role]);
    exchange(cmd, input, Duration::from_secs(6))
}
fn exchange(mut cmd: Command, input: &Value, timeout: Duration) -> Result<Value> {
    let input = serde_json::to_vec(input).map_err(|_| BAD)?;
    if input.len() > MAX {
        return Err(BAD);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| HOST)?;
    let mut stdin = child.stdin.take().ok_or(HOST)?;
    let stdout = child.stdout.take().ok_or(HOST)?;
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || {
        let mut bytes = vec![];
        stdout
            .take(MAX as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let end = Instant::now() + timeout;
    let status = loop {
        if let Some(code) = child.try_wait().map_err(|_| HOST)? {
            break code;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Diagnostic("workspace_wall_limit"));
        }
        thread::sleep(Duration::from_millis(3));
    };
    let sent = writer.join().map_err(|_| HOST)?;
    let data = reader.join().map_err(|_| HOST)?.map_err(|_| HOST)?;
    if !status.success() || sent.is_err() {
        return Err(Diagnostic("workspace_worker_stopped"));
    }
    mock_core::decode(&data, mock_core::Format::Json)
}
pub fn read() -> Result<Value> {
    let mut input = vec![];
    std::io::stdin()
        .take(MAX as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|_| BAD)?;
    mock_core::decode(&input, mock_core::Format::Json)
}
