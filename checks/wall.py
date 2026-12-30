"""Two owned servers. The attached and unattached workloads share no key, state or port."""
import asyncio
from collections import Counter
from contextlib import closing, suppress
from hashlib import sha256
import json
from pathlib import Path
import statistics
import sys
import tempfile
from time import monotonic, process_time, sleep

from large import NDJSON, connection, read_lines, request
from load_client import CHAT, authority, chunks, fetch
from measure import digest, distribution, elapsed, environment, peak, snapshot
from server import Server, bearer, call
from tools import tool

PLAN = Path("checks/qualification.json")
SPEC = json.loads(PLAN.read_text())
W = SPEC["wall"]
EXE = Path(sys.argv[1]).resolve()
MODE, SIZE = sys.argv[2:4]
SMALL = SIZE == "rehearsal"
SCENARIO = Path("examples/soak.json").resolve()
RUN = SPEC["rehearsal"] if SMALL else W
PERIOD = RUN["period_ms"] / 1000
ROUNDS = RUN["duration_s"] * 1000 // RUN["period_ms"]
TENANTS = W["conversations"]


def emit(**data):
    print(json.dumps(data, separators=(",", ":"), sort_keys=True), flush=True)


def control(s, name, body=None):
    return call(s.control, "/control/v1/" + name, s.owner, "POST" if body else "GET", body)


def forward_clock(s):
    prior = control(s, "clock")
    assert prior["waiting"] == 0 and not prior["paused"]
    for op in ("pause", "advance", "resume"):
        revision = prior["revision"]
        change = dict(id="tick" + str(revision), op=op, expected=revision)
        if op == "advance":
            change["ms"] = W["advance_ms"]
        updated = control(s, "clock", change)
        assert updated["revision"] == revision + 1
        if op == "advance":
            assert updated["paused"] and updated["now_ms"] - prior["now_ms"] == W["advance_ms"]
            assert control(s, "clock", change) == updated  # lost acknowledgment
        prior = updated
    assert not prior["paused"]


def ledger(s):
    """Hold the reader after its first block. Verify all line numbers and bytes."""
    c, response = connection(s, NDJSON, request())
    h, offset, line_count, pending, terminal = sha256(), 0, 0, "", False
    with closing(c), closing(response):
        for raw in read_lines(response):
            assert not terminal
            row = json.loads(raw)
            if "done" in row:
                assert row["done"]["sha256"] == h.hexdigest()
                terminal = True
                continue
            assert row["offset"] == offset
            if not offset:
                sleep(W["client_stall_ms"] / 1000)
            data = row["text"].encode()
            offset += len(data)
            h.update(data)
            parts = (pending + row["text"]).split("\n")
            pending = parts.pop()
            for line in parts:
                line_count += 1
                begin, end = f"entry={line_count} ", f" end={line_count}"
                assert line == begin + "x" * (1023 - len(begin) - len(end)) + end
    assert terminal and offset == line_count * 1024 == W["large_bytes"] and not pending
    return offset


async def delayed_tool(s):
    body = dict(model="demo-b", messages=[{"role": "user", "content": "Notes"}], tools=[tool])
    proposed = await asyncio.to_thread(call, s.data, CHAT, s.test, "POST", body)
    proposal = proposed["choices"][0]["message"]
    item, = proposal["tool_calls"]
    assert proposal["content"] == "Check." and json.loads(item["function"]["arguments"]) == {"id": 12}
    await asyncio.sleep(W["delay_result_ms"] / 1000)
    receipt = dict(role="tool", tool_call_id=item["id"], name="read_note", content="synthetic")
    response = await asyncio.to_thread(call, s.data, CHAT, s.test, "POST",
                                       dict(model="demo-b", messages=[receipt]))
    assert response["choices"][0]["message"]["content"] == "Noted."
    return len("Check.Noted.")


async def interrupted(s):
    _, writer = await asyncio.open_connection("127.0.0.1", authority(s.data))
    try:
        writer.write(b"POST / HTTP/1.1\r\n")
        await writer.drain()
        prefix = await fetch(s, "abort", "chat", s.keys["test"], [])
        assert prefix["cancelled"]
        await asyncio.sleep(W["client_stall_ms"] / 1000)
        return prefix["prefix_bytes"]
    finally:
        writer.close()
        await writer.wait_closed()


