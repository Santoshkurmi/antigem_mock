//! Fixed, reviewed Linux x86-64 runtime closures. The helper checks mount and
//! namespace setup before imposing an independent file and syscall policy.
//! It then replaces itself with one pinned program. No parent shell is used.
use super::*;
use landlock::{
    ABI, Access, AccessFs, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus,
};
use rustix::process::{Resource, Rlimit};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule,
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};
const NS: [&str; 7] = ["user", "mnt", "pid", "net", "ipc", "uts", "cgroup"];
const LOADER: &str = "/lib64/ld-linux-x86-64.so.2";
const FIXED: &str = "/tool";
const PREAMBLE: &[u8] = b"confined-action/1\n";
const MAX: u64 = 16384;
const PY: &str = "/usr/lib/python3.14";
const BWRAP: &str = "/usr/bin/bwrap";
const BWRAP_SHA: &str = "7c44fa8e7326e62e81ab3f70ff682bfc0eb3b447b39cf9fbb779a31948364762";
const TOOLS: [(&str, &str, &str); 5] = [
    (
        "cat",
        "/usr/bin/cat",
        "2308dc9636749387465a29433a188f436f0a89b095759e4ccd5bdbc04447c3b4",
    ),
    (
        "sha256sum",
        "/usr/bin/sha256sum",
        "13579f02482f131a641e46923c0848400084a5f90f83500b6ec9b31d1197ba89",
    ),
    (
        "bash",
        "/usr/bin/bash",
        "575e03ac834b739349a4484de481abcd06a6f7193cefc795260a32a1943f20a5",
    ),
    (
        "python",
        "/usr/bin/python3.14",
        "d78f9cf7178ecff09963551399855543c297f37ac207e626228bfe43cb26a70c",
    ),
    (
        "node",
        "/usr/bin/node",
        "20003adecf3985e53e4a7c21d94ab671ce9f97ee7bace265171665781e0fc6bf",
    ),
];
fn path(spec: &Launch) -> Result<&'static str> {
    TOOLS
        .iter()
        .find(|(n, _, sha)| spec.runtime == *n && spec.sha256 == *sha)
        .map(|v| v.1)
        .ok_or(UNSUPPORTED)
}
fn dependencies(runtime: &str) -> BTreeSet<String> {
    let mut files = BTreeSet::from([LOADER.to_owned()]);
    let mut libs = vec!["c.so.6", "m.so.6", "gcc_s.so.1", "sqlite3.so.0"];
    if runtime == "bash" {
        libs.extend(["readline.so.8", "ncursesw.so.6"])
    }
    if runtime == "python" {
        libs.push("python3.14.so.1.0");
        files.insert(format!(
            "{PY}/lib-dynload/_json.cpython-314-x86_64-linux-gnu.so"
        ));
        for name in [
            "os",
            "io",
            "_collections_abc",
            "abc",
            "codecs",
            "collections/__init__",
            "copyreg",
            "encodings/__init__",
            "encodings/aliases",
            "encodings/utf_8",
            "enum",
            "functools",
            "importlib/_bootstrap_external",
            "json/__init__",
            "json/decoder",
            "json/encoder",
            "json/scanner",
            "keyword",
            "linecache",
            "operator",
            "re/__init__",
            "re/_casefix",
            "re/_compiler",
            "re/_constants",
            "re/_parser",
            "reprlib",
            "types",
            "zipimport",
        ] {
            files.insert(format!("{PY}/{name}.py"));
        }
    }
    if runtime == "node" || runtime == "sha256sum" {
        libs.extend([
            "z.so.1",
            "crypto.so.3",
            "brotlidec.so.1",
            "brotlienc.so.1",
            "brotlicommon.so.1",
            "zstd.so.1",
        ]);
    }
    if runtime == "node" {
        libs.extend([
            "uv.so.1",
            "ada.so.4",
            "simdjson.so.33",
            "cares.so.2",
            "nghttp2.so.14",
            "ffi.so.8",
            "ssl.so.3",
            "icui18n.so.78",
            "icuuc.so.78",
            "stdc++.so.6",
            "icudata.so.78",
        ]);
    }
    files.extend(libs.into_iter().map(|l| format!("/usr/lib/lib{l}")));
    files
}
fn trusted(path: &str) -> Result<PathBuf> {
    let file = fs::canonicalize(path).map_err(|_| ISOLATION)?;
    let stat = fs::metadata(&file).map_err(|_| ISOLATION)?;
    if !stat.is_file() || stat.uid() != 0 || stat.mode() & 0o022 != 0 || !file.starts_with("/usr") {
        return Err(ISOLATION);
    }
    Ok(file)
}
fn namespaces() -> Result<Vec<u64>> {
    NS.iter()
        .map(|n| {
            fs::metadata(format!("/proc/self/ns/{n}"))
                .map(|m| m.ino())
                .map_err(|_| ISOLATION)
        })
        .collect()
}
fn sha(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|_| ISOLATION)?;
    let mut hasher = Sha256::new();
    let mut block = [0; 32768];
    loop {
        let n = file.read(&mut block).map_err(|_| ISOLATION)?;
        if n == 0 {
            break;
        }
        hasher.update(&block[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
fn check_mounts(files: &BTreeSet<String>) -> Result<()> {
    let info = fs::read_to_string("/proc/self/mountinfo").map_err(|_| ISOLATION)?;
    let mut expected = files.clone();
    expected.extend(["/", "/proc", "/sim", FIXED].into_iter().map(String::from));
    for row in info.lines() {
        let mut fields = row.split_whitespace();
        let dest = fields.nth(4).ok_or(ISOLATION)?;
        if !expected.remove(dest)
            || !fields
                .next()
                .is_some_and(|m| m.split(',').any(|v| v == "ro"))
            || (dest == "/" && !row.contains(" - tmpfs "))
            || (dest == "/proc" && !row.contains(" - proc "))
        {
            return Err(ISOLATION);
        }
    }
    if !expected.is_empty() {
        return Err(ISOLATION);
    }
    Ok(())
}
fn restrict(files: &BTreeSet<String>, node: bool) -> Result<()> {
    let mut rules = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(ABI::V3))
        .map_err(|_| ISOLATION)?
        .create()
        .map_err(|_| ISOLATION)?;
    for file in files.iter().map(String::as_str).chain([FIXED]) {
        let rights = if file == LOADER || file == FIXED {
            AccessFs::ReadFile | AccessFs::Execute
        } else {
            AccessFs::ReadFile.into()
        };
        rules = rules
            .add_rule(PathBeneath::new(
                PathFd::new(file).map_err(|_| ISOLATION)?,
                rights,
            ))
            .map_err(|_| ISOLATION)?;
    }
    if files.iter().any(|v| v.starts_with(PY)) {
        rules = rules
            .add_rule(PathBeneath::new(
                PathFd::new(PY).map_err(|_| ISOLATION)?,
                AccessFs::ReadDir,
            ))
            .map_err(|_| ISOLATION)?;
    }
    let result = rules.restrict_self().map_err(|_| ISOLATION)?;
    if result.ruleset != RulesetStatus::FullyEnforced || !result.no_new_privs {
        return Err(ISOLATION);
    }
    for (resource, n) in [
        (
            Resource::As,
            if node {
                1536 * 1024 * 1024
            } else {
                256 * 1024 * 1024
            },
        ),
        (Resource::Data, 128 * 1024 * 1024),
        (Resource::Cpu, 2),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
        (Resource::Nofile, 48),
        (Resource::Nproc, if node { 32 } else { 0 }),
    ] {
        rustix::process::setrlimit(
            resource,
            Rlimit {
                current: Some(n),
                maximum: Some(n),
            },
        )
        .map_err(|_| ISOLATION)?;
    }
    filter(node)?;
    for forbidden in ["/proc/self/status", "/sim"] {
        if File::open(forbidden).err().and_then(|e| e.raw_os_error()) != Some(libc::EACCES) {
            return Err(ISOLATION);
        }
    }
    if std::os::unix::net::UnixStream::pair()
        .err()
        .and_then(|e| e.raw_os_error())
        != Some(libc::EPERM)
    {
        return Err(ISOLATION);
    }
    Ok(())
}
fn filter(node: bool) -> Result<()> {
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
        SYS_fstat,
        SYS_newfstatat,
        SYS_statx,
        SYS_statfs,
        SYS_fstatfs,
        SYS_fcntl,
        SYS_getdents64,
        SYS_readlink,
        SYS_readlinkat,
        SYS_access,
        SYS_faccessat,
        SYS_faccessat2,
        SYS_getpid,
        SYS_getppid,
        SYS_gettid,
        SYS_getuid,
        SYS_geteuid,
        SYS_getgid,
        SYS_getegid,
        SYS_getgroups,
        SYS_getcwd,
        SYS_getpgrp,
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
        SYS_gettimeofday,
        SYS_clock_nanosleep,
        SYS_nanosleep,
        SYS_rt_sigreturn,
        SYS_rt_sigprocmask,
        SYS_rt_sigaction,
        SYS_sigaltstack,
        SYS_sched_yield,
        SYS_restart_syscall,
        SYS_arch_prctl,
        SYS_set_tid_address,
        SYS_set_robust_list,
        SYS_rseq,
        SYS_uname,
        SYS_prlimit64,
        SYS_getrusage,
        SYS_execve,
        SYS_poll,
        SYS_ppoll,
        SYS_pselect6,
        SYS_sysinfo,
        SYS_sched_getaffinity,
        SYS_dup,
        SYS_dup2,
        SYS_dup3,
        SYS_epoll_create1,
        SYS_epoll_ctl,
        SYS_epoll_pwait,
        SYS_epoll_wait,
        SYS_eventfd2,
        SYS_pipe2,
        SYS_membarrier,
    ];
    let mut rules: BTreeMap<_, _> = calls.into_iter().map(|n| (n, vec![])).collect();
    if node {
        // libuv needs nonblocking pipes. No other ioctl or descriptor.
        rules.insert(
            SYS_ioctl,
            vec![
                SeccompRule::new(vec![
                    SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Le, 1)
                        .map_err(|_| ISOLATION)?,
                    SeccompCondition::new(1, SeccompCmpArgLen::Qword, SeccompCmpOp::Eq, FIONBIO)
                        .map_err(|_| ISOLATION)?,
                ])
                .map_err(|_| ISOLATION)?,
            ],
        );
        // Permit only threads in this address space. Force glibc to use the
        // filterable clone ABI instead of accepting a clone3 pointer.
        let flags = (CLONE_VM
            | CLONE_SIGHAND
            | CLONE_THREAD
            | CLONE_FILES
            | CLONE_FS
            | CLONE_SETTLS
            | CLONE_SYSVSEM
            | CLONE_PARENT_SETTID
            | CLONE_CHILD_CLEARTID) as u64;
        let condition = SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, flags)
            .map_err(|_| ISOLATION)?;
        rules.insert(
            SYS_clone,
            vec![SeccompRule::new(vec![condition]).map_err(|_| ISOLATION)?],
        );
        let disabled: BpfProgram = SeccompFilter::new(
            BTreeMap::from([(SYS_clone3, vec![])]),
            SeccompAction::Allow,
            SeccompAction::Errno(ENOSYS as u32),
            seccompiler::TargetArch::x86_64,
        )
        .map_err(|_| ISOLATION)?
        .try_into()
        .map_err(|_| ISOLATION)?;
        seccompiler::apply_filter(&disabled).map_err(|_| ISOLATION)?;
        rules.insert(SYS_clone3, vec![]);
    }
    let policy: BpfProgram = SeccompFilter::new(
        rules,
        SeccompAction::Errno(EPERM as u32),
        SeccompAction::Allow,
        seccompiler::TargetArch::x86_64,
    )
    .map_err(|_| ISOLATION)?
    .try_into()
    .map_err(|_| ISOLATION)?;
    seccompiler::apply_filter(&policy).map_err(|_| ISOLATION)
}
fn field<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    s.lines()
        .find_map(|l| l.strip_prefix(k)?.split_whitespace().next())
}
pub(super) fn inside() -> Result<()> {
    let state = fs::read_to_string("/proc/self/status").map_err(|_| ISOLATION)?;
    if field(&state, "Uid:") != Some("65534")
        || field(&state, "Gid:") != Some("65534")
        || field(&state, "CapEff:") != Some("0000000000000000")
        || field(&state, "NoNewPrivs:") != Some("1")
        || fs::read_dir("/proc/self/fd")
            .map_err(|_| ISOLATION)?
            .count()
            != 4
        || std::env::vars_os().any(|(k, v)| k != "PWD" || v != "/work")
        || std::env::current_dir().map_err(|_| ISOLATION)? != Path::new("/work")
        || fs::read_to_string("/proc/net/dev")
            .map_err(|_| ISOLATION)?
            .lines()
            .skip(2)
            .any(|l| !l.trim().starts_with("lo:"))
    {
        return Err(ISOLATION);
    }
    let mut pipe = File::from(rustix::io::dup(std::io::stdin()).map_err(|_| ISOLATION)?);
    let mut size = [0; 4];
    pipe.read_exact(&mut size).map_err(|_| ISOLATION)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > 32768 {
        return Err(LIMIT);
    }
    let mut buf = vec![0; size];
    pipe.read_exact(&mut buf).map_err(|_| ISOLATION)?;
    drop(pipe);
    let (parent, launch): (Vec<u64>, Launch) = parse(&buf, Format::Json)?;
    if parent.len() != NS.len() || namespaces()?.iter().zip(parent).any(|(a, b)| *a == b) {
        return Err(ISOLATION);
    }
    path(&launch)?;
    let files = dependencies(&launch.runtime);
    check_mounts(&files)?;
    if sha(Path::new(FIXED))? != launch.sha256 {
        return Err(ISOLATION);
    }
    let mut cmd = Command::new(FIXED);
    cmd.env_clear();
    match launch.runtime.as_str() {
        "bash" => {
            cmd.args([
                "--noprofile",
                "--norc",
                "-r",
                "-c",
                &launch.source,
                "action",
            ]);
        }
        "python" => {
            cmd.args(["-I", "-B", "-S", "-c", &launch.source]);
        }
        "node" => {
            cmd.args([
                "--jitless",
                "--no-addons",
                "--max-old-space-size=32",
                "--max-semi-space-size=2",
                "--v8-pool-size=1",
                "--single-threaded",
                "-e",
                &launch.source,
                "--",
            ]);
        }
        "cat" | "sha256sum" if launch.source.is_empty() && launch.arguments.is_empty() => {}
        _ => return Err(UNSUPPORTED),
    }
    cmd.args(&launch.arguments);
    restrict(&files, launch.runtime == "node")?;
    std::io::stdout()
        .write_all(PREAMBLE)
        .map_err(|_| ISOLATION)?;
    std::io::stdout().flush().map_err(|_| ISOLATION)?;
    let _ = cmd.exec();
    Err(ISOLATION)
}
fn command(launch: &Launch) -> Result<Command> {
    let tool = trusted(path(launch)?)?;
    let wrapper = trusted(BWRAP)?;
    if sha(&wrapper)? != BWRAP_SHA {
        return Err(ISOLATION);
    }
    let mut cmd = Command::new(wrapper);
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
            "--unshare-pid",
            "--unshare-net",
            "--unshare-uts",
            "--unshare-cgroup",
            "--unshare-ipc",
            "--new-session",
            "--die-with-parent",
            "--clearenv",
            "--cap-drop",
            "ALL",
            "--hostname",
            "action",
            "--proc",
            "/proc",
            "--remount-ro",
            "/proc",
            "--ro-bind",
        ])
        .arg(std::env::current_exe().map_err(|_| ISOLATION)?)
        .arg("/sim")
        .arg("--ro-bind")
        .arg(tool)
        .arg(FIXED);
    for name in dependencies(&launch.runtime) {
        cmd.arg("--ro-bind").arg(trusted(&name)?).arg(name);
    }
    cmd.args([
        "--dir",
        "/work",
        "--remount-ro",
        "/",
        "--chdir",
        "/work",
        "--",
        "/sim",
        "__action_worker",
    ]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Ok(cmd)
}
static ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Release);
    }
}
pub(super) fn run(
    launch: Launch,
    body: Vec<u8>,
    stop: &AtomicBool,
    until: Instant,
) -> Result<(i32, Vec<u8>)> {
    if stop.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    let header = json!([namespaces()?, launch]).to_string().into_bytes();
    if header.len() > 32768 || body.len() > 8192 {
        return Err(LIMIT);
    }
    let packet = [
        &(header.len() as u32).to_be_bytes()[..],
        &header,
        &body,
        b"\n",
    ]
    .concat();
    ACTIVE
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < 4).then_some(n + 1)
        })
        .map_err(|_| LIMIT)?;
    let _permit = Slot;
    let mut cmd = command(&launch)?;
    if stop.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    if Instant::now() >= until {
        return Err(TIMEOUT);
    }
    let mut child = cmd.spawn().map_err(|_| ISOLATION)?;
    let mut stdin = child.stdin.take().ok_or(IO)?;
    let stdout = child.stdout.take().ok_or(IO)?;
    thread::scope(|scope| {
        let sender = scope.spawn(move || stdin.write_all(&packet));
        let receiver = scope.spawn(move || {
            let mut out = vec![];
            stdout
                .take(MAX + PREAMBLE.len() as u64 + 1)
                .read_to_end(&mut out)
                .map(|_| out)
        });
        let status = loop {
            let retry = child.try_wait().map_err(|_| IO);
            let reason = if stop.load(Ordering::Acquire) {
                CANCEL
            } else if Instant::now() >= until {
                TIMEOUT
            } else {
                match retry {
                    Ok(Some(status)) => break Ok(status),
                    Ok(None) => {
                        thread::sleep(Duration::from_millis(3));
                        continue;
                    }
                    Err(e) => e,
                }
            };
            let _ = child.kill();
            let _ = child.wait();
            break Err(reason);
        };
        let status = status?;
        sender.join().map_err(|_| IO)?.map_err(|_| ISOLATION)?;
        let out = receiver.join().map_err(|_| IO)?.map_err(|_| IO)?;
        let raw = out.strip_prefix(PREAMBLE).ok_or(ISOLATION)?;
        if raw.len() as u64 > MAX {
            return Err(LIMIT);
        }
        Ok((status.code().ok_or(IO)?, raw.to_vec()))
    })
}

pub(super) fn supported(runtime: &str, digest: &str) -> bool {
    // Report only pins this host could load. Check the in-jail executable
    // bytes and the wrapper again on every actual invocation.
    static FOUND: [std::sync::OnceLock<bool>; TOOLS.len()] =
        [const { std::sync::OnceLock::new() }; TOOLS.len()];
    TOOLS.iter().enumerate().any(|(i, (name, path, pin))| {
        runtime == *name
            && digest == *pin
            && *FOUND[i].get_or_init(|| {
                trusted(path).and_then(|p| sha(&p)).is_ok_and(|v| v == *pin)
                    && trusted(BWRAP)
                        .and_then(|p| sha(&p))
                        .is_ok_and(|v| v == BWRAP_SHA)
                    && dependencies(runtime).iter().all(|l| trusted(l).is_ok())
            })
    })
}
