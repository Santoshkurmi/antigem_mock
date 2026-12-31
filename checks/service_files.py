"""Portable service files. Exercise real CLI processes, independent copies and crash states."""
import concurrent.futures
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from server import Server, call

exe = str(Path(sys.argv[1]).resolve())
root = None


def invoke(*args, fail=False, discard=False):
    cmd = [exe, "services", str(root), *args]
    result = subprocess.run(cmd, stdout=subprocess.DEVNULL if discard else subprocess.PIPE,
                            stderr=subprocess.PIPE, timeout=6)
    if fail is None:
        return result.returncode
    assert bool(result.returncode) == fail, (args[:1], result.stderr[:160])
    if fail or discard:
        return
    return json.loads(result.stdout)


def op(action, fail=False, discard=False, **fields):
    return invoke("exec", json.dumps(dict(fields, action="project_" + action)), fail=fail, discard=discard)


def data(folder):
    return {p.relative_to(folder): p.read_bytes() for p in folder.rglob("*") if p.is_file()}


def exercise():
    global root
    assert op("capabilities")["schema"] == "antigem.project/v1"
    initial = invoke("init", "shop")
    assert initial["revision"] == 1
    assert invoke("validate", "shop")["cases"] == [{"id": "available", "request": "stock", "passed": True}]
    starter = invoke("open", "shop")
    assert starter["project"] == json.loads(Path("examples/services.json").read_text())
    source = root / "shop"
    assert len(data(source)) == 4
    before = data(source)
    assert b"mock-owner" not in b"".join(before.values())
    assert op("clone", slot="shop", to="fork", expected=1) == initial
    assert data(source) == data(root / "fork")
    invoke("init", "shop", fail=True)
    op("clone", slot="shop", to="fork", expected=1, fail=True)
    op("clone", slot="shop", to="unused", expected=2, fail=True)
    for slot in ["../bad", "a/b", "", "CON", ".git", "/absolute"]:
        invoke("init", slot, fail=True)
    for patch in [
        dict(op="remove", kind="services", id="inventory"),
        dict(op="remove", kind="collections", id="stock"),
        dict(op="put", kind="tests", value=dict(id="invalid", request="missing", status=200, json=1)),
        dict(op="put", kind="services", value=dict(id="future", kind="socket")),
        dict(op="put", kind="services", value=dict(id="inventory", kind="ai")),
        dict(op="put", kind="services", value=dict(id="INVENTORY", kind="ai")),
        dict(op="put", kind="tests", value=dict(id="token", request="stock", status=200, json="SECRET_SENTINEL")),
        dict(op="put", kind="tests", value=dict(id="exec", request="stock", status=200, json={"command":"inert"})),
    ]:
        op("draft", slot="shop", expected=1, changes=[patch], fail=True)
    assert before == data(source)
    changes = [dict(op="rename", kind="services", id="inventory", to="catalog"),
               dict(op="rename", kind="collections", id="stock", to="read")]
    request = dict(slot="shop", expected=1, changes=changes)
    draft = op("draft", **request)
    assert draft["validation"]["passed"]
    assert draft["impact"] == ["collections/read", "collections/stock", "services/catalog",
                               "services/inventory", "tests/available"]
    assert before == data(source)
    op("save", **request, reviewed="invalid", fail=True)
    op("save", **request, reviewed=draft["review"], discard=True)
    assert invoke("open", "shop")["summary"] == draft["summary"]
    assert op("read", slot="shop", kind="collections", id="read")["value"]["service"] == "catalog"
    op("save", **request, reviewed=draft["review"], fail=True)
    assert invoke("validate", "shop")["passed"]
    assert data(root / "fork") == before
    other = root / "nested" / "mock"
    other.mkdir(parents=True)
    def local_git(*args):
        subprocess.run(["git", "-C", str(root), "-c", "user.name=Fixture",
                        "-c", "user.email=fixture@example.invalid", *args],
                       timeout=10, check=True, capture_output=True)
    local_git("init", "-q", "-b", "main")
    local_git("add", "--", "shop")
    local_git("commit", "-qm", "Synthetic inventory")
    local_git("clone", "--no-local", "-q", str(root), str(other / "copy-repo"))
    other = other / "copy-repo"
    assert data(other / "shop") == data(source)
    original, root = root, other
    assert invoke("open", "shop")["summary"] == draft["summary"]
    assert invoke("validate", "shop")["passed"]
    root = original
    # Two processes concur on a reviewed revision. Only one can replace it.
    change = dict(op="rename", kind="tests", id="available", to="check")
    args = dict(slot="shop", expected=2, changes=[change])
    approved = op("draft", **args)["review"]
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        results = list(pool.map(lambda _: op("save", **args, reviewed=approved, fail=None), range(2)))
    assert sorted(results) == [0, 2]
    assert invoke("open", "shop")["summary"]["revision"] == 3
    # Abort a real writer in the staging window. Retain the prior generation.
    prior_bytes = data(source)
    batch = [dict(op="put", kind="tests", value=dict(id=f"t{i}", request="read",
             status=200, json={"item": "p2", "available": True})) for i in range(64)]
    mass = dict(slot="shop", expected=3, changes=batch)
    review = op("draft", **mass)
    actual = json.dumps(dict(mass, action="project_save", reviewed=review["review"]))
    writer = subprocess.Popen([exe, "services", str(root), "exec", actual],
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    try:
        staging = root / ".shop.pending"
        while writer.poll() is None:
            if staging.exists():
                writer.kill()
                break
        assert writer.wait(timeout=4) < 0
    finally:
        if writer.poll() is None:
            writer.kill()
            writer.wait(timeout=4)
    assert op("recover", slot="shop")["live"]["revision"] == 3
    assert data(source) == prior_bytes
    # Reproduce each interrupted on-disk boundary in isolation.
    pending, prior = root / ".shop.pending", root / ".shop.prior"
    previous = data(source)
    shutil.copytree(root / "fork", pending)
    source.rename(prior)
    invoke("open", "shop", fail=True)
    report = op("recover", slot="shop")
    assert report["live"]["revision"] == 3 and data(source) == previous
    assert data(root / report["retained"][0]["slot"]) == before
    shutil.copytree(root / "fork", prior)
    assert op("recover", slot="shop")["live"]["revision"] == 3
    pending.mkdir()
    (pending / "project.json").write_bytes(b'{"schema":')
    partial = op("recover", slot="shop")
    assert not partial["retained"][0]["complete"] and data(source) == previous
    # Disallow unrecognized, altered, executable or linked input without changing it.
    for name in ["unexpected.txt", ".git", "run.sh"]:
        file = source / name
        file.write_text("inert")
        invoke("open", "shop", fail=True)
        assert file.read_text() == "inert"
        file.unlink()
    ptr = root / "linked"
    ptr.symlink_to(source)
    invoke("open", "linked", fail=True)
    ptr.unlink()
    file = source / "services" / "catalog.json"
    file.chmod(0o700)
    invoke("open", "shop", fail=True)
    file.chmod(0o600)
    file.unlink()
    file.symlink_to(root / "fork" / "services" / "inventory.json")
    invoke("open", "shop", fail=True)
    file.unlink()
    file.write_bytes(previous[file.relative_to(source)])
    manifest = source / "project.json"
    for change in [dict(schema="antigem.project/v999"), dict(digest="bad"), dict(migrations=["execute"])]:
        manifest.write_text(json.dumps(dict(json.loads(previous[Path("project.json")]), **change)))
        abandoned = data(source)
        invoke("open", "shop", fail=True)
        assert data(source) == abandoned
    manifest.write_bytes(previous[Path("project.json")])
    assert invoke("validate", "shop")["passed"]
    ctl = "/control/v1/service-files"
    with Server(exe, "--services", "--service-root", str(root)) as s:
        body = dict(action="project_open", slot="shop")
        call(s.control, ctl, s.test, "POST", body, 401)
        call(s.data, ctl, s.owner, "POST", body, 404)
        assert call(s.control, ctl, s.owner, "POST", body)["summary"]["revision"] == 3
        assert call(s.control, "/control/v1/services", s.owner)["active"] is None
        s.shutdown()
    with Server(exe, "--services") as s:
        call(s.control, ctl, s.owner, "POST", body, 404)
        s.shutdown()


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "projects"
    root.mkdir()
    exercise()
print("M50A: portable project, racing writers, inert import, partial and lost saves, stable clone and recovery passed")