class Observer:
    def __init__(self):
        self.sessions = self.pages = self.gaps = self.total = 0
        self.connected = asyncio.Event()

    async def run(self, s):
        while True:
            port = authority(s.control)
            reader, writer = await asyncio.open_connection("127.0.0.1", port)
            try:
                # Intentionally request old metadata after eviction. A gap must be explicit.
                writer.write((f"GET /control/v1/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
                              f"Last-Event-ID: 0\r\nAuthorization: Bearer {s.keys['owner']}\r\n\r\n").encode())
                await writer.drain()
                headers = await reader.readuntil(b"\r\n\r\n")
                assert headers.startswith(b"HTTP/1.1 200 ") and b"text/event-stream" in headers
                self.sessions += 1
                until = monotonic() + W["reconnect_s"]
                async for data in chunks(reader):
                    if data.startswith(b"id: "):
                        page = json.loads(data.split(b"\ndata: ")[1])
                        assert self.total <= page["total"] and len(page["records"]) <= W["max_retained"]
                        self.total = page["total"]
                        self.pages += 1
                        self.gaps += int(page["gap"])
                        self.connected.set()
                        await asyncio.sleep(W["slow_observer_ms"] / 1000)
                    if monotonic() >= until:
                        break
            finally:
                writer.close()
                await writer.wait_closed()


class Conversation:
    def __init__(self, s, i):
        key = s.issue(ttl_seconds=10800, label=f"lane{i}")
        self.token, self.id = key["test"], key["id"]
        self.history = []
        self.ordinal = 0
        self.latency = []
        self.chain = sha256()

    async def turn(self, s):
        start = monotonic()
        self.ordinal += 1
        prompt = f"ping-{self.id:02}-{self.ordinal:05}"
        answer = "ack " + prompt
        sequence = self.history + [{"role": "user", "content": prompt}]
        response = await asyncio.to_thread(call, s.data, CHAT, bearer(self.token), "POST",
                                           {"model": "demo-a", "messages": sequence})
        choice, = response["choices"]
        assert choice["finish_reason"] == "stop" and choice["message"]["content"] == answer
        self.history = (sequence + [choice["message"]])[-6:]
        self.chain.update(answer.encode())
        self.latency.append(elapsed(start))
        return len(answer)


async def inactive(s):
    start = monotonic()
    async with asyncio.timeout(W["max_drain_ms"] / 1000):
        while (await asyncio.to_thread(control, s, "workspace"))["active"]:
            await asyncio.sleep(.02)
    return elapsed(start)


def events(name, i):
    every = RUN["interrupt_every"] if SMALL else W[name + "_every"]
    return i % every == 0


def check_view(s, tasks, totals, seen):
    state = control(s, "requests")
    records = state["records"]
    assert len(records) <= state["capacity"] == W["max_retained"]
    assert state["evicted"] + len(records) == totals["requests"]
    retained = len(json.dumps(records, separators=(",", ":")).encode())
    assert retained <= W["max_retained_bytes"]
    rows = [r for r in records if r["id"] > seen]
    assert len(rows) == totals["requests"] - seen
    for row in rows:
        assert row["status"] == 200
        if row["decision"]["winner"] == "receipt":
            lane = tasks[row["key_id"]]
            assert row["delivery"] == "completed"
            assert row["fields"]["message_count"] == min(7, 2 * lane.ordinal - 1)
            totals["forwarded"] += row["fields"]["message_count"]
        elif row["decision"]["winner"] == "interrupt":
            assert row["delivery"] == "canceled"
            totals["canceled"] += 1
        else:
            assert row["decision"]["winner"] in ("ledger", "return", "offer")
            assert row["delivery"] == "completed"
    assert {r["key_id"] for r in rows if r["decision"]["winner"] == "receipt"} == tasks.keys()
    return dict(retained=retained, evicted=state["evicted"], records=len(records))


async def batch(s, tasks, totals, i, inject):
    previous = totals["requests"]
    if inject and events("clock", i):
        await asyncio.to_thread(forward_clock, s)
        totals["jumps"] += 1
    async with asyncio.TaskGroup() as group:
        jobs = [group.create_task(lane.turn(s)) for lane in tasks.values()]
        totals["requests"] += TENANTS
        if inject and events("cancel", i):
            jobs.append(group.create_task(interrupted(s)))
            totals["requests"] += 1
        if inject and events("tool", i):
            jobs.append(group.create_task(delayed_tool(s)))
            totals["tools"] += 1
            totals["requests"] += 2
        if inject and events("large", i):
            jobs.append(group.create_task(asyncio.to_thread(ledger, s)))
            totals["large"] += 1
            totals["requests"] += 1
    totals["completed"] += TENANTS
    totals["logical"] += sum(job.result() for job in jobs)
    totals["requested"] += sum(2 * t.ordinal - 1 for t in tasks.values())
    drain = await inactive(s)
    view = await asyncio.to_thread(check_view, s, tasks, totals, previous)
    return view, drain
