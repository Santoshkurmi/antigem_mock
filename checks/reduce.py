"""Dependency-preserving reduction for bounded synthetic stale-reply failures."""
import copy
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from measure import digest

SEED = 137
EXAMPLE = Path("examples/history-failure.json")
EXPECTED = Path("examples/history-minimal.json")


def identifier(value):
    return isinstance(value, str) and re.fullmatch("[a-z][a-z0-9_-]{0,31}", value)


def valid(data):
    if not isinstance(data, dict) or set(data) != {"schema", "rounds", "actors", "history", "faults", "assertion"}:
        return False
    rounds, actors = data["rounds"], data["actors"]
    if data["schema"] != "antigem.failure/v1" or type(rounds) is not int or not 1 <= rounds <= 16:
        return False
    if not isinstance(actors, list) or not 1 <= len(actors) <= 8 or not all(map(identifier, actors)):
        return False
    test = data["assertion"]
    if len(set(actors)) != len(actors) or not isinstance(test, dict):
        return False
    if set(test) != {"fault", "actor", "expected", "actual"} or not all(map(identifier, test.values())):
        return False
    names, slots, dependencies = {"ordinary"}, set(), {}
    trigger = False
    for collection, maximum in [("history", 24), ("faults", 12)]:
        items = data[collection]
        if not isinstance(items, list) or len(items) > maximum:
            return False
        for item in items:
            fields = {"id", "before", "actor", "requires"}
            if collection == "faults":
                fields.add("reply")
            if not isinstance(item, dict) or set(item) != fields:
                return False
            key, actor, offset, needs = (item[k] for k in ("id", "actor", "before", "requires"))
            if not identifier(key) or key in names or actor not in actors:
                return False
            if type(offset) is not int or not 0 <= offset < rounds or (actor, offset) in slots:
                return False
            if not isinstance(needs, list) or not all(map(identifier, needs)) or len(needs) != len(set(needs)):
                return False
            for earlier in needs:
                if earlier not in dependencies:
                    return False
                who, before = dependencies[earlier]
                if who != actor or before <= offset:
                    return False
            if collection == "history":
                dependencies[key] = (actor, offset)
            else:
                if not identifier(item["reply"]):
                    return False
                if key == test["fault"]:
                    trigger = (actor == test["actor"] and item["reply"] == test["actual"]
                               and test["actual"] != test["expected"] and bool(needs))
            names.add(key)
            slots.add((actor, offset))
    return trigger


def turn(data, record):
    people = data["actors"]
    return (data["rounds"] - record["before"] - 1) * len(people) + people.index(record["actor"]) + 1


def compile_case(data):
    if not valid(data):
        raise ValueError("invalid reduction case")
    test = data["assertion"]
    actions = lambda text: [{"text": text}, {"finish": "stop"}]
    n = data["rounds"] * len(data["actors"])
    steps = [dict(at=turn(data, item), actor=item["actor"], user=f"[{item['id']}]") for item in data["history"]]
    rules = []
    for fault in data["faults"]:
        question = "probe-" + fault["id"]
        at = turn(data, fault)
        step = dict(at=at, actor=fault["actor"], user=question)
        if fault["id"] == test["fault"]:
            step["expect_reply"] = test["expected"]
        steps.append(step)
        signals = [{"field": "event", "eq": at}, {"field": "last_user.text", "eq": question}]
        signals.extend({"field": "messages[*].text", "select": "any", "contains": f"[{key}]"}
                       for key in fault["requires"])
        rules.append(dict(id=fault["id"], priority=10, when={"all": signals}, actions=actions(fault["reply"])))
    rules.append(dict(id="ordinary", when={"field": "model", "eq": "demo-a"},
                      priority=0, actions=actions(test["expected"])))
    driver = dict(model="demo-a", actors=data["actors"], history=dict(strategy="rolling", maximum_messages=32),
                  repeat=dict(index="turn", times=n, user=dict(every=1, then="tick", otherwise="tick")),
                  steps=sorted(steps, key=lambda entry: entry["at"]), checkpoint=dict(every_turns=1, keep=3))
    return dict(schema="antigem.rules/v1", id="reduced", revision=1, seed=SEED, on_miss="fail",
                limits=dict(turns=n), rules=rules, driver=driver)


