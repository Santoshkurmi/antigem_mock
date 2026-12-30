"""Check declared sizes, hashes and completed work across the two qualification passes."""
from pathlib import Path
import json
import sys

from measure import digest


def load(path, mode):
    lines = path.read_text().splitlines()
    if mode == "network":
        assert lines.pop().endswith("scoped connections, zero outside attempts")
    return [json.loads(line) for line in lines]


def compare(root, job, size):
    spec = json.loads(Path("checks/qualification.json").read_text())
    pairs = []
    for mode in spec["passes"]:
        rows = load(root / mode, mode)
        assert rows[0]["binary"] == digest("target/release/antigem-mock")
        assert rows[0]["plan"] == digest("checks/qualification.json")
        assert rows[0]["mode"] == mode and rows[0]["size"] == size
        values = [r["verified"] for r in rows if "verified" in r]
        assert len(values) == 2
        if job == "days":
            goal = spec["virtual"]["turns"] if size == "full" else spec["rehearsal"]["turns"]
            assert [v["step_ms"] for v in values] == spec["virtual"]["think_ms"]
            assert all(v["through"] == goal for v in values)
            assert values[0]["digest"] != values[1]["digest"]
        else:
            assert job == "wall"
            assert [v["view"] for v in values] == spec["wall"]["modes"]
            assert values[0]["completed"] == values[1]["completed"]
        pairs.append(values)
    assert pairs[0] == pairs[1], "measurement and audit diverged"
    print(f"M45A {job} {size} comparison passed")


if __name__ == "__main__":
    if not __debug__:
        sys.exit(2)
    compare(Path(sys.argv[3]), sys.argv[1], sys.argv[2])