def resources(s):
    return snapshot(s.proc, s.temp.name)


async def sample(s, high):
    while True:
        high.update(peak([resources(s), high]))
        await asyncio.sleep(.1)


def valid_resources(initial, high, final):
    assert high["peak_kib"] <= W["max_rss_kib"] and high["disk_bytes"] <= W["max_work_bytes"]
    assert high["handles"] <= W["max_handles"]
    assert final["handles"] <= initial["handles"] + W["settled_extra_handles"]
    assert final["rss_kib"] <= initial["rss_kib"] + W["max_growth_kib"]


def validate(result, rounds):
    assert result["completed"] == TENANTS * rounds
    assert result["requested"] == TENANTS * rounds ** 2
    assert result["forwarded"] == TENANTS * sum(min(i * 2 + 1, 7) for i in range(rounds))
    for counter, name in (("jumps", "clock"), ("canceled", "cancel"), ("tools", "tool"), ("large", "large")):
        assert result[counter] == sum(events(name, i) for i in range(ROUNDS)), name
    expected = TENANTS * rounds + result["canceled"] + result["large"] + result["tools"] * 2
    assert result["requests"] == expected
    assert result["logical"] == (TENANTS * rounds * len("ack ping-01-00001") +
                                 result["large"] * W["large_bytes"] +
                                 result["tools"] * len("Check.Noted.") + result["canceled"] * len("Hello, "))


