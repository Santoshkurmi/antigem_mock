"""Test portable archives via independent inputs, CLI and loopback control."""
from copy import deepcopy
import hashlib
import http.client
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit

from server import Server, call, bearer
from chat import sample, chat_path

exe = str(Path(sys.argv[1]).resolve())
source = Path("examples/conversation.recording.json")
example = Path("examples/conversation.pack.json")
endpoint = "/control/v1/packs"


def cli(*args, code=0):
    p = subprocess.run([exe, "pack", *args], capture_output=True, timeout=5)
    assert b"SECRET_SENTINEL" not in p.stdout+p.stderr and b"PRIVATE_MARKER" not in p.stdout+p.stderr
    assert p.returncode == code if code is not None else p.returncode != 0, (p.returncode,p.stderr[:70])
    if p.stdout:
        return json.loads(p.stdout)


def sha(data):
    return hashlib.sha256(json.dumps(data,sort_keys=True,separators=(",",":"),ensure_ascii=False).encode()).hexdigest()


def archives(d):
    other=d/"other"
    raw=d/"source"
    sealed=d/"sealed"
    review=cli("review",source)
    assert review["exportable"] and len(review["removed"])==3
    assert review["recording"]["turns"][1]["previous"]=="turn_1"
    cli("seal",source,"--out",sealed,code=None)
    assert not sealed.exists()
    info=cli("seal",source,"--reviewed","--out",sealed)
    assert sealed.read_bytes()==example.read_bytes() and sealed.stat().st_mode & 0o777==0o600
    cli("seal",source,"--reviewed","--out",sealed,code=None)
    p=json.loads(example.read_text())
    assert info["checksum"]==sha(p["manifest"]) and p["manifest"]["turns_sha256"]==sha(p["turns"])
    assert cli("rules",sealed)==p["rules"]
    report=cli("run",sealed)
    assert report["pass"] and report["effects"]==0 and not report["network"]
    assert report["digest"]=="9ca04763c02b260455c60f5b15350f716628ee3e46aaedbf214f7f2ab8eec552"
    assert cli("branch",sealed,"2")["turns"]==p["turns"][:2]
    cli("branch",sealed,"0",code=None)
    view=review["recording"]
    view["turns"][1]["parts"]=["The order is ready for pickup."]
    raw.write_text(json.dumps(view))
    cli("seal",raw,"--reviewed","--out",other)
    assert cli("compare",sealed,other)["match"]
    assert cli("compare",sealed,other,"--strict",code=1)["first"]=={"index":1,"field":"segments"}
    view["turns"][1]["expected"]["text"]="deliberately wrong"
    failure=d/"failure"
    raw.write_text(json.dumps(view))
    cli("seal",raw,"--reviewed","--out",failure)
    assert cli("run",failure,code=1)["failures"]==["turn_2"]
    cli("minimize",failure,"turn_1","--out",d/"impossible",code=None)
    reduced=d/"small"
    assert cli("minimize",failure,"turn_2","--out",reduced)["turns"]==2
    assert cli("run",reduced,code=1)["failures"]==["turn_2"]
    original=json.loads(source.read_text())
    legacy={"schema":"antigem.recording/v0","requests":original["turns"],"artifacts":original["artifacts"]}
    row=legacy["requests"][0]
    for key in ["headers","query","body","derived","file","credentials"]:
        row[key]={"x":"PRIVATE_MARKER"}
    raw.write_text(json.dumps(legacy))
    assert len(cli("review",raw)["removed"])==9
    row["request"]["messages"][0]["content"]="SECRET_SENTINEL"
    raw.write_text(json.dumps(legacy))
    assert cli("review",raw,code=1)["unresolved"]==["/turns/0/prompt"]
    cli("seal",raw,"--reviewed","--out",d/"denied",code=None)
    assert not (d/"denied").exists()
    a=deepcopy(p)
    a["artifacts"].pop()
    raw.write_text(json.dumps(a))
    assert cli("inspect",raw)["read_only"]
    for action in ("run","rules"):
        cli(action,raw,code=None)
    for key,value in [("schema","antigem.pack/v999"),("checksum","0"*64),("symlink","target")]:
        raw.write_text(json.dumps(p|{key:value}))
        cli("inspect",raw,code=None)
    for key,value in [("kind","symlink"),("name","/root.txt"),("name","../a.txt"),("name","a.exe"),
                      ("name","a.zip"),("content","#! /bin/sh"),("content","x"*8193),("content","SECRET_SENTINEL")]:
        a=deepcopy(p)
        a["artifacts"][0][key]=value
        raw.write_text(json.dumps(a))
        cli("inspect",raw,code=None)
    for bad in [b"\x1f\x8b",b'{"schema":1,"schema":1}',sealed.read_bytes()[:-15],b" "*1048577]:
        raw.write_bytes(bad)
        cli("inspect",raw,code=None)
    link=d/"link"
    link.symlink_to(raw)
    cli("inspect",link,code=None)
    assert sealed.read_bytes()==example.read_bytes()


