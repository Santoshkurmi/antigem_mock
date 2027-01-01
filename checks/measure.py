"""Linux measurements for the separate load and soak gates. No process arguments or payloads."""
import asyncio
import hashlib
import math
import os
from pathlib import Path
import platform
import re
import shutil
from subprocess import TimeoutExpired
import time


def digest(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def elapsed(start):
    return (time.monotonic() - start) * 1000


def distribution(values):
    items = sorted(values)
    if not items:
        return {"n": 0}
    return {"n": len(items), **{
        name: round(items[math.ceil(len(items) * p / 100) - 1], 3)
        for name, p in [("p50", 50), ("p95", 95), ("p99", 99), ("max", 100)]}}


def environment(target):
    devices = Path("/proc/self/net/dev").read_text().splitlines()[2:]
    assert __debug__ and {line.split(":")[0].strip() for line in devices} == {"lo"}, "loopback required"
    assert not any(key.lower().endswith("_proxy") for key in os.environ)
    cpu = re.search(r"model name\s*: (.*)", Path("/proc/cpuinfo").read_text())[1]
    ram = int(re.search(r"MemTotal:\s*(\d+)", Path("/proc/meminfo").read_text())[1]) // 1024
    free = shutil.disk_usage(os.environ["TMPDIR"]).free >> 20
    # Hosted verification pins one four-vCPU machine before building. It must
    # stay identical across both passes. Numeric limits stay in the manifest.
    hosted = os.environ.get("ANTIGEM_CI_CPU")
    if hosted:
        assert hosted == cpu and cpu.startswith(("AMD EPYC ", "Intel(R) Xeon(R) ", "INTEL(R) XEON(R) "))
        target = dict(target, cpu=hosted, cpus=4)
    assert platform.machine() == target["machine"] and target["cpu"] in cpu
    assert os.cpu_count() == target["cpus"] and ram >= target["min_ram_mib"]
    assert free >= target["min_free_mib"], "insufficient free space for declared workload"
    return dict(machine=platform.machine(), kernel=platform.release(), cpu=cpu, cpus=os.cpu_count(),
                python=platform.python_version(), ram_mib=ram, free_mib=free)


def disk(root):
    total = 0
    for f in Path(root).rglob("*"):
        try:
            if f.is_file() and not f.is_symlink():
                total += f.stat().st_size
        except FileNotFoundError:
            pass  # Journal rotation can remove a file during a sample.
    return total


class DescriptorDenied(PermissionError):
    """An asynchronous sampler must confirm teardown on the event loop."""


def handle_count(proc):
    """Linux can deny /proc/PID/fd during teardown before poll observes exit."""
    try:
        return len(os.listdir(Path("/proc") / str(proc.pid) / "fd"))
    except PermissionError as error:
        if isinstance(proc, asyncio.subprocess.Process):
            raise DescriptorDenied("descriptor access denied") from error
        try:
            proc.wait(timeout=.25)
        except TimeoutExpired:
            pass
        else:
            raise ProcessLookupError("child exited while sampling descriptors") from error
        raise


def snapshot(proc, directory):
    root = Path("/proc") / str(proc.pid)
    status = (root / "status").read_text()
    if "VmHWM:" not in status:
        raise ProcessLookupError("no active address space")
    stat = (root / "stat").read_text().rsplit(")", 1)[1].split()
    cpu = (int(stat[11]) + int(stat[12])) / os.sysconf("SC_CLK_TCK")
    return dict(rss_kib=int(re.search(r"VmRSS:\s*(\d+)", status)[1]),
                peak_kib=int(re.search(r"VmHWM:\s*(\d+)", status)[1]),
                handles=handle_count(proc), cpu_s=cpu, disk_bytes=disk(directory))


async def sample_child(proc, directory):
    try:
        return snapshot(proc, directory)
    except DescriptorDenied as error:
        try:
            await asyncio.wait_for(proc.wait(), .25)
        except TimeoutError:
            raise error from None
        # A confirmed exit has no sample. Never synthesize a zero count.
        return None
    except (FileNotFoundError, ProcessLookupError):
        if not isinstance(proc, asyncio.subprocess.Process):
            raise
        await asyncio.wait_for(proc.wait(), .5)
        return None


def peak(samples):
    return {k: max(row[k] for row in samples) for k in samples[0]}
