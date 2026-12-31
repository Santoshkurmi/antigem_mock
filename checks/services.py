"""Service selections, review, pins, interruption and independent CLI/MCP calls."""
import base64
import json
import socket
import subprocess
import sys
import tempfile
import time
from copy import deepcopy
from pathlib import Path
from urllib.parse import urlsplit

from server import Server, bearer, call

exe = str(Path(sys.argv[1]).resolve())
project = json.loads(Path("examples/services.json").read_text())
ctl = "/control/v1/services"
item = "/services/v1/inventory/items/p2?region=north"
sample = dict(method="GET", target=item, account="default")
expected = {"item": "p2", "available": True}


def manage(s, action, status=200, **params):
    return call(s.control, ctl, s.owner, "POST", dict(action=action, **params), status)


def inspect(s):
    return call(s.control, ctl, s.owner)


def cli(ready, *args, success=True):
    output = subprocess.run([exe, "api", str(ready), *args], capture_output=True, timeout=5)
    assert (output.returncode == 0) == success, (args[:2], output.stderr)
    return json.loads(output.stdout)


def interrupt(s, operation, complete):
    # Disconnect partway through upload or discard a committed response before reading it.
    body = json.dumps(operation).encode()
    peer = urlsplit(s.control)
    with socket.create_connection((peer.hostname, peer.port), timeout=2) as sock:
        head = (f"POST {ctl} HTTP/1.1\r\nHost: {peer.netloc}\r\nConnection: close\r\n"
                f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
                f"Content-Length: {len(body)}\r\n\r\n").encode()
        sock.sendall(head + (body if complete else body[:-8]))
        if complete:
            # The operator can independently observe the result, even if the sender never sees it.
            for _ in range(100):
                if inspect(s)["revision"] > operation["expected"]:
                    break
                time.sleep(.01)
            else:
                raise AssertionError("activation failed to commit")


def exercise(s, ready):
    assert inspect(s)["revision"] == 0
    assert cli(ready, "GET", ctl) == inspect(s)
    call(s.control, ctl, s.test, expected=401)
    call(s.data, ctl, s.owner, expected=404)
    call(s.data, item, s.test, expected=404)
    call(s.data, "/openai/v1/models", s.test, expected=404)
    delivery = manage(s, "preview", expected=0, project=project, sample=sample)
    assert delivery["diff"] == dict(added=["inventory"], changed=[], removed=[])
    assert delivery["decision"]["route"] == "lookup"
    assert json.loads(base64.b64decode(delivery["response"]["base64"])) == expected
    assert inspect(s)["decisions"] == []
    for bad, code in [({"kind": "socket", "id": "feed"}, 400),
                      (project["services"][0], 409), ({"kind": "other", "id": "test"}, 400)]:
        manage(s, "preview", code, expected=0, project=dict(project, services=project["services"] + [bad]))
    for path in ["/control/v1/keys", "/items/p2"]:
        shadow = deepcopy(project)
        routes = shadow["services"][0]["document"]["routes"]
        routes.append(dict(routes[0], id="override", path=path, extract={},
                           response=dict(status=200, framing="json", records=[1])))
        manage(s, "preview", 409, expected=0, project=shadow)
    changed = deepcopy(project)
    changed["services"][0]["conditions"]["lookup"]["equals"] = "south"
    manage(s, "activate", 409, expected=0, project=changed, reviewed=delivery["review"])
    operation = dict(action="activate", expected=0, project=delivery["project"], reviewed=delivery["review"])
    interrupt(s, operation, False)
    assert inspect(s)["revision"] == 0
    interrupt(s, operation, True)
    assert inspect(s)["revision"] == 1
    call(s.control, ctl, s.owner, "POST", operation, 409)
    assert cli(ready, "GET", item) == expected
    assert call(s.data, item, dict(s.test, **{"x-mock-run": "buyer"})) == expected
    assert inspect(s)["decisions"][0] == dict(delivery["decision"], revision=1)
    assert "p2" not in str(inspect(s)["decisions"])
    assert inspect(s)["runs"] == 1
    call(s.data, item.replace("north", "south"), s.test, expected=404)
    call(s.data, item, s.owner, expected=401)
    call(s.data, item, bearer(s.issue(label="other", scopes=["service"], ttl_seconds=90)["test"]), expected=403)
    call(s.data, item, bearer(s.issue(label="default", scopes=["custom"], ttl_seconds=90)["test"]), expected=403)
    call(s.data, item, dict(s.test, **{"x-mock-version": "2"}), expected=409)
    both = deepcopy(project)
    both["services"].append(dict(kind="ai", id="catalog"))
    candidate = manage(s, "preview", expected=1, project=both)
    assert candidate["diff"]["added"] == ["catalog"]
    assert manage(s, "activate", expected=1, project=both, reviewed=candidate["review"])["revision"] == 2
    call(s.data, item, dict(s.test, **{"x-mock-run": "buyer"}), expected=409)
    models = bearer(s.issue(scopes=["models"], ttl_seconds=90)["test"])
    assert call(s.data, "/openai/v1/models", models)["data"] == []
    call(s.data, "/openai/v1/models", s.test, expected=403)
    call(s.data, item, models, expected=403)
    assert manage(s, "restore", expected=2)["active"] == delivery["project"]
    call(s.data, "/openai/v1/models", models, expected=404)
    manage(s, "restore", 409, expected=3)
    assert manage(s, "drain", expected=3)["runs"] == 0
    call(s.data, item, s.test, expected=404)
    assert manage(s, "restore", expected=4)["revision"] == 5
    assert call(s.data, item, s.test) == expected
    legacy = json.loads(Path("examples/custom.json").read_text())
    original = deepcopy(legacy)
    draft = manage(s, "import", id="shop", service="orders", document=legacy)
    assert draft["project"]["services"][0]["document"] == original
    assert draft["losses"] == [{"route": "lookup", "rule": True, "extension": False}]
    assert not draft["activatable"]
    manage(s, "preview", 400, expected=5, project=draft["project"])
    assert inspect(s)["active"] == delivery["project"]
    assert call(s.control, "/control/v1/custom", s.owner)["revision"] == 0
    assert not cli(ready, "POST", ctl, json.dumps(dict(action="status")))["restore"]
    for n in range(256):
        assert call(s.data, item, dict(s.test, **{"x-mock-run": f"r{n}"})) == expected
    call(s.data, item, dict(s.test, **{"x-mock-run": "overflow"}), expected=413)
    assert call(s.data, item, dict(s.test, **{"x-mock-run": "r0"})) == expected
    assert inspect(s)["runs"] == 256
    assert len(inspect(s)["decisions"]) == 32
    assert manage(s, "drain", expected=5)["runs"] == 0


