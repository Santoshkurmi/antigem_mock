"""Reconcile on-disk state, separate project copies and every generated output."""
from base64 import b64encode
from hashlib import sha256
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

from server import Server, call
from service_data import exe, files, info, request
from services import ctl, manage

OPS = "/control/v1/service-operators"
ITEM = dict(id="p7", name="Opaque fixture 27", stock=7, price=80, sku="LAB7")
CANARY = "SECRET_SENTINEL"
RETRY = {"Idempotency-Key": "audit-post"}


def trace_controls(path):
    def judge(data, expected):
        path.write_text(data)
        check = subprocess.run([sys.executable, "-B", "checks/network.py", str(path), "--loopback"],
                               capture_output=True, timeout=5)
        if expected:
            assert check.returncode != 0 and expected in check.stderr
        else:
            assert check.returncode == 0 and b"1 scoped connections" in check.stdout
    addr = '{sa_family=AF_INET, sin_port=htons(40123), sin_addr=inet_addr("127.0.0.1")}'
    bound = f"17 getsockname(3, {addr}, [16]) = 0\n"
    dial = f"18 connect(5, {addr}, 16) = 0\n"
    judge(bound + dial, None)
    judge("", b"missing loopback traffic")
    judge(bound, b"missing loopback traffic")
    judge(dial, b"unexpected loopback peer")
    judge(bound + dial + dial.replace("127.0.0.1", "192.0.2.1"), b"unexpected IP address")
    judge(bound + dial + dial.split(" = ")[0] + " <unfinished ...>\n", b"incomplete IP trace")


def check(records, denials, artifacts, forbidden):
    if denials != {"revoked": 403, "role": 403, "data-key": 401}:
        raise ValueError("permission")
    if len(records) != 3 or any(len(r["receipts"]) != 1 or len(r["events"]) != 1 or
                          dict(id="p7", **r["rows"]["products"]["p7"]["data"]) != ITEM for r in records):
        raise ValueError("effects")
    if not artifacts or not forbidden or any(key in content for key in forbidden for content in artifacts):
        raise ValueError("retention")


def edition(s, kind, count, **args):
    ready = manage(s, kind + "_prepare", expected=1, **args)["staged"]
    book = manage(s, kind + "_commit", expected=1, id=ready["id"])["current"]
    assert book == ready and len(book["files"]) == count
    result = {}
    for meta in book["files"]:
        key = meta["format"]
        offset, data = 0, bytearray()
        while offset is not None:
            page = manage(s, kind + "_read", id=book["id"], format=key, offset=offset)
            data.extend(page["text"].encode())
            offset = page["next"]
        assert len(data) == meta["bytes"] and sha256(data).hexdigest() == meta["sha256"]
        result[key] = bytes(data)
    assert len(result) == count
    return book["id"], result


def maintenance(s, op, **extra):
    args = dict(expected=1, request=dict(service="shop", tenant="default", run="main",
                version=info(s)["version"], task=dict(op=op, name="checkpoint", **extra)))
    review = manage(s, "data_maintain", **args)
    assert not review["applied"]
    assert manage(s, "data_maintain", reviewed=review["review"], **args)["applied"]