async def wave(s, view, lanes, totals, observer, high):
    samples, lag, spans, drains = [], [], [], []
    initial = control(s, "metrics")
    prior = totals.copy()
    for lane in lanes.values():
        lane.latency.clear()
    start = monotonic()
    for i in range(ROUNDS):
        due = start + PERIOD * i
        await asyncio.sleep(max(0, due - monotonic()))
        lag.append(elapsed(due))
        begin = monotonic()
        async with asyncio.timeout(W["max_no_progress_s"]):
            ring, drain = await batch(s, lanes, totals, i, True)
        spans.append(elapsed(begin))
        drains.append(drain)
        if i % W["sample_every"] == 0:
            samples.append(resources(s) | ring)
        if i == 0 or (i + 1) % W["log_every"] == 0 or i + 1 == ROUNDS:
            emit(view=view, cycle=i + 1, wall_ms=round(elapsed(start)), total=totals["completed"],
                 high=high, current=samples[-1], observers=int(observer.connected.is_set()),
                 seen=observer.total, logical=totals["logical"])
        assert spans[-1] <= W["max_round_ms"] and lag[-1] <= W["max_lag_ms"], (i, spans[-1], lag[-1])
    await asyncio.sleep(max(0, start + RUN["duration_s"] - monotonic()))
    duration = elapsed(start)
    assert 0 <= duration - 1000 * RUN["duration_s"] <= W["max_overrun_ms"]
    assert len(samples) == ROUNDS and samples[-1]["evicted"] > samples[0]["evicted"] > 0
    assert all(len(lane.latency) == ROUNDS for lane in lanes.values())
    steady = samples[len(samples) // 4:]
    plateau = max(r["rss_kib"] for r in steady) - min(r["rss_kib"] for r in steady)
    assert plateau <= W["plateau_kib"]
    actors = [distribution(lane.latency)["p99"] for lane in lanes.values()]
    assert max(actors) <= W["max_actor_p99_ms"]
    if not SMALL:
        assert max(actors) / max(1, min(actors)) <= W["max_actor_ratio"]
    metrics = control(s, "metrics")
    assert metrics["connection_timeouts"] == initial["connection_timeouts"] == 0
    wire = metrics["data_http_bytes_written"] - initial["data_http_bytes_written"]
    measured = dict(totals - prior)
    assert wire > measured["logical"] and measured["completed"] == TENANTS * ROUNDS
    return dict(duration_ms=round(duration, 2), sampled=len(samples), dropped_samples=ROUNDS - len(samples),
                lag_ms=distribution(lag), round_ms=distribution(spans), drain_ms=distribution(drains),
                per_actor_p99_ms=actors, plateau_kib=plateau, retained_peak=peak(samples)["retained"],
                measured=measured, wire_bytes=wire, mean_actor_p99=statistics.mean(actors))


async def exercise(s, view):
    idle = resources(s)
    people = [Conversation(s, i) for i in range(TENANTS)]
    lanes = {lane.id: lane for lane in people}
    assert len(lanes) == TENANTS
    totals = Counter()
    for i in range(W["warmup_rounds"]):
        await batch(s, lanes, totals, i, False)
    evicted = resources(s)
    observer = Observer()
    high = peak([idle, evicted])
    sampling = asyncio.create_task(sample(s, high))
    listener = None
    try:
        if view == "observer":
            listener = asyncio.create_task(observer.run(s))
            await asyncio.wait_for(observer.connected.wait(), 5)
        measured = await wave(s, view, lanes, totals, observer, high)
        if listener:
            async with asyncio.timeout(W["max_no_progress_s"]):
                while observer.total != totals["requests"]:
                    if listener.done():
                        await listener
                        raise AssertionError("observer stopped")
                    await asyncio.sleep(.05)
            assert observer.gaps > 0 and observer.sessions >= (1 if SMALL else 2)
    finally:
        for task in (listener, sampling):
            if task:
                task.cancel()
                with suppress(asyncio.CancelledError):
                    await task
    await asyncio.sleep(W["quiet_s"])
    settled = resources(s)
    valid_resources(idle, high, settled)
    # Same server and histories after detaching the inspector. Check the second
    # wave independently so a clean restart cannot hide growth or an orphan.
    for i in range(RUN["second_rounds"]):
        await batch(s, lanes, totals, i, False)
        await asyncio.sleep(W["second_period_ms"] / 1000)
    await asyncio.sleep(W["quiet_s"])
    second = resources(s)
    high = peak([high, settled, second])
    valid_resources(idle, high, second)
    assert second["rss_kib"] - settled["rss_kib"] <= W["plateau_kib"]
    assert not control(s, "workspace")["active"]
    count = W["warmup_rounds"] + ROUNDS + RUN["second_rounds"]
    assert all(lane.ordinal == count for lane in people)
    validate(totals, count)
    try:
        validate(totals | {"completed": totals["completed"] + 1}, count)
    except AssertionError:
        pass
    else:
        raise AssertionError("missed wrong workload")
    chain = sha256(b"".join(lane.chain.digest() for lane in people)).hexdigest()
    start = monotonic()
    s.shutdown()
    shutdown = elapsed(start)
    assert shutdown <= W["max_shutdown_ms"] and not list(Path(s.temp.name).iterdir())
    return dict(verified=dict(view=view, digest=chain, **totals), idle=idle, after_eviction=evicted,
                peak=high, settled=settled, second=second, stop_ms=round(shutdown, 2), pending=0,
                observer=dict(pages=observer.pages, sessions=observer.sessions, gaps=observer.gaps), **measured)


async def main():
    assert RUN["duration_s"] * 1000 == ROUNDS * RUN["period_ms"]
    assert W["modes"] == ["headless", "observer"] and TENANTS == 16
    with tempfile.TemporaryDirectory() as folder:
        catalog = json.loads(Path("fixtures/catalog.json").read_text())
        large = json.loads(Path("fixtures/large-catalog.json").read_text())
        catalog["models"].append(large["models"][0])
        path = Path(folder) / "models.json"
        path.write_text(json.dumps(catalog, separators=(",", ":")))
        emit(mode=MODE, size=SIZE, host=environment(SPEC["target"]), plan=digest(PLAN),
             binary=digest(EXE), source=digest(SCENARIO), catalog=digest(path), seed=SPEC["seed"],
             requested_seconds=RUN["duration_s"], conversations=TENANTS)
        args = ["--scenario", str(SCENARIO), "--catalog", str(path), "--credentials", "local.json"]
        started = monotonic()
        cpu = process_time()
        with Server(str(EXE), *args) as a, Server(str(EXE), *args) as b:
            assert len({a.data, a.control, b.data, b.control}) == 4
            async with asyncio.timeout(W["timeout_s"]):
                async with asyncio.TaskGroup() as group:
                    work = [group.create_task(exercise(server, view))
                            for server, view in zip((a, b), W["modes"], strict=True)]
            plain, watched = [t.result() for t in work]
            assert plain["verified"] | {"view": "observer"} == watched["verified"]
            ratio = watched["mean_actor_p99"] / max(1, plain["mean_actor_p99"])
            if not SMALL:
                assert ratio <= W["max_observer_ratio"]
            emit(**plain)
            emit(**watched)
            emit(elapsed_ms=round(elapsed(started), 2), client_cpu_s=round(process_time() - cpu, 3),
                 observer_ratio=round(ratio, 4))


if __name__ == "__main__":
    if not __debug__ or MODE not in SPEC["passes"] or SIZE not in ("rehearsal", "full"):
        sys.exit(2)
    asyncio.run(main())
