"""Exercise the real CLI over scoped loopback. Only synthetic keys, no proxies."""
import contextlib
import http.client
import json
import os
from pathlib import Path
import selectors
import signal
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit


def bearer(key):
    return {"Authorization": "Bearer " + key}


def call(url, path, headers=None, method="GET", body=None, expected=200):
    target = urlsplit(url)
    assert target.hostname == "127.0.0.1" and target.scheme == "http"
    client = http.client.HTTPConnection(target.hostname, target.port, timeout=6)
    headers = dict(headers or {})
    if isinstance(body, dict):
        body = json.dumps(body)
        headers.setdefault("Content-Type", "application/json")
    try:
        client.request(method, path, body=body, headers=headers)
        response = client.getresponse()
        assert response.status == expected, (path.split("?")[0], response.status, expected)
        assert not response.getheader("access-control-allow-origin")
        assert response.getheader("cache-control") == "no-store"
        return json.loads(response.read())
    finally:
        client.close()


class Server:
    def __init__(self, exe, *args):
        self.temp = tempfile.TemporaryDirectory()
        self.proc = subprocess.Popen([exe, "serve", *args], cwd=self.temp.name,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            with selectors.DefaultSelector() as sel:
                sel.register(self.proc.stdout, selectors.EVENT_READ)
                assert sel.select(5), "readiness timeout"
            ready = self.proc.stdout.readline()
            assert b"mock-test-" not in ready and b"mock-owner-" not in ready
            self.info = json.loads(ready)
            assert self.info["ready"] is True
            self.path = Path(self.temp.name) / self.info["credentials"]
            assert self.path.stat().st_mode & 0o777 == 0o600
            self.keys = json.loads(self.path.read_text())
            self.data = self.info["data"]
            self.control = self.info["control"]
            self.owner = bearer(self.keys["owner"])
            self.test = bearer(self.keys["test"])
            assert self.info["instance"] == self.keys["instance"]
            assert self.data != self.control
            assert call(self.data, "/health")["instance"] == self.info["instance"]
            assert call(self.control, "/health")["instance"] == self.info["instance"]
        except BaseException:
            self.proc.kill()
            self.proc.wait()
            self.temp.cleanup()
            raise

    def issue(self, **opts):
        return call(self.control, "/control/v1/keys", self.owner, "POST", opts, 201)

    def shutdown(self):
        call(self.control, "/control/v1/shutdown", self.owner, "POST", {}, 202)
        self.stopped()

    def stopped(self):
        out, err = self.proc.communicate(timeout=4)
        assert self.proc.returncode == 0 and not out and not err
        assert not self.path.exists()
        for url in [self.data, self.control]:
            with socket.socket() as sock:
                assert sock.connect_ex(("127.0.0.1", urlsplit(url).port)) != 0

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(4)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        self.temp.cleanup()


def raw(server, request):
    target = urlsplit(server.data)
    client = socket.create_connection((target.hostname, target.port), timeout=6)
    client.sendall(request.replace("HOST", target.netloc).replace("KEY", server.keys["test"]).encode())
    return client


def check(exe):
    with Server(exe, "--credentials", "tokens.json") as a, Server(exe, "--allow-query-key") as b:
        assert a.keys["test"] != b.keys["test"]
        assert a.keys["owner"] != a.keys["test"]
        assert set(a.info) == {"ready","credentials","instance","data","control","allow_query_key"}
        assert not a.info["allow_query_key"] and b.info["allow_query_key"]
        assert a.info["instance"] != b.info["instance"]
        route = "/openai/v1/check"
        control = "/control/v1/capabilities"
        caps=call(a.control, control, a.owner)
        assert caps["offline"] and "chat_completions" in caps["features"]
        assert call(a.data, route, a.test)["key_id"] == 1
        for headers in [None, b.test, a.owner, bearer("PRIVATE_MARKER"), dict(a.test, **{"x-api-key": "x"})]:
            call(a.data, route, headers, expected=401)
        call(a.data, control, a.test, expected=404)
        call(a.control, control, a.test, expected=401)
        call(a.control, "/control/v1/shutdown", a.test, "POST", {}, 401)
        call(a.control, "/control/v1/shutdown", a.owner, "POST", "{}", 415)
        call(a.control, "/control/v1/shutdown", a.owner, "POST", {"x": 1}, 400)
        for header in [{"Origin":"https://other.invalid"}, {"Host":"other.invalid"}]:
            call(a.control, control, a.owner | header, expected=403)
        assert call(a.data, "/anthropic/v1/check", {"x-api-key":a.keys["test"]})["provider"] == "anthropic"
        gemini = "/gemini/v1beta/check"
        call(a.data, gemini, {"x-goog-api-key":a.keys["test"]})
        call(a.data, gemini + "?key=" + a.keys["test"], expected=401)
        query = gemini + "?key=" + b.keys["test"]
        call(b.data, query)
        call(b.data, query + "&key=x", expected=401)
        call(b.data, query, {"x-goog-api-key":b.keys["test"]}, expected=401)
        k = a.issue(ttl_seconds=60, provider="openai")
        call(a.data, route, bearer(k["test"]))
        call(a.data, "/anthropic/v1/check", {"x-api-key":k["test"]}, expected=403)
        call(a.control, f"/control/v1/keys/{k['id']}", a.owner, "DELETE")
        call(a.data, route, bearer(k["test"]), expected=401)
        call(a.control, "/control/v1/keys", a.owner, "POST", {"ttl_seconds":0}, 400)
        expired = a.issue(ttl_seconds=1)
        call(a.data, route, bearer(expired["test"]))
        # Read a header-only rejection before writing the refused body.
        with raw(a, "POST /openai/v1/check HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\nContent-Type: application/json\r\nContent-Length: 1048577\r\nExpect: 100-continue\r\n\r\n") as sock:
            assert sock.recv(200).startswith(b"HTTP/1.1 413")
        with contextlib.closing(http.client.HTTPConnection("127.0.0.1",urlsplit(a.control).port,timeout=5)) as client:
            client.request("POST","/control/v1/keys",iter([b"a"*4096,b"b"*4097]),
                           a.owner | {"Content-Type":"application/json"},encode_chunked=True)
            assert client.getresponse().status==413
        with raw(a, "GET /openai/v1/check HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\nAuthorization: Bearer KEY\r\n\r\n") as sock:
            assert sock.recv(200).startswith(b"HTTP/1.1 401")
        with raw(a, "GET /health HTTP/1.1\r\nHost: HOST\r\nX-Large: "+"a"*17000+"\r\n\r\n") as sock:
            assert sock.recv(200).startswith(b"HTTP/1.1 431")
        slow = ("POST /openai/v1/check HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                "Content-Type: application/json\r\nContent-Length: 100\r\n\r\n{")
        with raw(a, slow) as sock:
            assert sock.recv(200).startswith(b"HTTP/1.1 408")
        call(a.data, route, bearer(expired["test"]), expected=401)
        stats = call(a.control, "/control/v1/metrics", a.owner)
        assert stats["denied"] >= 8 and all(isinstance(v,int) for v in stats.values())
        # The second bind must fail without creating secrets or announcing readiness.
        port = urlsplit(a.control).port
        result = subprocess.run([exe,"serve","--control-port",str(port),"--credentials","other"],
                                cwd=a.temp.name,capture_output=True,timeout=5)
        assert result.returncode == 2 and result.stderr == b"bind_failed\n" and not result.stdout
        assert not (Path(a.temp.name)/"other").exists()
        original = a.path.read_bytes()
        result = subprocess.run([exe,"serve","--credentials",str(a.path)],capture_output=True,timeout=5)
        assert result.returncode == 2 and not result.stdout and a.path.read_bytes() == original
        # Interrupted handoff (no reader for readiness).
        with tempfile.TemporaryDirectory() as work:
            r,w = os.pipe()
            os.close(r)
            try:
                result = subprocess.run([exe,"serve","--credentials","temporary"],cwd=work,
                                        stdout=w,stderr=subprocess.PIPE,timeout=5)
            finally:
                os.close(w)
            assert result.returncode == 2 and result.stderr == b"output_io\n"
            assert not list(Path(work).iterdir())
        # Saturated data connections must leave control slots available.
        with contextlib.ExitStack() as all_clients:
            for _ in range(32):
                all_clients.enter_context(raw(b, slow))
            assert call(b.control, control, b.owner)["offline"]
            b.proc.send_signal(signal.SIGTERM)
            b.stopped()
        with raw(a, slow) as pending:
            time.sleep(0.05)
            a.shutdown()
            assert pending.recv(10) == b""
        print("M02: two peers, key lifecycle, confinement, admission, deadlines, interrupted startup and shutdown passed")


if __name__ == "__main__":
    check(str(Path(sys.argv[1]).resolve()))