def audit(home):
    root = home / "projects"
    root.mkdir(mode=0o700)
    trace_controls(home / "control")
    # The stored preference and the offline override have different lifetimes.
    # Check the exact default for the requested build, then persist an opt-out.
    def update(*args):
        value = json.loads(subprocess.check_output([exe, "update", *args], timeout=5))
        assert value["disabled"]
        return value["mode"]

    assert sys.argv[2:] in ([], ["--distribution"])
    assert update("status") == ("notify" if sys.argv[2:] else "off")
    assert update("auto", "off") == update("status") == "off"
    secrets = [CANARY.encode()]
    refusals = {}

    def session(slot):
        s = Server(exe, "--services", "--service-root", str(root), "--service-project", slot)
        secrets.extend(s.keys[k].encode() for k in ("owner", "test"))
        return s

    def cli(**command):
        subprocess.run([exe, "services", str(root), "exec", "-"], input=json.dumps(command).encode(),
                       stdout=subprocess.DEVNULL, check=True, timeout=6)

    cli(action="project_create", slot="source", starter="inventory")
    original = files(root / "source")
    with session("source") as s:
        def operator(command, status=200, **args):
            return call(s.control, OPS, s.owner, "POST", dict(command=command, **args), status)

        call(s.control, ctl, s.test, "POST", {"action": "status"}, 401)
        refusals["data-key"] = 401
        gen = operator(
            "grant", name="reader", scopes=["read"], calls=8, ttl_seconds=60,
            review=False, expected=operator("status")["revision"])["revision"]
        reader = dict(name="reader", generation=gen)
        operator("invoke", **reader, operation={"action": "status"})
        operator("invoke", 403, **reader, operation=dict(action="project_create", slot="forbidden"))
        assert not (root / "forbidden").exists()
        refusals["role"] = 403
        operator("revoke", expected=operator("status")["revision"], name="reader")
        operator("invoke", 403, **reader, operation={"action": "status"})
        refusals["revoked"] = 403
        request(s, "products", "POST", dict(ITEM, name=CANARY), 400)
        assert request(s, "products", "POST", ITEM, 201, RETRY)[0] == ITEM
        maintenance(s, "backup")
        s.proc.kill()
        s.proc.wait(timeout=4)

    with session("source") as s:
        assert request(s, "products", "POST", ITEM, 201, RETRY)[0] == ITEM
        assert info(s)["events"] == info(s)["receipts"] == 1
        maintenance(s, "restore", target="restored")
        assert request(s, "products/p7", headers={"X-Mock-Run": "restored"})[0] == ITEM
        rid, references = edition(s, "reference", 7)
        _, bundle = edition(s, "handoff", 10, reference=rid, notes={})
        assert b"products" in references["openapi"]
        s.shutdown()

    private = home / ".antigem_mock"
    store, = private.glob("services-*.sqlite3")
    backup, = private.glob("restore-*.json")
    for path in (store, backup):
        assert path.stat().st_mode & 0o077 == 0
    db = sqlite3.connect(store.as_uri() + "?mode=ro", uri=True)
    try:
        assert db.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        pairs = db.execute("SELECT run, payload FROM datasets WHERE run IN ('main','restored')").fetchall()
        assert sorted(k for k, _ in pairs) == ["main", "restored"]
        records = [json.loads(data) for _, data in pairs]
    finally:
        db.close()
    records.append(json.loads(backup.read_bytes())["payload"]["records"])
    cli(action="project_clone", slot="source", expected=1, to="clean")
    assert original == files(root / "source") == files(root / "clean")
    with session("clean") as s:
        assert info(s)["events"] == info(s)["receipts"] == 0
        request(s, "products/p7", code=404)
        s.shutdown()
    public = [*original.values(), *references.values(), *bundle.values(),
              *files(Path("examples/starters")).values()]
    assert all(ITEM["name"].encode() not in data for data in public)
    retained = list(files(private).values())
    assert any(ITEM["name"].encode() in data for data in retained)
    samples = retained + public
    markers = secrets + [b64encode(key) for key in secrets]
    check(records, refusals, samples, markers)
    repeated = dict(records[0], events=[{}, {}])
    for label, inputs in [
        ("permission", (records, dict(refusals, revoked=200), samples)),
        ("permission", (records, {"role": 403}, samples)),
        ("effects", ([repeated, *records[1:]], refusals, samples)),
        ("retention", (records, refusals, public + [b"marker " + secrets[0]])),
        ("retention", (records, refusals, retained + [b64encode(secrets[1])])),
    ]:
        try:
            check(*inputs, markers)
        except ValueError as error:
            assert str(error) == label
        else:
            raise AssertionError(label)
    print("M65 verified 3 permissions, 3 durable copies, 17 exports, 7 starters, clean clone,"
          " forced restart and 10 negative controls")


if __name__ == "__main__":
    if not __debug__:
        sys.exit(2)
    with tempfile.TemporaryDirectory() as folder:
        os.environ.update(HOME=folder, XDG_CONFIG_HOME=folder, ANTIGEM_NO_UPDATE="1")
        audit(Path(folder))
