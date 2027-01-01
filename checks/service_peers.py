"""Independent socket clients for the loopback byte protocol fixtures."""
from copy import deepcopy
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import socket
import sys
import subprocess
import tempfile
from urllib.parse import urlsplit
import time
from server import Server,call
from services import manage,inspect,cli
from service_behavior import install

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-peers.json").read_text())
ctl="/control/v1/service-peers"
local="127.0.0.1"

def op(s,action,service="meter",status=200,expected=1,**kw):
    body=dict(action="peer_"+action,**kw)
    if action!="status":
        body.update(service=service,expected=expected)
    return call(s.control,ctl,s.owner,"POST",body,status)

def view(s,name):
    return next(v for v in op(s,"status")["listeners"] if v["service"]==name)

def until(check):
    for _ in range(200):
        if check():
            return
        time.sleep(.015)
    raise AssertionError("peer state did not settle")

def observed(s,name,event):
    return any(v["event"]==event for v in view(s,name)["events"])

def source(kind=socket.SOCK_STREAM):
    sock=socket.socket(type=kind)
    sock.bind((local,0))
    sock.settimeout(2)
    return sock

def permit(s,sock,name="meter"):
    token=op(s,"permit",name,source_port=sock.getsockname()[1])
    assert len(token["ticket"])==48 and token["ticket"] not in json.dumps(op(s,"status"))
    sock.connect((local,token["port"]))
    return token["ticket"].encode("ascii")

def exact(sock,n):
    data=b""
    while len(data)<n:
        part=sock.recv(n-len(data))
        assert part,"short reply"
        data+=part
    return data

def closed(sock):
    try:
        return sock.recv(1)==b""
    except ConnectionResetError:
        return True

def quiet(sock):
    sock.settimeout(.15)
    try:
        sock.recv(128)
        raise AssertionError("unsolicited response")
    except TimeoutError:
        pass
    finally:
        sock.settimeout(2)

def tcp(s):
    listener=op(s,"start")["listeners"][0]
    addr=(local,listener["port"])
    assert op(s,"start")["listeners"]==[listener]
    with source() as a:
        a.connect(addr)
        a.sendall(b"GET /control/v1/shutdown HTTP/1.1\r\nHost: localhost\r\n\r\n")
        assert closed(a)
    with source() as a:
        key=permit(s,a)
        a.sendall(key+b"\x00")
        until(lambda:observed(s,"meter","partial"))
        a.sendall(b"\x03\x00\x01F\x00\x03\x00\x02C")
        a.shutdown(socket.SHUT_WR)
        assert exact(a,10)==b"\x00\x03\x00\x01F\x00\x03\x00\x02C"
        assert closed(a)
    assert observed(s,"meter","half_close")
    for bad in (b"\xff\xff",b"\x00\x00",b"\x00\x03x"):
        with source() as a:
            a.sendall(permit(s,a)+bad)
            a.shutdown(socket.SHUT_WR)
            assert closed(a)
    assert observed(s,"meter","invalid")
    with source() as a:
        a.sendall(permit(s,a)+b"\x00")
        assert closed(a)
        until(lambda:observed(s,"meter","timeout"))
    frames=[dict(at_ms=0,hex="002A43",expect_fields=dict(reading=42,unit="C")),
            dict(at_ms=30,text="ABC",expect_hex="414243")]
    res=op(s,"client",packets=frames)
    assert res["passed"] and res["sent_ms"][1]>=29
    frames[0]["expect_fields"]["reading"]=43
    assert not op(s,"client",packets=frames)["passed"]
    for bad in ("nothex","+10143","041"):
        op(s,"client",status=400,packets=[dict(at_ms=0,hex=bad)])
    op(s,"client",status=400,packets=frames[::-1])
    op(s,"client",status=400,packets=[dict(at_ms=0,generate=1025)])
    op(s,"client",status=400,packets=frames,port=80)
    with source() as a, ThreadPoolExecutor() as jobs:
        a.sendall(permit(s,a)+b"\x00")
        until(lambda:view(s,"meter")["active"]==1)
        playing=jobs.submit(op,s,"client",status=404,packets=[dict(at_ms=2000,hex="002a43")])
        until(lambda:view(s,"meter")["active"]==2)
        assert op(s,"stop")["closed"]
        assert playing.result(timeout=1)["error"]["code"]=="peer_offline"
        assert closed(a)
    with socket.socket() as after:
        assert after.connect_ex(addr)!=0

def udp(s):
    name="beacon"
    op(s,"start",name)
    addr=(local,view(s,name)["port"])
    with source(socket.SOCK_DGRAM) as a,source(socket.SOCK_DGRAM) as b,source(socket.SOCK_DGRAM) as other:
        ta=permit(s,a,name)
        tb=permit(s,b,name)
        other.sendto(ta+b"unauthorized",addr)
        other.sendto(b"",addr)
        quiet(other)
        a.send(ta+b"A")
        b.send(tb+b"B")
        a.send(ta+b"a")
        assert [a.recv(64),a.recv(64)]==[b"a",b"A"]
        b.send(tb+b"b")
        assert [b.recv(64),b.recv(64)]==[b"b",b"B"]
        op(s,"permit",name,429,source_port=other.getsockname()[1])
        a.send(ta+b"lost")
        b.send(ta+b"wrong")
        a.send(ta+b"x"*1025)
        quiet(a)
        quiet(b)
        for event in ("held","reordered","loss","invalid","refused"):
            assert observed(s,name,event),event
        until(lambda:view(s,name)["active"]==0)
        a.send(ta+b"expired")
        quiet(a)
    op(s,"stop",name)
    with socket.socket(type=socket.SOCK_DGRAM) as after:
        after.bind(addr)
    assert op(s,"status")["listeners"]==[]

