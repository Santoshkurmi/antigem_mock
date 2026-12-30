"""Reproduce the reference table. Never summarize an interrupted or unpaired sample."""
import collections
import json
from pathlib import Path
import re
from statistics import median
import sys

from measure import digest


def read(file):
    manifest = Path("checks/load.json")
    spec = json.loads(manifest.read_text())
    names = ["minimal", "driver"] + [p["id"] for p in spec["profiles"]]
    lines = Path(file).read_text().splitlines()
    assert re.fullmatch(r"isolated trace: [1-9]\d* scoped connections, zero outside attempts", lines.pop())
    data = iter(map(json.loads, lines))
    passes = []
    for mode, amount in [("--measure", spec["repetitions"]), ("--audit", spec["audit_repetitions"])]:
        meta = next(data)
        assert meta["mode"] == mode and meta["plan"] == digest(manifest)
        if passes:
            assert meta["binary"] == binary
        binary = meta["binary"]
        samples = collections.defaultdict(list)
        for rep in range(1, amount + 1):
            ordered = spec["passes"] if rep % 2 else list(reversed(spec["passes"]))
            for case in ordered:
                for name in names:
                    item = next(data)
                    assert item["rep"] == rep and item["mode"] == case and item["id"] == name
                    samples[name].append(item)
        summary = next(data)
        assert summary["mode"] == mode and summary["runs"] == 2 * amount * len(names)
        passes.append((samples, summary["observer_ratio"]))
    assert next(data, None) is None
    for name in names:
        all_rows = [row for samples, _ in passes for row in samples[name]]
        for key in ["fixture", "digest", "sha256", "completed", "accepted", "cancelled", "dropped"]:
            assert len({row.get(key) for row in all_rows}) == 1, (name, key)
    return passes[0]


def table(file):
    groups, ratios = read(file)
    print("| Workload | Completed per run | Headless ms | Observed ms | Ratio | First byte | Content | Duration |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for name, samples in groups.items():
        def duration(mode):
            return round(median(s["measured_ms"] for s in samples if s["mode"] == mode), 1)

        def worst(key):
            return round(max(s[key]["p99"] for s in samples), 1) if key in samples[0] else "—"

        values = [name, samples[0]["completed"], duration("headless"), duration("observer"),
                  ratios[name], worst("byte_ms"), worst("content_ms"), worst("duration_ms")]
        print("| " + " | ".join(map(str, values)) + " |")


if __name__ == "__main__":
    if not __debug__:
        sys.exit("assertions required")
    table(sys.argv[1])
