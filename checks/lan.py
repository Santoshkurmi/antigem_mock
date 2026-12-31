"""A PC and phone in a disposable, otherwise empty Linux network namespace."""
import fcntl
import http.client
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
from urllib.parse import urlsplit

from server import Server, bearer, call

exe = str(Path(sys.argv[1]).resolve())
pc, phone, outside = "192.168.50.8", "192.168.50.9", "192.0.2.12"
# Require an isolated namespace before assigning test addresses or binding a wildcard.
assert {line.split(":")[0].strip() for line in Path("/proc/net/dev").read_text().splitlines()[2:]} == {"lo"}
assert str(Path("/proc/self/ns/net").readlink()) != sys.argv[2] and sys.argv[2].startswith("net:[")
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as dev:
    for n, addr in enumerate((pc, phone, outside), 1):
        buf = struct.pack("16sh2x4s16x", f"lo:{n}".encode(), socket.AF_INET, socket.inet_aton(addr))
        fcntl.ioctl(dev, 0x8916, buf)  # SIOCSIFADDR


def blocked(url):
    with socket.socket() as s:
        s.settimeout(2)
        s.bind((phone, 0))
        assert s.connect_ex((pc, urlsplit(url).port)) != 0


def get(path, headers=None, expected=200, body=None, source=phone):
    con = http.client.HTTPConnection(pc, urlsplit(s.data).port, timeout=5, source_address=(source, 0))
    try:
        con.request("GET" if body is None else "POST", path, body, headers or {})
        resp = con.getresponse()
        assert resp.status == expected, (path, expected, resp.status)
        assert not resp.getheader("access-control-allow-origin")
        if resp.getheader("content-type", "").startswith("text/event-stream"):
            return resp.read().decode()
        return json.loads(resp.read())
    finally:
        con.close()


for host in ("localhost", "0.0.0.0:80", "example.com", "::"):
    assert subprocess.run([exe, "ui", "--host", host], capture_output=True, timeout=4).returncode == 2
with Server(exe) as s:
    blocked(s.data)
    blocked(s.control)
with Server(exe, "--host", "0.0.0.0", "--scenario", str(Path("examples/preview.yaml").resolve())) as s:
    blocked(s.control)
    assert call(s.control, "/control/v1/workspace", s.owner)["lan"] is True
    assert get("/health")["ready"]
    for path in ("/", "/control/v1/local-session", "/control/v1/workspace", "/oauth/authorize", "/mcp"):
        get(path, s.owner, 404)
    models = "/openai/v1/models"
    get(models, expected=401)
    get(models, s.owner, 401)
    get(models, {**s.test, "Origin":"http://other.test"}, 403)
    get(models, {**s.test, "Host":urlsplit(s.data).netloc}, 403)
    try:
        get("/health", source=outside)
    except (ConnectionResetError, BrokenPipeError, http.client.RemoteDisconnected):
        pass
    else:
        raise AssertionError("public address accepted")
    key = s.issue(ttl_seconds=3600, label="phone", provider="openai", scopes=["models","generate"], models=["demo-a"])
    headers = bearer(key["test"])
    assert [item["id"] for item in get(models, headers)["data"]] == ["demo-a"]
    chat = "/openai/v1/chat/completions"
    body = {"model":"demo-a", "messages":[{"role":"user","content":"Hello"}]}
    reply = get(chat, {**headers, "Content-Type":"application/json"}, body=json.dumps(body))
    assert reply["choices"][0]["message"]["content"] == "Hello, local client! 🌲"
    streamed = get(chat, {**headers, "Content-Type":"application/json"}, body=json.dumps({**body, "stream":True}))
    assert "local client!" in streamed and "data: [DONE]" in streamed
    # Agents may advertise tools even when the expected answer is plain text.
    offer = {"type":"function","function":{"name":"lookup","parameters":{"type":"object","properties":{}}}}
    agent = s.issue(ttl_seconds=600, label="agent", provider="openai",
                    scopes=["models","generate"], models=["demo-b"])
    agent_headers = {**bearer(agent["test"]), "Content-Type":"application/json"}
    streamed = get(chat, agent_headers, body=json.dumps({**body,"model":"demo-b","stream":True,"tools":[offer]}))
    assert "local client!" in streamed and "data: [DONE]" in streamed
    assert call(s.data, chat, s.test, "POST", body)["choices"]  # local tools still work
    s.shutdown()
print("LAN simulation passed with restricted test key, model discovery, chat and private Studio")
