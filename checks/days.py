"""Full virtual schedules. Measure a fresh run, then force a mid-run restart under audit."""
from contextlib import closing
import hashlib
import json
from pathlib import Path
import selectors
import sqlite3
import subprocess
import sys
import tempfile
from time import monotonic

from measure import digest, elapsed, environment, peak, snapshot

PLAN = Path("checks/qualification.json")
SPEC = json.loads(PLAN.read_text())
V = SPEC["virtual"]
SOURCE = Path("examples/days.json")
EXE = Path(sys.argv[1]).resolve()
MODE, SIZE = sys.argv[2:4]
SMALL = SIZE == "rehearsal"
N = SPEC["rehearsal"]["turns"] if SMALL else V["turns"]
BREAK = SPEC["rehearsal"]["break_at"] if SMALL else V["break_at"]
ACTORS = ["blue", "green", "amber", "cyan"]


def emit(**record):
    print(json.dumps(record, separators=(",", ":"), sort_keys=True), flush=True)


def cli(*args, error=None):
    result = subprocess.run([EXE, *map(str, args)], timeout=90, capture_output=True)
    if error:
        assert result.returncode == 2 and not result.stdout and error.encode() in result.stderr
        return
    assert result.returncode == 0 and not result.stderr, result.stderr[:100]
    return json.loads(result.stdout)


def tip(db):
    # Short read-only snapshots. The writer may briefly hold the commit lock.
    if not db.exists():
        return None
    try:
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True, timeout=.05)) as con:
            row = con.execute("select tip from anchor where id=1").fetchone()
            return row[0] if row else None
    except sqlite3.OperationalError as e:
        if "locked" in str(e) or "no such table" in str(e):
            return None
        raise


def supervise(file, db, start, crash=False, recover=None):
    args = [EXE, "run", file, "--journal", db]
    if crash:
        args.extend(["--pause-at", f"{BREAK}:reserved"])
    if recover:
        args.extend(["--resume", str(start), "--recover", recover])
    samples, first, last = [], None, start
    began = changed = monotonic()
    lost = skipped = 0
    period = V["sample_ms"] / 1000
    deadline = began + .01
    with subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
        try:
            with selectors.DefaultSelector() as sel:
                sel.register(p.stderr, selectors.EVENT_READ)
                while p.poll() is None:
                    assert monotonic() - began <= V["timeout_s"], "schedule timeout"
                    assert monotonic() - changed <= V["no_progress_s"], "no committed turn"
                    if sel.select(max(0, deadline - monotonic())):
                        line = p.stderr.readline()
                        if not line:
                            break
                        assert crash and json.loads(line) == {"turn": BREAK, "breakpoint": "reserved"}, line[:100]
                        assert tip(db) == BREAK - 1
                        p.kill()
                        break
                    try:
                        current = snapshot(p, db.parent)
                    except (FileNotFoundError, ProcessLookupError):
                        break
                    current["turn"] = tip(db)
                    samples.append({k: v for k, v in current.items() if k != "turn"})
                    if current["turn"] is None:
                        lost += 1
                    else:
                        assert current["turn"] >= last
                        if current["turn"] > last:
                            last = current["turn"]
                            changed = monotonic()
                            if first is None:
                                first = [last, round(elapsed(began))]
                            if not SMALL and (len(samples) % 60 == 0):
                                emit(progress=last, elapsed_ms=round(elapsed(began)), **samples[-1])
                    deadline += period
                    while deadline < monotonic():
                        skipped += 1
                        deadline += period
            out, err = p.communicate(timeout=8)
        finally:
            if p.poll() is None:
                p.kill()
    actual = elapsed(began)
    assert not err, err[:120]
    assert p.returncode == (-9 if crash else 0) and bool(out) != crash, p.returncode
    finish = BREAK - 1 if crash else N
    assert tip(db) == finish and db.stat().st_mode & 0o777 == 0o600
    high = peak(samples)
    assert high["handles"] <= V["handles"] and high["peak_kib"] <= V["rss_kib"]
    assert high["disk_bytes"] <= V["disk_bytes"]
    if not SMALL and MODE == "measurement":
        assert 1000 * (finish - start) / actual >= V["min_turns_s"]
        assert samples[-1]["rss_kib"] <= samples[0]["rss_kib"] + V["settled_growth_kib"]
    emit(start=start, through=finish, forced=crash, elapsed_ms=round(actual, 2),
         first_progress=first, sample_count=len(samples), missed_samples=skipped, missed_tips=lost,
         initial=samples[0], peak=high, last_active=samples[-1], disk_after_exit=db.stat().st_size)
    return json.loads(out) if out else None


def expected_wire(*epochs):
    # Local request IDs restart at 1 for each fresh process. Only the decimal
    # suffix changes in this particular independently authored envelope.
    frame = {"id": "chatcmpl-mock-", "object": "chat.completion", "model": "demo-a", "created": 0,
             "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"},
                          "finish_reason": "stop"}]}
    base = len(json.dumps(frame, separators=(",", ":")))
    return sum(n * base + sum(len(str(i)) for i in range(1, n + 1)) for n in epochs)