def verify(exe, data):
    """Require the precise assertion, position and rule. A crash or a different rejection cannot pass."""
    scenario = compile_case(data)
    test = data["assertion"]
    trigger = next(s for s in scenario["driver"]["steps"] if "expect_reply" in s)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        source, journal, twin = root / "case.json", root / "case.db", root / "witness.db"
        source.write_text(json.dumps(scenario))
        r = subprocess.run([exe, "run", source, "--journal", journal], timeout=10, capture_output=True)
        if r.returncode == 0:
            return None
        assert r.returncode == 2 and r.stderr == b"reply_assertion\n" and not r.stdout, r.stderr[:120]
        def read(*args):
            return json.loads(subprocess.check_output([exe, *args], timeout=10))
        view = read("transcript", journal)
        assert view["through"] + 1 == trigger["at"] == view["pending"]["turn"]
        # Change only the expectation to reveal the original decision and verified reply.
        trigger["expect_reply"] = test["actual"]
        source.write_text(json.dumps(scenario))
        report = read("run", source, "--journal", twin)
        assert report["completed"] == scenario["limits"]["turns"] and report["external_calls"] == 0
        rows = read("transcript", twin)["records"]
        # The input chain includes the recipe fingerprint. The single changed
        # expectation changes both chain hashes, even before the fault fires.
        def independent_fields(row):
            return {k: v for k, v in row.items() if k not in ("digest", "input_sha256")}
        for before, witness in zip(view["records"], rows[:trigger["at"] - 1], strict=True):
            assert independent_fields(before) == independent_fields(witness)
        for fault in data["faults"]:
            row = rows[turn(data, fault) - 1]
            assert row["actor"] == fault["actor"] and row["decisions"][0]["rule"] == fault["id"]
        return dict(error="reply_assertion", assertion=test, turn=trigger["at"], witness=report["digest"],
                    turns=len(rows), rounds=data["rounds"], actors=len(data["actors"]),
                    history=len(data["history"]), faults=len(data["faults"]))


def candidates(case):
    for field in ("faults", "history", "actors"):
        for i in range(len(case[field])):
            attempt = copy.deepcopy(case)
            del attempt[field][i]
            if valid(attempt):
                yield attempt
    for rounds in range(1, case["rounds"]):
        attempt = case | {"rounds": rounds}
        if valid(attempt):
            yield attempt


def reduce(exe, case):
    original = verify(exe, case)
    if not original:
        raise ValueError("trigger not reproduced")
    attempts = 1
    while True:
        for proposal in candidates(case):
            attempts += 1
            if verify(exe, proposal):
                case = proposal
                break
        else:
            break
    final = verify(exe, case)
    assert original["assertion"] == final["assertion"] and original["error"] == final["error"]
    return dict(schema="antigem.reduction/v1", original=original, reduced=final,
                trials=attempts + 1, case=case, replay=compile_case(case))


def unique(pairs):
    if len(dict(pairs)) != len(pairs):
        raise ValueError("duplicate key")
    return dict(pairs)


def main(exe, file):
    if file.stat().st_size > 32768 or file.is_symlink() or not file.is_file():
        raise ValueError("invalid case source")
    case = json.loads(file.read_text(), object_pairs_hook=unique)
    report = reduce(exe, case)
    if file.resolve() == EXAMPLE.resolve():
        assert report["replay"] == json.loads(EXPECTED.read_text())
        assert report["original"]["turn"] == 31 and report["reduced"]["turn"] == 3
        assert not list(candidates(report["case"]))
        assert not valid(case | {"rounds": 1})
        assert not valid(case | {"history": []})
        assert not valid(case | {"assertion": case["assertion"] | {"expected": "old"}})
        assert not valid(case | {"url": "unsupported"})
    print(json.dumps(report | {"source": digest(file)}, indent=2))


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 3:
        sys.exit(2)
    try:
        main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
    except (ValueError, OSError, RecursionError):
        sys.exit("invalid reduction input")
