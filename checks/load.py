"""Bounded synthetic arrivals. Use checks/load.sh for qualification or --smoke inside offline.sh."""
import asyncio
from collections import Counter
from contextlib import suppress
import json
import os
from pathlib import Path
import resource
import signal
import statistics
import subprocess
import sys
import tempfile
from time import monotonic, process_time
from types import SimpleNamespace

from load_client import ANSWER, authority, fetch, observe
from measure import digest, distribution, elapsed, environment, peak, snapshot
from server import Server, call

MANIFEST = Path("checks/load.json")
PLAN = json.loads(MANIFEST.read_text())
LIMIT = PLAN["limits"]
EXE = Path(sys.argv[1]).resolve()
MODE = sys.argv[2]
QUALIFY = MODE == "--measure"


def record(**fields):
    print(json.dumps(fields, sort_keys=True, separators=(",", ":")), flush=True)


def owner(s, op):
    return call(s.control, "/control/v1/" + op, s.owner)


def verify(result, profile, timed):
    expected = profile["count"]
    assert result["offered"] == expected == result["dropped"] + result["accepted"]
    assert result["dropped"] == profile.get("drop", 0)
    assert result["cancelled"] == profile.get("cancel", 0)
    assert result["completed"] + result["cancelled"] == result["accepted"] == result["connections"]
    assert result["pending"] == 0 and result["max_active"] <= profile["width"]
    assert result["max_outstanding"] <= profile["width"] + profile.get("queue", 0)
    assert result["timeouts"] == 0
    if profile["id"] == "noisy":
        assert result["tenant_completed"] == {"quiet": 12, "noisy": 36}
        assert result["max_active"] == 40 and result["max_outstanding"] == 48
    if profile["id"] == "threads":
        assert set(result["tenant_completed"].values()) == {10} and len(result["tenant_completed"]) == 8
    if profile["id"] == "mixed":
        assert result["protocols"] == {"chat": 32, "messages": 16, "responses": 16, "gemini": 16}
    if not timed:
        return
    assert result["rps"] >= profile["min_rps"], profile["id"]
    for field in ("duration", "content", "lag", "queue", "gap", "quiet"):
        data = result[field + "_ms"]
        if data["n"]:
            assert data["p99"] <= LIMIT[field + "_p99_ms"], (field, data)
    assert result["start_ms"] <= LIMIT["start_ms"]
    assert result["drain_ms"] <= LIMIT["drain_ms"]
    assert result["cpu_cores"] <= LIMIT["cpu_cores"]
    high = result["peak"]
    assert high["peak_kib"] <= LIMIT["rss_kib"] and high["handles"] <= LIMIT["handles"]
    assert high["disk_bytes"] <= LIMIT["disk_bytes"]
    for field, bound in [("rss_kib", "settled_growth_kib"), ("handles", "settled_extra_handles")]:
        assert result["settled"][field] - result["idle"][field] <= LIMIT[bound]


