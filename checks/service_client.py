"""Independent HTTP wire recorder and socket reconnect checks for the local client."""
import base64
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from threading import Thread
import time
from server import Server, call

EXE = str(Path(sys.argv[1]).resolve())
PATH = "/control/v1/service-client"
ROUTES = "/control/v1/services"
OBSERVED = []
BINARY = bytes(range(256)) * 12
SAMPLE = dict(method="GET", url="/services/v1/inventory/items/{id}",
              path={"id": "{{sku}}"}, variables={"sku": "p2"}, query=[["region", "north"]])


class Echo(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        data = self.rfile.read(int(self.headers.get("content-length", 0)))
        OBSERVED.append((self.path, self.command, self.headers, data))
        if self.path == "/lost":
            self.connection.shutdown(socket.SHUT_RDWR)
            return
        self.send_response({"/denied": 422, "/redirect": 307}.get(self.path, 200))
        if self.path == "/redirect":
            self.send_header("Location", "https://dest.invalid/next")
        self.send_header("X-Fixture-View", "shown")
        self.send_header("X-Other", "masked")
        self.send_header("Set-Cookie", "sid=testing-only; Path=/")
        self.send_header("Content-Type", self.headers.get("content-type", "application/json"))
        try:
            if self.path in ("/slow", "/stream"):
                self.send_header("Transfer-Encoding", "chunked")
                self.end_headers()
                for piece in (b"abc", b"def", b"ghi"):
                    self.wfile.write(b"3\r\n" + piece + b"\r\n")
                    self.wfile.flush()
                    time.sleep(.035 if self.path == "/stream" else .6)
                self.wfile.write(b"0\r\n\r\n")
                return
            body = {"/bad": b'{"unterminated":', "/secret": b'{"password":"opaque"}',
                    "/large": b"!" * 300000, "/denied": b'{"error":"invalid"}',
                    "/cookie": b"testing-only", "/partial": b"half", "/reflect": self.headers.get("authorization", "").encode()}.get(self.path, data)
            self.send_header("Content-Length", str(len(body) + (10 if self.path == "/partial" else 0)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    do_HEAD = do_POST = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = do_GET


def client(s, action, status=200, **args):
    return call(s.control, PATH, s.owner, "POST", dict(action="client_" + action, **args), status)


def wait(read, predicate):
    for _ in range(250):
        value = read()
        if predicate(value):
            return value
        time.sleep(.01)
    raise AssertionError("client state did not settle")


def send(s, req):
    job = client(s, "send", request=req)
    return wait(lambda: client(s, "result", id=job["id"]), lambda row: row["state"] != "pending")


def raw(row):
    return base64.b64decode(row["base64"], validate=True)


def activate(s):
    project = json.loads(Path("examples/services.json").read_text())
    if client(s, "history")["websocket"]:
        project["services"] += json.loads(Path("examples/service-sockets.json").read_text())["services"]
    trial = call(s.control, ROUTES, s.owner, "POST", dict(action="preview", expected=0, project=project))
    call(s.control, ROUTES, s.owner, "POST", dict(action="activate", expected=0, project=project, reviewed=trial["review"]))


def sockets(s):
    req = dict(method="GET", url="/services/v1/updates/events")
    options = dict(request=req, protocol="shop-v1")
    assert client(s, "ws_preview", **options)["url"] == s.data.replace("http:", "ws:") + req["url"]
    client(s, "ws_open", 403, request=dict(method="GET", url="ws://invalid.invalid/ws"), protocol="shop-v1")
    wrong = client(s, "ws_open", request=req, protocol="wrong")
    wait(lambda: client(s, "ws_state", id=wrong["id"]), lambda v: v["state"] == "client_connection")
    sid = client(s, "ws_open", **options)["id"]

    def read(**kwargs):
        return client(s, "ws_state", id=sid, **kwargs)

    def incoming(marker):
        return wait(lambda: read(direction="in", filter=marker), lambda v: len(v["messages"]) > 0)["messages"][-1]

    incoming("connected")
    client(s, "ws_send", id=sid, text="hello")
    assert incoming("welcome")["text"] == "welcome"
    client(s, "ws_pause", id=sid, paused=True)
    wait(read, lambda v: v["paused"])
    b64 = base64.b64encode(BINARY).decode()
    client(s, "ws_send", id=sid, base64=b64)
    wait(lambda: read(direction="out"), lambda r: len(r["messages"]) == 2)
    assert not client(s, "ws_assert", id=sid, base64=b64)["passed"]
    client(s, "ws_pause", id=sid, paused=False)
    assert incoming(b64[:20])["base64"] == b64
    assert client(s, "ws_assert", id=sid, base64=b64)["passed"]
    assert not client(s, "ws_assert", id=sid, contains="wrong")["passed"]
    client(s, "ws_send", id=sid, text=json.dumps({"op": "subscribe", "room": "orders"}))
    incoming("subscribed")
    assert client(s, "ws_assert", id=sid, equals={"type": "subscribed", "room": "orders"})["passed"]
    client(s, "ws_send", id=sid, text=json.dumps(dict(op="publish", event="status", id="single",
                                                       room="orders", data={"state": "paid"})))
    event = json.loads(incoming("paid")["text"])
    client(s, "ws_close", id=sid)
    wait(read, lambda r: r["state"] == "closed")
    status = lambda: call(s.control, ROUTES, s.owner, "POST", dict(action="socket_status"))
    wait(status, lambda v: not v["sessions"][0]["connected"])
    sid = client(s, "ws_reconnect", id=sid, resume=True)["id"]
    incoming("resumed")
    assert json.loads(incoming("paid")["text"]) == event
    client(s, "ws_send", id=sid, text=json.dumps({"op": "ack", "sequence": event["sequence"]}))
    wait(read, lambda r: r["acked"] == event["sequence"])
    client(s, "clear")
    client(s, "ws_state", 404, id=sid)
    wait(status, lambda v: not v["sessions"][0]["connected"])


def delegate(s, peer):
    def operator(command, status=200, **args):
        return call(s.control, "/control/v1/service-operators", s.owner, "POST", dict(command=command, **args), status)

    def allow(review):
        grant = operator("grant", expected=operator("status")["revision"], name="case",
                         scopes=["read", "test", "state"], ttl_seconds=60, calls=30, review=review)
        return dict(name="case", generation=grant["revision"])

    grant = allow(True)
    operation = dict(action="client_send", request=dict(SAMPLE, cookies=[["theme", "hidden-value"]]))
    operator("invoke", 409, **grant, operation=operation)
    status = operator("status")
    proposal = status["grants"][0]["pending"]
    assert proposal["operation"]["target"].endswith("/items/p2?region=north")
    assert "hidden-value" not in str(status)
    operator("approve", expected=status["revision"], name="case", digest=proposal["digest"])
    job = operator("invoke", **grant, operation=operation)
    operator("invoke", 409, **grant, operation=operation)
    assert job["id"] == 1
    grant = allow(False)
    operator("invoke", 404, **grant, operation=dict(action="client_result", id=job["id"]))
    operator("invoke", 403, **grant, operation=dict(action="client_send", request=dict(method="GET", url=peer + "/")))
    assert operator("invoke", **grant, operation=dict(action="client_history"))["peer"] is None
    if client(s, "history")["websocket"]:
        opened = operator("invoke", **grant, operation=dict(action="client_ws_open", protocol="shop-v1",
                          request=dict(method="GET", url="/services/v1/updates/events")))
        wait(lambda: operator("invoke", **grant, operation=dict(action="client_ws_state", id=opened["id"])),
             lambda v: v["state"] == "open")
    operator("revoke", expected=operator("status")["revision"], name="case")
    operator("invoke", 403, **grant, operation=dict(action="client_history"))
    if client(s, "history")["websocket"]:
        wait(lambda: call(s.control, ROUTES, s.owner, "POST", dict(action="socket_status")),
             lambda v: all(not entry["connected"] for entry in v["sessions"]))


def exercise(s, peer, ready):
    activate(s)
    call(s.control, PATH, s.test, "POST", dict(action="client_history"), 401)
    call(s.data, PATH, s.test, "POST", dict(action="client_history"), 404)
    assert json.loads(raw(send(s, SAMPLE))) == {"item": "p2", "available": True}
    cmd = json.dumps(dict(action="client_preview", request=SAMPLE))
    result = json.loads(subprocess.check_output([EXE, "api", str(ready), "POST", PATH, "-"], input=cmd.encode()))
    assert result == client(s, "preview", request=SAMPLE)
    assert result["url"] == s.data + "/services/v1/inventory/items/p2?region=north"
    for candidate in [s.control + "/control/v1/keys", "//invalid/path", "/control/v1/services",
                      "http://localhost:42/a", "http://127.0.0.1:0/x", peer + "/x?%74oken=x",
                      peer.replace("http:", "https:") + "/x", "http://127.0.0.1:1/p", peer + "/bad#frag"]:
        client(s, "send", 403, request=dict(method="GET", url=candidate))
    client(s, "send", 403, request=dict(method="GET", url=peer + "/", key_id=1))
    client(s, "send", 403, request=dict(method="GET", url=peer + "/", headers=[["Host", "else"]]))
    client(s, "send", 400, request=dict(SAMPLE, variables={}))
    custom = s.issue(label="default", scopes=["custom"], ttl_seconds=90)
    client(s, "send", 403, request=dict(SAMPLE, key_id=custom["id"]))
    client(s,"send",400,request=dict(SAMPLE,auth={"kind":"bearer","value":""}))
    client(s,"send",413,request=dict(method="GET",url=peer+"/"+"{v}"*2048,path={"v":"!"*4096}))
    assert not OBSERVED
    form = dict(method="POST", url=peer + "/store/{id}", path={"id": "{{name}}"}, variables={"name": "A&B+ 5"},
                query=[["tag", "first"], ["tag", "{{name}}"]], headers=[["X-Line", "a"], ["X-Line", "b"]],
                cookies=[["jar", "opaque-session"]], auth={"kind": "basic", "username": "user42", "password": "private-pass"},
                body=dict(kind="form", fields=[["item", "{{name}}"], ["item", "é"]]), keep=True)
    preview = client(s, "preview", request=form)
    first = send(s, form)
    path, method, headers, data = OBSERVED[-1]
    assert path == preview["target"] == "/store/A%26B%2B%205?tag=first&tag=A%26B%2B%205"
    assert method == "POST" and headers.get_all("X-Line") == ["a", "b"]
    assert headers["content-type"] == preview["media"] == "application/x-www-form-urlencoded"
    assert headers["cookie"] == "jar=opaque-session" and base64.b64decode(headers["authorization"][6:]) == b"user42:private-pass"
    assert raw(first) == data == b"item=A%26B%2B+5&item=%C3%A9"
    assert first["bytes"] == len(data) == preview["bytes"]
    assert first["cookies"] == ["sid"] and ["x-fixture-view", "shown"] in first["headers"]
    assert ["x-other", "[redacted]"] in first["headers"]
    assert first["timing_us"]["first_data"] <= first["elapsed_us"]
    for token in ("opaque-session", "user42", "private-pass", "testing-only", "masked", headers["authorization"]):
        assert token not in str([first, preview, client(s, "history")])
    data64 = base64.b64encode(BINARY).decode()
    second = send(s, dict(form, body=dict(kind="binary", media="application/octet-stream", base64=data64)))
    assert raw(second) == BINARY == OBSERVED[-1][3]
    assert client(s, "compare", first=first["id"], second=second["id"])["first_byte"] == 0
    assert client(s, "compare", first=second["id"], second=second["id"])["same_body"]
    multi = dict(kind="multipart", parts=[dict(name="title", value="{{name}}"),
                                           dict(name="file", filename="demo.dat", media="application/octet-stream", base64=data64)])
    wire = raw(send(s, dict(form, body=multi)))
    assert wire == OBSERVED[-1][3] and wire.count(b"Content-Disposition") == 2 and BINARY in wire and b"A&B+ 5" in wire
    for verb in ("HEAD", "OPTIONS", "GET", "DELETE", "PUT", "PATCH"):
        r = send(s, dict(method=verb, url=peer + "/simple"))
        assert r["status"] == 200 and OBSERVED[-1][1] == verb
    value = send(s, dict(form, body=dict(kind="json", value={"buyer": "{{name}}"}), keep=False))
    assert json.loads(raw(value)) == {"buyer": "A&B+ 5"}
    assert "base64" not in client(s, "result", id=value["id"])
    assert raw(send(s, dict(form, body=dict(kind="raw", media="text/xml", value="<a>{{name}}</a>")))) == b"<a>A&B+ 5</a>"

    def get(path, **params):
        return send(s, dict(method="GET", url=peer + path, **params))

    assert raw(get("/bad")) == b'{"unterminated":'
    assert get("/denied")["status"] == 422
    assert get("/redirect")["status"] == 307 and OBSERVED[-1][0] == "/redirect"
    partial = get("/partial")
    assert partial["state"] == "interrupted" and raw(partial) == b"half"
    stream = get("/stream")
    assert raw(stream) == b"abcdefghi" and stream["chunks"] >= 2
    large = get("/large")
    assert large["state"] == "truncated" and len(raw(large)) == 262144
    assert get("/slow", timeout_ms=70)["state"] == "timeout"
    assert send(s, dict(method="POST", url=peer + "/lost"))["state"] == "client_connection"
    assert sum(row[0] == "/lost" for row in OBSERVED) == 1
    for hidden in [get("/cookie", keep=True), get("/secret", keep=True), get("/reflect", auth={"kind": "bearer", "value": "private-opaque"})]:
        assert hidden["redacted"] and "base64" not in hidden
    assert "opaque" not in str(client(s, "history"))
    for action in ("cancel", "clear"):
        req = client(s, "send", request=dict(method="GET", url=peer + "/slow"))
        state = wait(lambda: client(s, "result", id=req["id"]), lambda v: v["progress"]["bytes"] > 0)
        assert state["state"] == "pending"
        if action == "cancel":
            assert client(s, "cancel", id=req["id"])["state"] == "cancelled"
        else:
            client(s, "clear")
            client(s, "result", 404, id=req["id"])
    history = client(s, "history")
    assert history["entries"] == history["running"] == []
    if history["websocket"]:
        sockets(s)
    else:
        client(s, "ws_open", 400, request=SAMPLE, protocol="shop-v1")
    delegate(s, peer)
    assert send(s, SAMPLE)["status"] == 200
    print("M54: wire equality, denial, timeouts, loss, privacy, cancellation and cleanup passed, realtime =", history["websocket"])


if __name__ == "__main__":
    with Server(EXE) as legacy:
        client(legacy, "history", 404)
    with ThreadingHTTPServer(("127.0.0.1", 0), Echo) as http, tempfile.TemporaryDirectory() as tmp:
        server_thread = Thread(target=http.serve_forever, daemon=True)
        server_thread.start()
        try:
            port = str(http.server_address[1])
            ready = Path(tmp) / "ready.json"
            with Server(EXE,"--services","--client-peer",port) as limited:
                req=dict(method="GET",url="http://127.0.0.1:"+port+"/read",keep=True)
                client(limited,"send",403,request=req)
                assert not client(limited,"history")["peer_capture"]
                if client(limited,"history")["websocket"]:
                    client(limited,"ws_open",403,request=dict(req,keep=False,url="ws://127.0.0.1:"+port+"/ws"),protocol="test")
            with Server(EXE, "--services", "--client-peer", port, "--client-peer-capture", "--ready", str(ready)) as service:
                exercise(service, "http://127.0.0.1:" + port, ready)
        finally:
            http.shutdown()
            server_thread.join()