def action(s,op,expected=200,**params):
    return call(s.control,endpoint,s.owner,"POST",dict(action=op,**params),expected)


def observe(s,marked):
    get=lambda:call(s.control,endpoint,s.owner)
    def stream(text):
        c=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=5)
        body={"model":"demo-a","messages":[{"role":"user","content":text}],"stream":True}
        c.request("POST",chat_path,json.dumps(body),marked|{"Content-Type":"application/json"})
        r=c.getresponse()
        assert r.status==200
        return c,r
    call(s.data,chat_path,marked,"POST",sample)
    assert not get()["active"] and get()["turns"]==0
    action(s,"start",400,seconds=0)
    assert action(s,"start",seconds=60)["active"]
    action(s,"start",400,seconds=60)
    call(s.data,chat_path,s.test,"POST",sample)
    assert get()["turns"]==0
    call(s.data,chat_path,marked,"POST",sample)
    assert get()["turns"]==1,get()
    c,r=stream("Hello")
    assert b"[DONE]" in r.read()
    c.close()
    assert get()["turns"]==2
    call(s.data,chat_path,marked|{"x-mock-run":"separate"},"POST",sample)
    cap=action(s,"captured")
    assert cap["exportable"] and s.keys["test"] not in json.dumps(cap)
    rows=cap["recording"]["turns"]
    assert [row["previous"] for row in rows]==[None,"turn_1",None]
    assert rows[0]["parts"]==["Hello, local client! 🌲"] and len(rows[1]["parts"])>=2
    assert rows[0]["expected"]==rows[1]["expected"]
    pack=action(s,"seal",source=cap["recording"],reviewed=True)
    assert action(s,"run",pack=pack)["pass"]
    c,r=stream("Interrupt")
    try:r.read()
    except http.client.IncompleteRead:pass
    else:raise AssertionError("unobserved interruption")
    c.close()
    assert get()["turns"]==3 and get()["rejected"]==1,get()
    c,r=stream("Hello")
    action(s,"clear")
    r.read()
    c.close()
    assert not get()["active"] and get()["turns"]==0
    action(s,"start",seconds=1)
    call(s.data,chat_path,marked,"POST",sample)
    assert get()["turns"]==1
    time.sleep(1.08)
    assert get()["turns"]==0 and not get()["active"]
    action(s,"captured",400)

def control(s):
    call(s.control,endpoint,s.test,"POST",{},401)
    viewer=bearer(call(s.control,"/control/v1/viewers",s.owner,"POST",{"action":"create","seconds":30},201)["viewer"])
    call(s.control,endpoint,viewer,expected=403)
    call(s.control,endpoint,viewer,"POST",{"action":"example"},403)
    state=lambda:call(s.control,"/control/v1/scenario",s.owner)
    before=state()
    v=action(s,"example")
    action(s,"seal",400,source=v,reviewed=False)
    p=action(s,"seal",source=v,reviewed=True)
    assert p==json.loads(example.read_text())
    assert action(s,"inspect",pack=p)==cli("inspect",example)
    assert action(s,"rules",pack=p)==cli("rules",example)
    assert action(s,"run",pack=p)==cli("run",example)
    assert action(s,"compare",pack=p,other=p,strict=True)["match"]
    assert action(s,"branch",pack=p,through=1)["turns"]==p["turns"][:1]
    v["turns"][0]["response"]="SECRET_SENTINEL"
    v["turns"][1].pop("previous")
    redacted=action(s,"review",source=v)
    assert "SECRET_SENTINEL" not in json.dumps(redacted) and not redacted["exportable"]
    action(s,"seal",400,source=redacted["recording"],reviewed=True)
    for cap in ["network","host_files","shell","plugins"]:
        q=deepcopy(p)
        q["manifest"]["capabilities"].append(cap)
        q["checksum"]=sha(q["manifest"])
        assert action(s,"run",400,pack=q)["error"]["code"]=="capability_denied"
    for _ in range(18):action(s,"inspect",400,pack={"schema":"SECRET_SENTINEL"})
    status=call(s.control,endpoint,s.owner)
    assert len(status["quarantine"])==16 and "SECRET_SENTINEL" not in json.dumps(status)
    assert not action(s,"dismiss")["quarantine"] and state()==before
    observe(s,s.test|{"x-mock-synthetic":"true"})
    assert call(s.data,chat_path,s.test,"POST",sample)["object"]=="chat.completion"
    s.shutdown()


with tempfile.TemporaryDirectory() as temp:
    archives(Path(temp))
with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as server:
    control(server)
print("M27: offline pack, checksums, causal replay, migration, consent, SSE, interrupted capture, expiry, quarantine and denials passed")
