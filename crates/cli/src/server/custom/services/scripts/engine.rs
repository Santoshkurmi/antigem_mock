//! A fresh child process for every compile or evaluation. No loader, std or
//! OS objects are installed in the JS context. Confinement precedes input.
use super::*;
use rquickjs::{Context, Function, Runtime, context::intrinsic};
use rustix::process::{Resource, Rlimit};
use seccompiler::{BpfProgram, SeccompAction, SeccompFilter};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::atomic::AtomicUsize,
    thread,
    time::{Duration, Instant},
};

const WIRE_LIMIT: u64 = 65536;
const RESULT_LIMIT: u64 = 16384;

fn confine() -> Result<()> {
    use libc::*;eprintln!("environment {} open {:?}", std::env::vars_os().count(), std::fs::read_dir("/proc/self/fd").unwrap().map(|n|n.unwrap().file_name()).collect::<Vec<_>>());
    if std::env::vars_os().next().is_some()
        || std::fs::read_dir("/proc/self/fd")
            .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?
            .count()
            > 4
    {
        eprintln!("isolation at {}",line!());return Err(ISOLATION);
    }
    for (resource, n) in [
        (Resource::As, 268435456),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
        (Resource::Cpu, 1),
        (Resource::Nofile, 3),
        (Resource::Nproc, 0),
    ] {
        rustix::process::setrlimit(
            resource,
            Rlimit {
                current: Some(n),
                maximum: Some(n),
            },
        )
        .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    }
    let calls = [
        SYS_read,
        SYS_write,
        SYS_readv,
        SYS_writev,
        SYS_close,
        SYS_exit,
        SYS_exit_group,
        SYS_futex,
        SYS_sched_yield,
        SYS_clock_gettime,
        SYS_getrandom,
        SYS_mmap,
        SYS_mremap,
        SYS_munmap,
        SYS_mprotect,
        SYS_madvise,
        SYS_brk,
        SYS_rt_sigreturn,
        SYS_rt_sigprocmask,
        SYS_sigaltstack,
        SYS_restart_syscall,
        SYS_gettid,
        SYS_getpid,
    ];
    let rules = calls.into_iter().map(|n| (n, vec![])).collect();
    let filter: BpfProgram = SeccompFilter::new(
        rules,
        SeccompAction::Errno(EPERM as u32),
        SeccompAction::Allow,
        seccompiler::TargetArch::x86_64,
    )
    .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?
    .try_into()
    .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    seccompiler::apply_filter(&filter).map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    if std::fs::File::open("/dev/null")
        .err()
        .and_then(|e| e.raw_os_error())
        != Some(EPERM)
        || std::os::unix::net::UnixStream::pair()
            .err()
            .and_then(|e| e.raw_os_error())
            != Some(EPERM)
    {
        eprintln!("isolation at {}",line!());return Err(ISOLATION);
    }
    Ok(())
}
fn evaluate(input: &str) -> Result<String> {
    let rt = Runtime::new().map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    rt.set_memory_limit(8 * 1024 * 1024);
    rt.set_max_stack_size(256 * 1024);
    let start = Instant::now();
    let count = Arc::new(AtomicUsize::new(0));
    let ticks = count.clone();
    rt.set_interrupt_handler(Some(Box::new(move || {
        ticks.fetch_add(1, Ordering::Relaxed) >= 80 || start.elapsed() > Duration::from_millis(120)
    })));
    // This engine needs its promise classes initialized for correct context
    // teardown. The bridge masks the global and we never run pending jobs.
    let context = Context::custom::<(
        intrinsic::Eval,
        intrinsic::RegExp,
        intrinsic::Json,
        intrinsic::MapSet,
        intrinsic::Promise,
    )>(&rt)
    .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    let answer = context.with(|ctx| {
        let entry: Function = ctx
            .eval(include_str!("runtime.js"))
            .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
        entry.call::<_, String>((input,)).map_err(|_| FAILED)
    });
    if count.load(Ordering::Relaxed) > 80 || start.elapsed() > Duration::from_millis(120) {
        return Err(BUDGET);
    }
    if rt.is_job_pending() {
        return Err(ACCESS);
    }
    let value = answer?;
    if value.len() as u64 > RESULT_LIMIT {
        return Err(BUDGET);
    }
    Ok(value)
}
pub(super) fn worker() -> Result<()> {
    confine()?;
    let mut input = String::new();
    std::io::stdin()
        .take(WIRE_LIMIT + 1)
        .read_to_string(&mut input)
        .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    if input.len() as u64 > WIRE_LIMIT {
        return Err(BUDGET);
    }
    let wire = match evaluate(&input) {
        Ok(s) => s,
        Err(e) => json!({"failure":e.0}).to_string(),
    };
    std::io::stdout()
        .write_all(wire.as_bytes())
        .map_err(|_| ISOLATION)
}
struct Permit;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
impl Permit {
    fn acquire() -> Result<Self> {
        ACTIVE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < 4).then_some(n + 1)
            })
            .map_err(|_| BUDGET)?;
        Ok(Self)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}
pub(super) fn run(packet: &Value, cancel: &AtomicBool) -> Result<Value> {
    let input = packet.to_string();
    if input.len() as u64 > WIRE_LIMIT {
        return Err(BUDGET);
    }
    if cancel.load(Ordering::Acquire) {
        return Err(CANCEL);
    }
    let _permit = Permit::acquire()?;
    let mut process = Command::new("/proc/self/exe")
        .arg("__script_worker")
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|_| {eprintln!("isolation at {}",line!()); ISOLATION})?;
    let mut stdin = process.stdin.take().ok_or(ISOLATION)?;
    let stdout = process.stdout.take().ok_or(ISOLATION)?;
    let (result, output) = thread::scope(|t| {
        let sender = t.spawn(move || stdin.write_all(input.as_bytes()));
        let receiver = t.spawn(move || {
            let mut bytes = vec![];
            stdout
                .take(RESULT_LIMIT + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes)
        });
        let deadline = Instant::now() + Duration::from_millis(700);
        let result = loop {
            if cancel.load(Ordering::Acquire) || Instant::now() > deadline {
                let _ = process.kill();
                let _ = process.wait();
                break Err(if cancel.load(Ordering::Acquire) {
                    CANCEL
                } else {
                    BUDGET
                });
            }
            match process.try_wait() {
                Ok(Some(code)) => {
                    break if code.success() {
                        Ok(())
                    } else {
                        Err(ISOLATION)
                    };
                }
                Ok(None) => thread::sleep(Duration::from_millis(1)),
                Err(_) => {
                    let _ = process.kill();
                    let _ = process.wait();
                    break Err(ISOLATION);
                }
            }
        };
        let sent = sender.join().ok().and_then(|v| v.ok()).ok_or(ISOLATION);
        let output = receiver.join().ok().and_then(|v| v.ok()).ok_or(ISOLATION);
        (result.and(sent), output)
    });
    result?;
    let bytes = output?;
    if bytes.len() as u64 > RESULT_LIMIT {
        return Err(BUDGET);
    }
    let value = mock_core::decode(&bytes, Format::Json).map_err(|_| FAILED)?;
    match value.get("failure").and_then(Value::as_str) {
        Some("script_budget") => Err(BUDGET),
        Some("script_isolation") => Err(ISOLATION),
        Some(_) => Err(FAILED),
        None if value.is_object() => Ok(value),
        _ => Err(FAILED),
    }
}