async def arrivals(s, plan, keys):
    """Generate open arrivals independently of replies or use serial per-actor workers."""
    name, kind = plan["id"], plan["kind"]
    width, count = plan["width"], plan["count"]
    mix = plan.get("mix", ["chat"])
    capacity = width + plan.get("queue", 0)
    gate = asyncio.Semaphore(width)
    results, missed, lag = [], [], []
    outstanding = active = busy = high = 0
    started = monotonic()

    async def run(index, due, enqueued, history):
        nonlocal outstanding, active, busy
        async with gate:
            active += 1
            busy = max(busy, active)
            actor = index % len(keys)
            if name == "noisy":
                actor = int(index % 4 == 3)
            tenant = ("noisy", "quiet")[actor] if name == "noisy" else str(actor)
            begin = monotonic()
            delay = PLAN["slow_read_ms"] / 1000 if name == "slow" else 0
            try:
                async with asyncio.timeout(LIMIT["timeout_ms"] / 1000):
                    value = await fetch(s, name, mix[index % len(mix)], keys[actor], history, delay)
                value.update(tenant=tenant, queue_ms=1000 * (begin - enqueued),
                             end_to_end_ms=elapsed(due), ordinal=index)
                results.append(value)
                if name == "threads":
                    history.extend([{"role": "user", "content": "Hello"},
                                    {"role": "assistant", "content": ANSWER}])
            finally:
                active -= 1
                outstanding -= 1

    async def serial(actor):
        nonlocal outstanding, high
        history = []
        for i in range(actor, count, width):
            due = monotonic()
            outstanding += 1
            high = max(high, outstanding)
            await run(i, due, due, history)

    async with asyncio.TaskGroup() as group:
        if kind == "closed":
            for i in range(width):
                group.create_task(serial(i))
        else:
            due = started
            for i in range(count):
                if kind != "burst" and i:
                    rate = plan["hz"] + (i - 1) // plan.get("step_every", count) * plan.get("step_hz", 0)
                    due += 1 / rate
                    await asyncio.sleep(max(0, due - monotonic()))
                now = monotonic()
                lag.append(1000 * (now - due))
                if outstanding >= capacity:
                    missed.append(i)
                    continue
                outstanding += 1
                high = max(high, outstanding)
                group.create_task(run(i, due, now, []))
    duration = elapsed(started)
    completed = [r for r in results if not r["cancelled"]]
    return dict(offered=count, accepted=len(results), dropped=len(missed), missed=missed,
                completed=len(completed), cancelled=len(results) - len(completed),
                max_active=busy, max_outstanding=high, pending=outstanding,
                connections=len(results), measured_ms=duration, rps=len(completed) * 1000 / duration,
                lag_ms=distribution(lag),
                gap_ms=distribution([x for row in results for x in row.get("gaps_ms", [])]),
                quiet_ms=distribution([r["end_to_end_ms"] for r in results if r["tenant"] == "quiet"]),
                tenant_completed=dict(Counter(r["tenant"] for r in completed)),
                protocols=dict(Counter(r["protocol"] for r in results)),
                **{key: distribution([r[key] for r in results]) for key in
                   ("connected_ms", "byte_ms", "content_ms", "duration_ms", "queue_ms", "end_to_end_ms")})


async def drain(s):
    start = monotonic()
    async with asyncio.timeout(LIMIT["drain_ms"] / 1000):
        while owner(s, "workspace")["active"]:
            await asyncio.sleep(.02)
    return elapsed(start)


async def sample(proc, path, samples):
    while True:
        await asyncio.sleep(PLAN["sample_ms"] / 1000)
        if proc.returncode is not None:
            return
        try:
            samples.append(snapshot(proc, path))
        except (FileNotFoundError, ProcessLookupError):
            if isinstance(proc, asyncio.subprocess.Process):
                await asyncio.wait_for(proc.wait(), .5)
                return
            raise


async def stop(task):
    task.cancel()
    with suppress(asyncio.CancelledError):
        await task


async def start_browser(s, amount):
    process = await asyncio.create_subprocess_exec(
        "node", "studio/load.mjs", s.control, str(s.path), str(amount),
        stdout=asyncio.subprocess.PIPE, stdin=asyncio.subprocess.PIPE)
    try:
        assert await asyncio.wait_for(process.stdout.readline(), 20) == b"ready\n"
        return process
    except BaseException:
        await terminate(process)
        raise


async def terminate(proc):
    if proc and proc.returncode is None:
        with suppress(ProcessLookupError):
            proc.terminate()
        try:
            await asyncio.wait_for(proc.wait(), 3)
        except TimeoutError:
            proc.kill()
            await proc.wait()


async def finish_browser(process):
    out, _ = await asyncio.wait_for(process.communicate(b"done\n"), 20)
    assert process.returncode == 0
    result = json.loads(out)
    if QUALIFY:
        assert result["visible_ms"] <= LIMIT["studio_visible_ms"]
        assert result["heap_bytes"] <= LIMIT["studio_js_heap_bytes"]
        assert result["tasks_ms"] <= LIMIT["studio_render_ms"]
    return result


