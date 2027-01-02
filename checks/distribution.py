"""Exercise the installed executable from an empty directory with updates offline."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

exe = Path(sys.argv[1]).resolve()
root = Path.cwd()
version = json.loads(Path("version.json").read_bytes())["version"]
pages = Path("release/documents.txt").read_text().splitlines()
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def invoke(*args, reject=False, data=None):
    done = subprocess.run([exe, *args], env=env, cwd=work, input=data,
                          capture_output=True, timeout=20)
    assert bool(done.returncode) == reject, (args[:3], done.returncode, done.stderr[:200])
    return done.stdout


def docs():
    full = json.loads(invoke("docs","list","--json"))
    assert full["version"] == version and [p["path"] for p in full["pages"]] == pages
    for name in pages:
        assert invoke("docs", "get", name) == (root/name).read_bytes(), name
    assert json.loads(invoke("docs","search","scenario","--json"))["matches"]
    assert invoke("docs","quick_start") == (root/"docs/quick_start.md").read_bytes()
    invoke("docs","../../Cargo.toml",reject=True)
    invoke("docs","search","",reject=True)
    samples = invoke("example").decode().splitlines()
    assert samples == Path("release/examples.txt").read_text().splitlines()
    for name in samples:
        assert invoke("example",name) == (root/name).read_bytes()
    invoke("example","../Cargo.toml",reject=True)
    for name in ["hello.json","hello-request.json","join.graph.json","suite.json","conversation.pack.json"]:
        (work/name).write_bytes(invoke("example", name))
    invoke("validate","hello.json")
    assert b"greet" in invoke("explain","hello.json","--request","hello-request.json")
    invoke("graph","join.graph.json")
    invoke("test","dry-run","suite.json","conversation.pack.json")
    invoke("test","run","suite.json","conversation.pack.json","--format","text")


def mcp():
    init = dict(protocolVersion="2025-11-25", clientInfo=dict(name="reader",version="1"),capabilities={})
    messages = [(1,"initialize",init), (None,"notifications/initialized",{}),
                (2,"resources/list",{}), (3,"resources/read",dict(uri="mock://docs/docs/quick_start.md")),
                (4,"resources/read",dict(uri="mock://docs/../Cargo.toml")), (5,"tools/list",{})]
    data = b"".join((json.dumps(dict(jsonrpc="2.0",method=m,params=p,**({"id":n} if n else {})))+"\n").encode()
                    for n,m,p in messages)
    answers = {doc["id"]:doc for doc in map(json.loads,invoke("mcp","--stdio","--docs",data=data).splitlines())}
    assert answers[1]["result"]["protocolVersion"] == init["protocolVersion"]
    assert any(r["uri"].startswith("mock://docs/") for r in answers[2]["result"]["resources"])
    assert answers[3]["result"]["contents"][0]["text"].encode() == (root/"docs/quick_start.md").read_bytes()
    assert "error" in answers[4] and answers[5]["result"]["tools"]


def connect(info, status=200, **headers):
    extra = {"Origin":info["control"], "Sec-Fetch-Site":"same-origin", "X-Antigem-Studio":"connect"}
    req = urllib.request.Request(info["control"]+"/control/v1/local-session",
                                 headers={**extra, **headers}, method="POST")
    try:
        with opener.open(req,timeout=5) as response:
            assert response.status == status
            return json.load(response)
    except urllib.error.HTTPError as error:
        assert error.code == status


def personal():
    invoke("ask", "Hello", reject=True)
    proc = subprocess.Popen([exe,"ui"],env=env,cwd=work,stdout=subprocess.PIPE)
    try:
        info = json.loads(proc.stdout.readline())
        home = work/".antigem_mock"
        secret = Path(info["credentials"])
        ready = home/(info["instance"]+".ready.json")
        assert secret.parent == home and json.loads(ready.read_bytes()) == info
        if os.name == "posix":
            assert all(p.stat().st_mode & 0o077 == 0 for p in (home, ready, secret))
        owner = json.loads(secret.read_bytes())["owner"]
        for extra in [{"Origin":"https://external.invalid"}, {"Sec-Fetch-Site":"cross-site"},
                      {"X-Antigem-Studio":"bad"}, {"Cookie":"bad"}, {"Authorization":"Bearer "+owner}]:
            connect(info, 403, **extra)
        session = connect(info)["session"]
        assert session.startswith("mock-studio-") and session != owner
        assert b"Hello, local client!" in invoke("ask","Hello")
        assert json.loads(invoke("ask","Hello","--json"))["model"] == "demo-a"
        assert json.loads(invoke("api","GET","/control/v1/workspace"))["lan"] is False
        collision = home/("instance-" + "a"*48 + ".ready.json")
        collision.write_bytes(b"{}")
        invoke("ask","Hello",reject=True)
        invoke("ask",ready,"Hello")
        collision.unlink()
        invoke("api","POST","/control/v1/try-chat",'{"model":"demo-a","key_id":0,"prompt":"Hello"}',reject=True)
        invoke("api","POST","/control/v1/viewers",'{"action":"create","seconds":30}')
        assert connect(info) is None
        invoke("api","POST","/control/v1/shutdown")
        assert proc.wait(timeout=8) == 0 and not list(home.iterdir())
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def services():
    # Exercise the second documented entry point using only installed content.
    ready = work/"api-ready.json"
    with subprocess.Popen([exe,"ui","--services","--require-key","--ready",ready],
                          env=env,cwd=work,stdout=subprocess.PIPE) as proc:
        try:
            info = json.loads(proc.stdout.readline())
            assert info == json.loads(ready.read_bytes())
            route = "/control/v1/services"
            state = json.loads(invoke("api",ready,"GET",route))
            assert state["websocket"] and state["revision"] == 0
            sample = dict(method="GET", target="/services/v1/inventory/items/p2?region=north",
                          account="default")
            request = dict(action="preview",expected=0,project=json.loads(invoke("example","services.json")),
                           sample=sample)
            preview = json.loads(invoke("api",ready,"POST",route,"-",data=json.dumps(request).encode()))
            assert preview["decision"]["route"] == "lookup"
            assert json.loads(invoke("api",ready,"GET",route))["revision"] == 0
            invoke("api",ready,"POST","/control/v1/shutdown")
            assert proc.wait(timeout=8) == 0 and not ready.exists()
        finally:
            if proc.poll() is None:
                proc.kill()


def studio():
    ready = work/"ready.json"
    ready.write_bytes(b"existing")
    invoke("ui","--ready",ready,reject=True)
    assert ready.read_bytes() == b"existing"
    ready.unlink()
    proc = subprocess.Popen([exe,"ui","--require-key","--ready",ready],env=env,cwd=work,stdout=subprocess.PIPE)
    try:
        line = proc.stdout.readline()
        assert line, ("no ready record", proc.poll())
        info = json.loads(line)
        assert connect(info) is None
        assert info == json.loads(ready.read_bytes()) and "mock-owner-" not in line.decode()
        secret = Path(info["credentials"])
        if os.name == "posix":
            assert all((p.stat().st_mode & 0o077) == 0 for p in (secret, ready))
        for asset in ("", "studio.js", "studio.css"):
            with opener.open(info["control"]+"/"+asset,timeout=5) as r:
                assert r.status == 200 and len(r.read()) > 100
        assert "Hello, local client!" in invoke("ask",ready,"Hello").decode()
        assert b"rate_limit_exceeded" in invoke("ask",ready,"Throttle",reject=True)
        assert b"Retry accepted." in invoke("ask",ready,"Throttle","--json")
        assert json.loads(invoke("api",ready,"GET","/control/v1/workspace"))["role"] == "owner"
        assert json.loads(invoke("api",ready,"GET","/control/v1/updates"))["disabled"]
        invoke("api",ready,"POST","/control/v1/updates",'{"action":"on"}',reject=True)
        invoke("api",ready,"GET","//example.com/",reject=True)
        invoke("api",ready,"POST","/control/v1/shutdown")
        assert proc.wait(timeout=8) == 0
        assert not ready.exists() and not secret.exists()
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


with tempfile.TemporaryDirectory() as directory:
    work = Path(directory)
    env = os.environ.copy()
    env.update(HOME=directory, USERPROFILE=directory, XDG_CONFIG_HOME=directory, LOCALAPPDATA=directory,ANTIGEM_NO_UPDATE="1")
    identity = invoke("--version").decode().split()
    assert identity[1] == version and (len(sys.argv) == 2 or identity[2] == sys.argv[2])
    docs()
    mcp()
    for mode in ["on","notify","off"]:
        assert json.loads(invoke("update","auto",mode))["mode"] == mode
        assert json.loads(invoke("update","status"))["mode"] == mode
    invoke("update","auto","invalid",reject=True)
    invoke("update","check",reject=True)
    invoke("update",reject=True)
    personal()
    studio()
    services()
    print(f"{identity[2]} v{version} • {len(pages)} pages, MCP, standalone Studio, API preview, chat retry and offline controls passed")