def check(report, db, step):
    visits = N // len(ACTORS)
    assert len(ACTORS) == V["actors"] and N == visits * len(ACTORS)
    assert report["seed"] == SPEC["seed"] and report["external_calls"] == 0
    assert report["actors"] == dict.fromkeys(ACTORS, visits)
    assert report["requested"] == report["completed"] == N and report["stop"] == "completed"
    assert report["virtual_ms"] == N * step
    counts = report["counts"]
    assert counts["hits"] == {"receipt": N} and counts["requests"] == N
    assert counts["generated_bytes"] == N * 2 < counts["wire_bytes"]
    # Two charged units per message, retain three complete pairs. This deliberately
    # crosses 32-bit cumulative history accounting on the full run.
    original = len(ACTORS) * 2 * visits ** 2
    forwarded = len(ACTORS) * sum(2 + min(i, 3) * 4 for i in range(visits))
    assert counts["max_messages"] == 7
    assert counts["window"] == dict(original=original, forwarded=forwarded, dropped=original - forwarded,
                                    retrieved=0, cached=0, summarized=0)
    first = max(1, N + 1 - V["retained"])
    page = cli("transcript", db, "--limit", 1)
    assert page["first_available"] == first and page["through"] == N
    assert page["gap"] == (first > 1) and not page["pending"]
    assert page["checkpoints"] == [N - i * V["checkpoint_interval"]
                                    for i in reversed(range(V["checkpoints"]))]
    assert db.stat().st_size < V["disk_bytes"]
    retained = 0
    expected = hashlib.sha256(b"ok").hexdigest()
    with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as conn:
        assert conn.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        records = conn.execute("SELECT turn,record,hash FROM receipts ORDER BY turn")
        for i, (turn, raw, checksum) in enumerate(records, first):
            assert i == turn and hashlib.sha256(raw).hexdigest() == checksum
            row = json.loads(raw)
            actor = ACTORS[(i - 1) % len(ACTORS)]
            assert row["turn"] == i and row["id"] == f"{actor}-{i}" and row["actor"] == actor
            assert row["time_ms"] == step * i and row["output_sha256"] == expected
            prior = (i - 1) // len(ACTORS)
            assert row["units"]["forwarded"] == 2 + 4 * min(prior, 3)
            assert row["units"]["original"] == 2 + 4 * prior
            assert row["messages"] == row["normalized_messages"] == 1 + 2 * min(prior, 3)
            assert row["decisions"][0]["rule"] == "receipt" and row["bytes"] == 2
            retained += len(raw)
        assert turn == N and row["digest"] == report["digest"]
    return dict(through=N, digest=report["digest"], input=report["recipe"], step_ms=step,
                virtual_ms=N * step, forwarded=forwarded, requested=original, logical=N * 2,
                retained_rows=N - first + 1), retained


def run(folder, step):
    document = json.loads(SOURCE.read_text())
    assert document["driver"]["think_ms"] == V["think_ms"][0] and document["limits"]["turns"] == V["turns"]
    document["driver"]["think_ms"] = step
    document["driver"]["repeat"]["times"] = N
    document["limits"].update(turns=N, virtual_ms=N * step)
    document["expect"].update(completed_turns=N, rule_hits={"receipt": N})
    file = folder / "case.json"
    file.write_text(json.dumps(document))
    if not SMALL and step == V["think_ms"][0]:
        assert document == json.loads(SOURCE.read_text())
        file = SOURCE
    db = folder / "days.db"
    if MODE == "network":
        supervise(file, db, 0, crash=True)
        pending = cli("transcript", db, "--limit", 1)["pending"]
        assert pending["delivery"] == "unknown" and pending["turn"] == BREAK and not pending["committed_tools"]
        cli("run", file, "--journal", db, "--resume", BREAK - 1, error="delivery_unknown")
        result = supervise(file, db, BREAK - 1, recover=pending["reconciliation"])
    else:
        result = supervise(file, db, 0)
    summary, retained = check(result, db, step)
    prefix = [BREAK - 1] if MODE == "network" else []
    wire = expected_wire(*prefix, N - sum(prefix))
    assert result["counts"]["wire_bytes"] == wire, (wire, result["counts"]["wire_bytes"])
    replay = cli("run", file, "--journal", db, "--resume", N - V["checkpoint_interval"],
                 "--fork", folder / "branch.db")
    suffix = V["checkpoint_interval"]
    fork_wire = expected_wire(*prefix, N - suffix - sum(prefix), suffix)
    assert replay["digest"] == result["digest"]
    assert replay["counts"] == result["counts"] | {"wire_bytes": fork_wire}
    try:
        check(result | {"completed": N - 1}, db, step)
    except AssertionError:
        pass
    else:
        raise AssertionError("partial schedule accepted")
    emit(verified=summary, mode=MODE, size=SIZE, checkpoint=N - suffix, retained_bytes=retained,
         wire_bytes=wire, branch_wire_bytes=fork_wire)


if __name__ == "__main__":
    if not __debug__ or MODE not in SPEC["passes"] or SIZE not in ("rehearsal", "full"):
        sys.exit(2)
    emit(mode=MODE, size=SIZE, host=environment(SPEC["target"]), plan=digest(PLAN),
         binary=digest(EXE), source=digest(SOURCE), seed=SPEC["seed"])
    for step, days in zip(V["think_ms"], V["days"], strict=True):
        assert step * V["turns"] == days * 86400000
        with tempfile.TemporaryDirectory() as tmp:
            run(Path(tmp), step)