async def profile(s, spec, mode, start_ms):
    name = spec["id"]
    actors = {"noisy": 2, "threads": spec["width"]}.get(name, 1)
    keys = [s.keys["test"]] + [s.issue(ttl_seconds=600)["test"] for _ in range(actors - 1)]
    # Reuse the overloaded server and its default key for the recovery probe.
    idle = snapshot(s.proc, s.temp.name)
    seen = owner(s, "requests")
    prior = len(seen["records"]) + seen["evicted"]
    warm = monotonic()
    for _ in range(PLAN["warmup"]):
        await fetch(s, name if name in ("tools", "scripts") else "steady", "chat", keys[0], [])
    warm_ms = elapsed(warm)
    await drain(s)
    listener = browser = None
    pages, samples = [], []
    ready = asyncio.Event()
    try:
        if mode == "observer" and name == "studio":
            browser = await start_browser(s, spec["count"] + PLAN["warmup"])
        elif mode == "observer":
            listener = asyncio.create_task(observe(s, ready, pages))
            await asyncio.wait_for(ready.wait(), 3)
        first = owner(s, "metrics")
        samples.append(snapshot(s.proc, s.temp.name))
        sampler = asyncio.create_task(sample(s.proc, s.temp.name, samples))
        try:
            cpu = process_time()
            result = await arrivals(s, spec, keys)
            result["client_cpu_s"] = process_time() - cpu
            samples.append(snapshot(s.proc, s.temp.name))
            result["drain_ms"] = await drain(s)
        finally:
            await stop(sampler)
        # The request counter also includes drain polling and any active browser control calls.
        last = owner(s, "metrics")
        result.update(server_requests_including_controls=last["requests"] - first["requests"],
                      http_bytes=last["data_http_bytes_written"] - first["data_http_bytes_written"],
                      timeouts=last["connection_timeouts"] - first["connection_timeouts"])
        assert result["http_bytes"] > 0
        if browser:
            result["browser"] = await finish_browser(browser)
        if listener:
            limit = prior + PLAN["warmup"] + result["accepted"]
            async with asyncio.timeout(3):
                while pages[-1][0] != limit:
                    if listener.done():
                        await listener
                        raise AssertionError("short observation")
                    await asyncio.sleep(.02)
            result["feed"] = dict(pages=len(pages), gaps=sum(g for _, g in pages), through=limit)
    finally:
        if listener:
            await stop(listener)
        await terminate(browser)
    cool = monotonic()
    await asyncio.sleep(PLAN["cooldown_ms"] / 1000)
    result["cooldown_ms"] = elapsed(cool)
    view = owner(s, "requests")
    rows = view["records"]
    assert len(rows) <= 64 and len(rows) + view["evicted"] == prior + PLAN["warmup"] + result["accepted"]
    recent = rows[-result["accepted"]:]
    if name == "abort":
        assert all(r["delivery"] == "canceled" for r in recent), [r.get("delivery") for r in recent]
    elif name != "mixed":
        assert all(r["delivery"] == "completed" for r in recent)
    if name == "noisy":
        assert sorted(Counter(r["key_id"] for r in recent).values()) == [12, 36]
    settled = snapshot(s.proc, s.temp.name)
    used = samples[-1]["cpu_s"] - samples[0]["cpu_s"]
    result.update(id=name, mode=mode, warmup_ms=warm_ms, warmup=PLAN["warmup"], start_ms=start_ms,
                  samples=len(samples), idle=idle, peak=peak([idle, *samples, settled]), settled=settled, server_cpu_s=used,
                  cpu_cores=max(0, used - 1 / os.sysconf("SC_CLK_TCK")) * 1000 / result["measured_ms"],
                  normalize_us=distribution([r["normalize_us"] for r in recent if "normalize_us" in r]),
                  server_time_ms=distribution([r["elapsed_ms"] for r in recent if "elapsed_ms" in r]))
    return result
async def service(specs, mode, rep):
    fixture = {"tools": "tools", "scripts": "templates"}.get(specs[0]["id"], "preview")
    file = Path(f"examples/{fixture}.yaml").resolve()
    start = monotonic()
    results = []
    with Server(str(EXE), "--require-key", "--scenario", str(file), "--credentials", "local.json") as s:
        start_ms = elapsed(start)
        authority(s.data)
        authority(s.control)
        for spec in specs:
            async with asyncio.timeout(80):
                result = await profile(s, spec, mode, start_ms)
                result["fixture"] = digest(file)
                results.append((result, spec))
        stopped = monotonic()
        s.shutdown()
        stop_ms = elapsed(stopped)
        assert stop_ms <= LIMIT["stop_ms"] and not list(Path(s.temp.name).iterdir())
    for row, plan in results:
        record(rep=rep, stop_ms=stop_ms, **row)
        verify(row, plan, QUALIFY)
    return [row for row, _ in results]


