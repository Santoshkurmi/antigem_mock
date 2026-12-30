"""Reconcile full L01–L08 evidence. Short rehearsals and partial passes are rejected."""
import json
from pathlib import Path
import re
import sys

from measure import digest

BINARY = "target/release/antigem-mock"
PLAN = "checks/qualification.json"
CONFIG = json.loads(Path(PLAN).read_text())


def trace(text):
    hits = re.findall(r"^isolated trace: ([1-9]\d*) scoped connections, zero outside attempts$", text, re.M)
    assert len(hits) == 1
    return int(hits[0])


def prior(text, job):
    files = [BINARY, PLAN]
    assert text.splitlines()[:2] == [digest(name) + " " + name for name in files]
    assert text.endswith("scoped connections, zero outside attempts\n")
    runs = text.split("Independent network audit\n")
    assert len(runs) == 2
    spec = CONFIG["large"]
    reports = []
    for log in runs:
        if job == "large":
            for n in spec["l01"]:
                assert f" bytes={n} wire=" in log
            assert "L01: Unicode" in log and f"L02 parsed {spec['l02_records']} records" in log
            assert "L02 report 10000 headers, 80000 rows, 10000 markers, 280000 steps" in log
            assert "L03 plateau passed" in log and "L04: first, middle, last," in log
            large = [line for line in log.splitlines() if f" bytes={spec['l03_bytes']} " in line]
            assert len(large) == 4 and len({line.split("sha256=")[1] for line in large}) == 2
            high = max(int(re.search(r" peak=(\d+)KiB", line)[1]) for line in large)
            assert high < spec["l03_peak_kib"]
            written = sum(int(re.search(r" wire=(\d+)", line)[1]) for line in large)
            assert written > spec["l03_bytes"] * len(large)
            reports.append(dict(peak_kib=high, logical_bytes=len(large)*spec["l03_bytes"], wire_bytes=written))
        else:
            assert "L06: exact context boundaries" in log and "L07: branch, cancel, crash" in log
            run, = [line for line in log.splitlines() if line.startswith("L05:")]
            assert f"turns={spec['l05_turns']} reports=10 logical=32324853 virtual_ms=406750" in run
            report = dict(re.findall(r"(\w+)=(\d+)", run))
            assert int(report["VmHWM"]) < spec["l05_peak_kib"]
            assert int(report["requested"]) > int(report["forwarded"])
            assert int(report["wire"]) > int(report["logical"])
            assert int(report["db"]) >= int(report["retained"]) > 0
            reports.append(dict(digest=run.split("digest=")[1], logical=int(report["logical"]),
                                wire=int(report["wire"]), retained=int(report["retained"])))
    if job == "conversations":
        assert reports[0] == reports[1]
    return reports


def l08(text, job):
    assert text.splitlines()[-1] == f"M45A {job} full comparison passed"
    rows = [json.loads(line) for line in text.splitlines() if line.startswith("{")]
    meta = [row for row in rows if "binary" in row]
    assert [m["mode"] for m in meta] == CONFIG["passes"]
    source = "examples/days.json" if job == "days" else "examples/soak.json"
    for m in meta:
        assert m["size"] == "full" and m["source"] == digest(source)
        assert m["binary"] == digest(BINARY) and m["plan"] == digest(PLAN)
    results = [row for row in rows if "verified" in row]
    assert len(results) == 4
    for a, b in zip(results[:2], results[2:], strict=True):
        assert a["verified"] == b["verified"]
    if job == "days":
        p = CONFIG["virtual"]
        assert [r["verified"]["step_ms"] for r in results] == p["think_ms"] * 2
        assert sum(r.get("forced", False) for r in rows) == 2
        for row in results:
            v = row["verified"]
            assert v["through"] == p["turns"] and v["virtual_ms"] == p["turns"] * v["step_ms"]
            assert v["retained_rows"] == p["retained"] and row["wire_bytes"] > v["logical"]
        return [r["verified"]["digest"] for r in results[:2]]
    p = CONFIG["wall"]
    assert [r["verified"]["view"] for r in results] == p["modes"] * 2
    rounds = p["duration_s"] * 1000 // p["period_ms"]
    for row in results:
        assert row["sampled"] == rounds and not row["dropped_samples"] and not row["pending"]
        assert 0 <= row["duration_ms"] - 1000 * p["duration_s"] <= p["max_overrun_ms"]
        assert row["measured"]["completed"] == rounds * p["conversations"]
        assert row["measured"]["canceled"] == rounds // p["cancel_every"]
        assert row["measured"]["large"] == rounds // p["large_every"]
        assert row["peak"]["peak_kib"] <= p["max_rss_kib"]
        assert row["settled"]["handles"] <= row["idle"]["handles"] + p["settled_extra_handles"]
        assert bool(row["observer"]["pages"]) == (row["verified"]["view"] == "observer")
    return [dict(duration_ms=r["duration_ms"], measured=r["measured"], wire_bytes=r["wire_bytes"])
            for r in results]


def main(folder):
    info = {}
    for job in ["large", "conversations", "days", "wall"]:
        path = folder / (job + ".log")
        text = path.read_text()
        runs = prior(text, job) if job in ("large", "conversations") else l08(text, job)
        info[job] = dict(log=digest(path), connections=trace(text), runs=runs)
        try:
            trace(text.replace("zero outside attempts", "incomplete"))
        except AssertionError:
            continue
        raise AssertionError("accepted incomplete network verdict")
    print(json.dumps(dict(schema="antigem.long-results/v1", binary=digest(BINARY), plan=digest(PLAN),
                          passed=["L%02d" % n for n in range(1, 9)], jobs=info), indent=2))


if __name__ == "__main__":
    if not __debug__:
        sys.exit(2)
    main(Path(sys.argv[1]))