def variants():
    for frame,opts,packet,response in [
        ("delimiter",dict(delimiter=10),b"abc\ndef\n\n",b"ABC\nDEF\n\n"),
        ("fixed",dict(size=3),b"abcdef",b"ABCDEF"),
        ("prefix",{},b"\x03\x00abc\x00\x00",b"\x03\x00ABC\x00\x00")]:
        with Server(exe,"--services") as s:
            doc=deepcopy(project)
            doc["services"][0]["config"].update(framing=frame,fields=[],response="upper",endian="little",**opts)
            doc["services"][1]["config"].update(response="sequence")
            install(s,doc)
            op(s,"start")
            with source() as a:
                a.sendall(permit(s,a)+packet)
                assert exact(a,len(response))==response
            key=s.issue(label="default",scopes=["service"],ttl_seconds=30)["id"]
            op(s,"start","beacon",key_id=key)
            packets=[dict(at_ms=0,generate=0),dict(at_ms=1,generate=16)]
            for _ in range(2):
                res=op(s,"client","beacon",packets=packets)
                assert [v["hex"] for v in res["packets"]]==["01000000","02000000"]
            call(s.control,"/control/v1/keys/"+str(key),s.owner,"DELETE")
            until(lambda:len(op(s,"status")["listeners"])==1)
            manage(s,"drain",expected=1)
            assert not op(s,"status")["listeners"]
            manage(s,"restore",expected=2)
            assert not op(s,"status")["listeners"]

def discard(s,action,complete=True):
    url=urlsplit(s.control)
    data=json.dumps(dict(action="peer_"+action,expected=1,service="meter",key_id=1) if action=="start"
                    else dict(action="peer_stop",expected=1,service="meter")).encode()
    with socket.create_connection((url.hostname,url.port),timeout=3) as sock:
        head=(f"POST {ctl} HTTP/1.1\r\nHost: {url.netloc}\r\nConnection: close\r\n"
              f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
              f"Content-Length: {len(data)}\r\n\r\n").encode()
        sock.sendall(head+(data if complete else data[:-5]))
        if complete:
            until(lambda:bool(op(s,"status")["listeners"])==(action=="start"))
        # Never read the response. Reconcile and retry from a new connection.

def handoff():
    assert json.loads(subprocess.check_output([exe,"example","service-peers.json"]))==project
    with tempfile.TemporaryDirectory() as t:
        ready=Path(t)/"ready.json"
        with Server(exe,"--services","--require-key","--ready",str(ready)) as s:
            install(s,project)
            def cmd(action,**attrs):
                return cli(ready,"POST",ctl,json.dumps(dict(action="peer_"+action,**attrs)))
            discard(s,"start",False)
            assert not cmd("status")["listeners"]
            discard(s,"start")
            assigned=view(s,"meter")["port"]
            assert cmd("start",service="meter",expected=1)["listeners"][0]["port"]==assigned
            cmd("start",service="beacon",expected=1)
            assert len(cmd("status")["listeners"])==2
            for device in ("meter","beacon"):
                result=cmd("client",service=device,expected=1,packets=[dict(at_ms=0,hex="002a43",expect_hex="002a43")])
                assert result["passed"]
            assert cmd("stop",service="beacon",expected=1)["closed"]
            discard(s,"stop")
            assert not cmd("status")["listeners"]

def run():
    with Server(exe,"--services") as s:
        if not inspect(s)["websocket"]:
            manage(s,"preview",400,expected=0,project=project)
            op(s,"status",status=404)
            print("M57A: no realtime adapter installed, profile refused")
            return
        for field,value in [("capacity",17),("framing","datagram"),("idle_ms",0),("host","0.0.0.0"),("reverse_pairs",True)]:
            invalid=deepcopy(project)
            invalid["services"][0]["config"][field]=value
            manage(s,"preview",400,expected=0,project=invalid)
        doc=deepcopy(project)
        doc["services"][0]["config"].update(idle_ms=450)
        doc["services"][1]["config"].update(capacity=2,idle_ms=900,reverse_pairs=True,lose_every=3)
        install(s,doc)
        assert not op(s,"status")["listeners"]
        call(s.control,ctl,s.test,"POST",dict(action="peer_status"),401)
        op(s,"start",status=409,expected=0)
        op(s,"start",status=403,key_id=9999)
        tcp(s)
        udp(s)
    variants()
    handoff()
    print("M57A: independent TCP and UDP, framing, expiry, interruption, scoped permits and recovery passed")

if __name__=="__main__":
    run()