async def control():
    for url in ["http://localhost:80", "https://127.0.0.1:80", "http://127.0.0.1:80/"]:
        try:
            authority(url)
        except AssertionError:
            continue
        raise AssertionError("external target override")
    with Server(str(EXE), "--require-key", "--scenario", str(Path("examples/slow-stream.yaml").resolve())) as s:
        call(s.control, "/control/v1/metrics", s.test, expected=401)
        # A client vanishes before reading the first event. The process must drain
        # even while another connection has only sent part of the request.
        pending = asyncio.create_task(fetch(s, "steady", "chat", s.keys["test"], []))
        try:
            async with asyncio.timeout(3):
                while not owner(s, "workspace")["active"]:
                    await asyncio.sleep(.01)
            await stop(pending)
            await drain(s)
            _, writer = await asyncio.open_connection("127.0.0.1", authority(s.data))
            writer.write(b"POST / HTTP/1.1\r\n")
            await writer.drain()
            async with asyncio.timeout(3):
                while not owner(s, "workspace")["active"]:
                    await asyncio.sleep(.01)
            stop_at = monotonic()
            s.shutdown()
            assert elapsed(stop_at) < LIMIT["stop_ms"]
            writer.close()
            with suppress(ConnectionError):
                await writer.wait_closed()
        finally:
            await stop(pending)


def replay(mode, rep):
    minimal = EXE.with_name("antigem-mock-minimal")
    spec = PLAN["replay"]
    samples, rss = [], []
    output = Path("fixtures/expected.jsonl").read_bytes()
    cpu = resource.getrusage(resource.RUSAGE_CHILDREN)
    for i in range(PLAN["warmup"] + spec["count"]):
        start = monotonic()
        cmd = [minimal, "replay", spec["fixture"]]
        if mode == "observer":
            cmd.append("--metrics")
        r = subprocess.run(cmd, check=True, capture_output=True, timeout=5)
        duration = elapsed(start)
        assert r.stdout == output
        if mode == "observer":
            rss.append(json.loads(r.stderr)["peak_rss_kib"])
        else:
            assert not r.stderr
        if i >= PLAN["warmup"]:
            samples.append(duration)
    done = resource.getrusage(resource.RUSAGE_CHILDREN)
    result = dict(id="minimal", mode=mode, sha256=digest(minimal), fixture=digest(spec["fixture"]),
                  measured_ms=sum(samples), duration_ms=distribution(samples), warmup=PLAN["warmup"],
                  completed=len(samples), peak_kib=max(rss, default=None),
                  cpu_with_warmup_s=done.ru_utime + done.ru_stime - cpu.ru_utime - cpu.ru_stime)
    record(rep=rep, **result)
    if QUALIFY:
        assert max(samples) <= LIMIT["replay_ms"] and max(rss, default=0) <= 65536
    return result