def typed_body():
    with Server(exe, "--services") as s:
        entry = dict(id="post", method="POST", path="/items/{item}", auth="default",
                     extract={"id": "path.item", "qty": "body.qty"},
                     response={"status": 201, "framing": "json", "records": [
                         {"id": {"$get": "id"}, "count": {"$get": "qty"}}]})
        service = dict(kind="http", id="shop", document={"schema": "antigem.routes/v1", "routes": [entry]},
                       conditions={"post": {"field": "qty", "equals": 2}})
        draft = dict(schema="antigem.services/v1", id="demo", services=[service])
        target = "/services/v1/shop/items/a1"
        request = dict(account="default", method="POST", target=target, body={"qty": 2})
        check = manage(s, "preview", expected=0, project=draft, sample=request)
        assert check["decision"]["status"] == 201
        manage(s, "activate", expected=0, project=draft, reviewed=check["review"])
        for qty, code in [("2", 404), (2, 201), (None, 400), ([], 400), ("SECRET_SENTINEL", 400)]:
            actual = call(s.data, target, s.test, "POST", dict(qty=qty), expected=code)
            if code == 201:
                assert actual == dict(id="a1", count=2)
        view = inspect(s)
        assert len(view["decisions"]) == 1 and "a1" not in str(view["decisions"])
        assert "SECRET_SENTINEL" not in str(view)
        call(s.control, ctl, dict(s.owner, **{"Content-Type": "application/json"}),
             "POST", b'{"action":"status","action":"drain"}', 400)
        assert inspect(s) == view
        assert manage(s, "drain", expected=1)["active"] is None
        s.shutdown()


def main():
    typed_body()
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        catalog = root / "empty.json"
        catalog.write_text('{"schema":"antigem.catalog/v1","models":[]}')
        ready = root / "ready.json"
        with Server(exe, "--services", "--catalog", str(catalog), "--ready", str(ready)) as s:
            exercise(s, ready)
            s.shutdown()
        assert not ready.exists()
        for args in [["--host", "0.0.0.0"], ["--allow-query-key"]]:
            p = subprocess.run([exe, "serve", "--services", *args], capture_output=True, timeout=3)
            assert p.returncode and not p.stdout
        with Server(exe) as legacy:
            call(legacy.control, ctl, legacy.owner, expected=404)
            call(legacy.data, item, legacy.test, expected=404)
            assert call(legacy.data, "/openai/v1/models", legacy.test)["data"]
            v1 = project["services"][0]["document"]
            custom = "/control/v1/custom"
            def install(source, revision):
                command = dict(action="preview", expected=revision, document=source)
                v = call(legacy.control, custom, legacy.owner, "POST", command)
                return call(legacy.control, custom, legacy.owner, "POST",
                            dict(command, action="activate", reviewed=v["review"]))
            original = install(v1, 0)["document"]
            install(dict(v1, routes=[]), 1)
            restored = call(legacy.control, custom, legacy.owner, "POST", dict(action="rollback", expected=2))
            assert original == restored["document"]
            legacy.shutdown()
    print("M50: reviewed service revisions, isolated routes, provider gate, CLI, import and lost reply passed")


if __name__ == "__main__":
    main()
