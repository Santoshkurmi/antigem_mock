"""Run the public starter files with fresh private state, including a real restart."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from server import Server, call
from services import inspect, manage
from service_data import request
from service_collections import client, start, wait

EXE = str(Path(sys.argv[1]).resolve())
EXAMPLES = Path("examples/starters")
KEYS = ["inventory", "shop", "chat", "media", "saas", "ledger", "telemetry"]
EXPECTED = {
    "inventory": (200, {"sku": "J-5", "stock": 7}),
    "shop": (200, {"buyer": "ada", "shop": "north", "via": "bearer"}),
    "chat": (200, {"reply": "Yes, your order is ready for pickup.", "agent": "counter"}),
    "media": (200, {"format": "png", "pixels": 192, "label": "synthetic-chart"}),
    "saas": (200, {"team": "north", "editor": "ava"}),
    "ledger": (200, {"balanced": True, "cents": 450}),
    "telemetry": (202, {"station": "lab", "degrees": 21, "accepted": True}),
}


def run(folder):
    def cli(command, fail=False):
        result = subprocess.run([EXE, "services", str(folder), "exec", "-"], timeout=10,
                                input=json.dumps(command).encode(), capture_output=True)
        assert result.returncode == (2 if fail else 0), (command.get("action"), result.stderr[:140])
        return None if fail else json.loads(result.stdout)
    def data(name):
        return {p.relative_to(folder / name): p.read_bytes() for p in (folder / name).rglob("*") if p.is_file()}
    def session(name):
        return Server(EXE, "--services", "--service-root", str(folder), "--service-project", name)

    catalog = cli(dict(action="project_capabilities"))["starters"]
    assert [row["id"] for row in catalog] == KEYS
    assert sorted(f.stem for f in EXAMPLES.glob("*.json")) == sorted(KEYS)
    with Server(EXE, "--services") as s:
        full = inspect(s)["websocket"]
    assert [row["id"] for row in catalog if not row["available"]] == ([] if full else ["telemetry"])
    cli(dict(action="project_create", slot="invalid", starter="missing"), True)
    cli(dict(action="project_create", slot="invalid", starter="chat", project={}), True)
    assert not (folder / "invalid").exists()
    original = {}
    for record in catalog:
        name = record["id"]
        source = (EXAMPLES / (name + ".json")).read_bytes()
        assert len(source) == record["bytes"] < 32768
        guide = json.loads(source)
        assert guide["schema"] == "antigem.starter/v1" and guide["id"] == name
        assert (guide["test"]["status"], guide["test"]["json"]) == EXPECTED[name]
        create = dict(action="project_create", slot=name, starter=name)
        if not record["available"]:
            cli(create, True)
            assert not (folder / name).exists()
            continue
        state = cli(create)
        assert state["revision"] == 1
        assert cli(dict(action="project_validate", slot=name))["cases"] == [
            {"id": "example", "request": "sample", "passed": True}]
        before = original[name] = data(name)
        assert b"mock-owner-" not in b"".join(before.values())
        cli(dict(create, starter="chat"), True)
        assert data(name) == before
        clone = name + "-copy"
        assert cli(dict(action="project_clone", slot=name, expected=1, to=clone)) == state
        assert data(clone) == before
        read = cli(dict(action="project_read", slot=clone, kind="collections", id=guide["collection"]["id"]))
        assert read["value"] == guide["collection"]
        with session(clone) as s:
            assert inspect(s)["revision"] == 1
            handle = None
            if "subject" in guide:
                handle = client(s, "bind", alias=read["value"]["binding"], service=read["value"]["service"],
                                subject=guide["subject"], expected=1, ttl_seconds=60)["handle"]
            report = wait(s, start(s, read["value"], handle))
            assert report["passed"] and report["state"] == "done", name
            if handle:
                client(s, "unbind", handle=handle)
            if name == "ledger":
                wrong = deepcopy(read["value"])
                wrong["steps"][1]["status"] = 200
                assert not wait(s, start(s, wrong))["passed"]
            if name == "saas":
                preview = manage(s, "preview", 403, expected=1, project=guide["project"],
                                 sample=dict(method="GET", account="default",
                                             target="/services/v1/teams/teams/north/settings",
                                             principal=dict(scheme="bearer", subject="mia")))
                assert preview["error"]["code"] == "app_forbidden"
            if name == "media":
                fixture = json.loads(Path("examples/thumbnail-fixture.json").read_text())["actions"]
                assert len(fixture) == 1 and fixture[0]["adapter"] == {"kind": "fixture"}
                call(s.control, "/control/v1/service-actions", s.owner, "POST",
                     dict(action="action_define", expected=1, profile=fixture[0]))
                effect = call(s.data, "/services/v1/listings/_actions/thumbnail", s.test, "POST",
                              dict(id="demo", mode="fixture", input={"image": "sample.png"}))
                assert effect["result"] == {"width": 240, "height": 160} and effect["effect"] == "none"
        assert data(name) == data(clone) == before
    # Persistent form writes live outside the portable design and survive reopening.
    item = dict(id="p5", name="Paper journal", sku="J-5", stock=7, price=275)
    with session("inventory") as s:
        assert request(s, "products", "POST", item, 201, form=True)[0] == item
        s.shutdown()
    with session("inventory") as s:
        assert request(s, "products/p5")[0] == item
        collection = json.loads((folder / "inventory/collections/stock.json").read_text())
        assert wait(s, start(s, collection))["passed"]
        assert request(s, "products/p5")[0] == item
        candidate = manage(s, "reference_prepare", expected=1)["staged"]
        manage(s, "reference_commit", id=candidate["id"], expected=1)
        page = manage(s, "reference_read", id=candidate["id"], format="openapi")
        assert "products" in page["text"] and "Paper journal" not in page["text"]
    for name, snapshot in original.items():
        assert data(name) == snapshot
    print("M64:", len(original), "starter folders and exact clones, saved cases, isolated collections, denied roles, fixture, form POST, restart, fetch and docs passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(tmp))