async def driver(mode, rep):
    spec = PLAN["driver"]
    with tempfile.TemporaryDirectory() as directory:
        file = Path(directory) / "observer"
        cmd = [str(EXE), "run", spec["fixture"], "--until", str(spec["count"]),
               "--journal", str(Path(directory) / "driver.db")]
        if mode == "observer":
            cmd.extend(["--observe", str(file)])
        started = monotonic()
        proc = await asyncio.create_subprocess_exec(*cmd, stdout=asyncio.subprocess.PIPE,
                                                    stderr=asyncio.subprocess.PIPE)
        pages, samples = [], []
        sampler = asyncio.create_task(sample(proc, directory, samples))
        listener = None
        try:
            async with asyncio.timeout(120):
                if mode == "observer":
                    info = json.loads(await proc.stderr.readline())
                    access = json.loads(file.read_text())
                    assert access["control"] == info["observer"]
                    target = SimpleNamespace(control=access["control"], keys={"owner": access["viewer"]})
                    ready = asyncio.Event()
                    listener = asyncio.create_task(observe(target, ready, pages))
                    await asyncio.wait_for(ready.wait(), 5)
                    async with asyncio.timeout(60):
                        while pages[-1][0] < spec["count"]:
                            if listener.done():
                                await listener
                                raise AssertionError("driver feed ended before the requested total")
                            await asyncio.sleep(.02)
                    await stop(listener)
                    listener = None
                out, err = await proc.communicate()
                assert not err and proc.returncode == 0 and not file.exists()
                duration = elapsed(started)
        finally:
            if listener:
                await stop(listener)
            await stop(sampler)
            await terminate(proc)
        report = json.loads(out)
        assert report["completed"] == spec["count"] and report["stop"] == "paused"
        assert report["counts"]["hits"] == {"short-turn": 999, "report": 1}
        assert report["external_calls"] == 0 and report["seed"] == PLAN["seed"]
        result = dict(id="driver", mode=mode, measured_ms=duration, completed=report["completed"],
                      seed=report["seed"], fixture=digest(spec["fixture"]), digest=report["digest"],
                      peak=peak(samples), pages=len(pages), samples=len(samples),
                      rps=1000 * report["completed"] / duration)
        record(rep=rep, **result)
        if QUALIFY:
            assert duration <= LIMIT["driver_ms"] and result["rps"] >= LIMIT["driver_turns_per_second"]
            assert result["peak"]["peak_kib"] <= LIMIT["rss_kib"]
            assert result["peak"]["disk_bytes"] <= LIMIT["disk_bytes"]
            assert result["peak"]["handles"] <= LIMIT["handles"]
        return result


async def main():
    assert MODE in ("--smoke", "--measure", "--audit")
    assert PLAN["schema"] == "antigem.load/v1"
    if MODE != "--smoke":
        record(host=environment(PLAN["target"]), plan=digest(MANIFEST), mode=MODE, binary=digest(EXE))
    task = asyncio.current_task()
    for sig in [signal.SIGINT, signal.SIGTERM]:
        asyncio.get_running_loop().add_signal_handler(sig, task.cancel)
    await control()
    profiles = {spec["id"]: spec for spec in PLAN["profiles"]}
    schedule = list(profiles) if MODE != "--smoke" else ["burst", "noisy", "abort"]
    repeats = PLAN["repetitions"] if QUALIFY else PLAN["audit_repetitions"]
    results = []
    for rep in range(1, repeats + 1):
        # Alternate order so that the attached observer doesn't always get the warm cache.
        modes = PLAN["passes"] if rep % 2 else list(reversed(PLAN["passes"]))
        for mode in modes:
            if MODE != "--smoke":
                results.append(replay(mode, rep))
                results.append(await driver(mode, rep))
            for key in schedule:
                if key == "recovery":
                    continue
                specs = [profiles[key]]
                if key == "noisy":
                    specs.append(profiles["recovery"])
                results.extend(await service(specs, mode, rep))
    burst = next(row for row in results if row["id"] == "burst")
    try:
        verify(burst | {"completed": burst["completed"] - 1}, profiles["burst"], False)
    except AssertionError:
        pass
    else:
        raise AssertionError("missed wrong completion count")
    assert len({r["digest"] for r in results if r["id"] == "driver"}) == int(MODE != "--smoke")
    ratios = {}
    for name in sorted({r["id"] for r in results}):
        headless, observed = (statistics.median(r["measured_ms"] for r in results
                                              if r["id"] == name and r["mode"] == mode)
                              for mode in PLAN["passes"])
        ratios[name] = round(observed / headless, 4)
    record(summary="M45", mode=MODE, runs=len(results), observer_ratio=ratios,
           controls=["wrong completion", "invalid authority", "denied", "lost client", "stalled shutdown"])
    if QUALIFY:
        assert max(ratios.values()) <= LIMIT["observer_ratio"]


if __name__ == "__main__":
    if not __debug__:
        sys.exit("assertions required")
    try:
        asyncio.run(main())
    except asyncio.CancelledError:
        record(summary="M45", status="interrupted")
        sys.exit(130)
