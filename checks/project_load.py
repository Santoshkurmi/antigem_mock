"""Repeat identical independent requests against two separately owned project stores."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from threading import Barrier
from time import monotonic, process_time, sleep

from measure import digest, disk, distribution, elapsed, environment, snapshot
from server import Server
from service_audit import maintenance
from service_data import exe, files, info, project, request, start_project
from service_load import CONFIG, PRODUCTS, wire
from services import inspect, manage

PLAN = Path("checks/project-load.json")
SPEC = json.loads(PLAN.read_bytes())
LIMIT = SPEC["limits"]
SLOTS = SPEC["slots"]
STAGES = SPEC["stages"]
COUNT = SPEC["cycles"] * SPEC["operations"]


def preflight():
    if not __debug__:
        sys.exit(2)
    assert digest(PLAN) == "887c5b41888d2aedef87193e6094bb93b25b62bbbd98a86e0ec379344a8b2999"
    for path, expected in SPEC["pins"].items():
        assert digest(path) == expected, path


def fingerprint(data):
    return sha256(json.dumps(data, separators=(",", ":"), sort_keys=True).encode()).hexdigest()


def migrate(s):
    database = deepcopy(project["services"][0]["database"])
    database["version"] = 2
    values = database["collections"]["products"]["schema"]
    values["properties"]["title"] = values["properties"].pop("name")
    required = values["required"]
    required[required.index("name")] = "title"
    for tenant in database["seeds"].values():
        for item in tenant["products"]:
            item["title"] = item.pop("name")
    spec = dict(service="shop", database=database,
                edits=[{"op": "rename", "table": "products", "from": "name", "to": "title"}])
    before = inspect(s)["revision"]
    review = manage(s, "data_migrate", expected=before, request=spec)
    assert info(s)["schema_version"] == 1
    manage(s, "data_migrate", expected=before, request=spec, reviewed=review["review"])
    assert info(s)["schema_version"] == 2


def setup(s, stage, price):
    run = "main"
    field = "name"
    if stage == "migrate":
        migrate(s)
    if stage in ("migrate", "reopen"):
        field = "title"
    if stage == "reopen":
        prior = info(s)
        proposal = dict(service="shop", database=project["services"][0]["database"], edits=[])
        manage(s, "data_migrate", 409, expected=inspect(s)["revision"], request=proposal)
        assert info(s) == prior
    if stage in ("fresh", "clone", "seeded", "rollback"):
        assert request(s, "products/p1")[0]["price"] == 500
        if stage == "rollback":
            maintenance(s, "restore", target="original")
            run = "original"
        else:
            request(s, "products/p1", "PATCH", {"price": price})
    p1 = request(s, "products/p1", headers={"X-Mock-Run": run})[0]
    assert p1[field] == "Blue mug" and p1["price"] == price
    assert info(s, run)["schema_version"] == (2 if field == "title" else 1)
    return run, field


def lane(s, slot, run, field, ready):
    hashes, latencies, dispatch = [], [], []
    ready.wait(timeout=8)
    start = monotonic()
    for n in range(SPEC["cycles"]):
        key = f"row{n}"
        path = PRODUCTS + "/" + key
        item = dict(id=key, sku=f"Q{n}", stock=n, price=SPEC["seed"] + n)
        item[field] = slot
        for verb, url, code, data in [
            ("POST", PRODUCTS, 201, item), ("GET", path, 200, None),
            ("PATCH", path, 200, {"price": n+1}), ("DELETE", path, 200, None),
            ("GET", path, 404, None),
        ]:
            reply, client_ms, app_ms = wire(s, url, verb, code, data, run=run)
            if verb in ("GET", "POST", "PATCH") and code != 404:
                assert reply == (dict(item, price=n+1) if verb == "PATCH" else item), (slot, n, verb)
                reply["name"] = reply.pop(field)
            hashes.append(fingerprint([slot, n, verb, code, reply]))
            latencies.append(client_ms)
            dispatch.append(app_ms)
    duration = elapsed(start)
    assert len(hashes) == len(latencies) == len(dispatch) == COUNT
    assert distribution(latencies)["p99"] <= LIMIT["client_p99_ms"]
    assert COUNT * 1000 / duration >= LIMIT["min_lane_rps"]
    return dict(slot=slot, hashes=hashes, client_ms=distribution(latencies),
                dispatch_ms=distribution(dispatch), duration_ms=round(duration, 4))


def phase(stage, servers, root, full):
    setup_rows = []
    for i, s in enumerate(servers):
        assert inspect(s)["websocket"] is full
        setup_rows.append(setup(s, stage, 537+i))
    idle = [snapshot(s.proc, root) for s in servers]
    cpu = process_time()
    barrier = Barrier(len(SLOTS))
    with ThreadPoolExecutor(len(SLOTS)) as pool:
        workers = [pool.submit(lane, s, slot, *args, barrier)
                   for s, slot, args in zip(servers, SLOTS, setup_rows, strict=True)]
        result = [future.result(timeout=25) for future in workers]
    driver = process_time()-cpu
    sleep(SPEC["settle_ms"]/1000)
    for i, (s, entry) in enumerate(zip(servers, result, strict=True)):
        after = snapshot(s.proc, root)
        assert after["peak_kib"] <= LIMIT["server_peak_kib"]
        assert after["handles"] <= idle[i]["handles"] + LIMIT["settled_handles_growth"]
        assert info(s, setup_rows[i][0])["counts"]["products"] == 3
        entry.update(peak_kib=after["peak_kib"], handles=after["handles"],
                     server_cpu_s=round(after["cpu_s"]-idle[i]["cpu_s"], 4))
        if stage == "fresh":
            maintenance(s, "backup")
        s.shutdown()
    times = [row["duration_ms"] for row in result]
    assert max(times) / min(times) <= LIMIT["fairness_ratio"]
    return dict(stage=stage, driver_cpu_s=round(driver, 6), lanes=result)


def execute(root, profile):
    start = monotonic()
    os.environ.update(HOME=str(root), XDG_CONFIG_HOME=str(root / "config"))
    repo = root / "projects"
    repo.mkdir()
    for slot in SLOTS:
        start_project(repo, slot, dict(project, id=slot))
    pristine = files(repo)
    stages = []
    for stage in STAGES:
        with ExitStack() as stack:
            servers = []
            for slot in SLOTS:
                source = slot
                if stage in ("rollback", "clone"):
                    source = slot + "-" + stage
                    command = dict(action="project_clone", slot=slot, expected=1, to=source)
                    subprocess.run([exe, "services", str(repo), "exec", "-"], timeout=6, check=True,
                                   input=json.dumps(command).encode(), stdout=subprocess.DEVNULL)
                    assert files(repo / slot) == files(repo / source)
                flags = ["--service-storage", "seeded"] if stage == "seeded" else []
                servers.append(stack.enter_context(Server(exe, "--services", "--service-root",
                                                           str(repo), "--service-project", source, *flags)))
            stages.append(phase(stage, servers, root, profile == "full"))
        for key, content in pristine.items():
            assert (repo / key).read_bytes() == content
    storage = []
    for db in (root / ".antigem_mock").glob("services-*.sqlite3"):
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as conn:
            assert conn.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
            storage.append(conn.execute("PRAGMA user_version").fetchone()[0])
    assert sorted(storage) == [1, 1, 1, 1, 2, 2]
    saved = disk(root)
    assert saved <= LIMIT["stored_bytes"] and elapsed(start) <= 1000 * LIMIT["pass_s"]
    return dict(binary=digest(exe), manifest=digest(PLAN), profile=profile, stages=stages,
                stored_bytes=saved, duration_ms=round(elapsed(start), 3))


def reconcile(report, expected=None):
    assert report["manifest"] == digest(PLAN)
    assert [sample["stage"] for sample in report["stages"]] == STAGES
    for sample in report["stages"]:
        assert [v["slot"] for v in sample["lanes"]] == SLOTS
        vals = []
        for lane_report in sample["lanes"]:
            assert lane_report["client_ms"]["n"] == lane_report["dispatch_ms"]["n"] == COUNT
            vals.extend(lane_report["hashes"])
            if len(lane_report["hashes"]) != COUNT:
                raise ValueError("incomplete lane")
        if expected is None:
            expected = vals
        for index, (a, b) in enumerate(zip(expected, vals, strict=True)):
            if a != b:
                raise ValueError((report["profile"], sample["stage"], SLOTS[index // COUNT],
                                  index % COUNT, a, b))
    return expected


def compare(folder):
    expected = None
    for profile in SPEC["profiles"]:
        passes = []
        for mode in SPEC["passes"]:
            data = json.loads((folder / f"{profile}-{mode}.json").read_bytes())
            assert data["profile"] == profile and data["mode"] == mode
            assert data["binary"] == digest(exe if profile == "full" else sys.argv[4])
            expected = reconcile(data, expected)
            passes.append(data)
        assert passes[0]["binary"] == passes[1]["binary"]
        assert passes[0]["target"]["cpu"] == passes[1]["target"]["cpu"]
        assert passes[1]["duration_ms"]/passes[0]["duration_ms"] <= LIMIT["observer_ratio"]
    for mutation in ("missing", "diverged"):
        bad = deepcopy(data)
        work = bad["stages"][-1]["lanes"][-1]["hashes"]
        if mutation == "missing":
            work.pop()
        else:
            work[-1] = "0"*64
        try:
            reconcile(bad, expected)
        except ValueError as error:
            if mutation == "missing":
                assert str(error) == "incomplete lane"
            else:
                assert error.args[0][:4] == (profile, STAGES[-1], SLOTS[-1], COUNT-1)
        else:
            raise AssertionError(mutation)
    print("M66: matched", len(expected)*len(STAGES)*len(SPEC["profiles"])*len(SPEC["passes"]),
          "requests, missing work and first divergence controls passed, semantic SHA-256", fingerprint(expected))


if __name__ == "__main__":
    preflight()
    if sys.argv[2] == "compare":
        compare(Path(sys.argv[3]))
    else:
        mode, profile, out = sys.argv[2:]
        assert mode in SPEC["passes"] and profile in SPEC["profiles"]
        host = environment(CONFIG["target"])
        with tempfile.TemporaryDirectory() as temp:
            report = execute(Path(temp), profile)
        trace = reconcile(report)
        report.update(mode=mode, target=host)
        Path(out).write_text(json.dumps(report))
        lanes = [row for sample in report["stages"] for row in sample["lanes"]]
        print("M66:", profile, mode, json.dumps(dict(
            requests=len(lanes)*COUNT, semantic=fingerprint(trace), binary=report["binary"],
            manifest=report["manifest"], stored_bytes=report["stored_bytes"], duration_ms=report["duration_ms"],
            client_p99_ms=max(t["client_ms"]["p99"] for t in lanes),
            dispatch_p99_ms=max(t["dispatch_ms"]["p99"] for t in lanes),
            server_peak_kib=max(t["peak_kib"] for t in lanes),
            server_cpu_s=round(sum(t["server_cpu_s"] for t in lanes), 4),
            client_cpu_s=round(sum(t["driver_cpu_s"] for t in report["stages"]), 4))))
