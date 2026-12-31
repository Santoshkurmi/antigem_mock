"""Raw Engine.IO readers for conditions a cooperating library cannot produce."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
import os
from pathlib import Path
import struct
import sys
import time
from urllib.parse import urlsplit
from server import Server,bearer,call
from services import manage,inspect
from service_client import wait
from service_behavior import install
from duplex import WS

exe=str(Path(sys.argv[1]).resolve())
root="/services/v1/events/socket.io/?"
poll=root+"EIO=4&transport=polling"
ws=root+"EIO=4&transport=websocket"
profile=json.loads(Path("examples/service-socketio.json").read_bytes())
ctl="/control/v1/service-io"


def command(s,action,code=200,**args):
    return call(s.control,ctl,s.owner,"POST",dict(action="io_"+action,**args),code)


def state(s):
    return command(s,"status")


def control(s,op,**args):
    return command(s,"control",expected=1,service="events",op=op,**args)


def polling_wire(s,path=poll,data=None,code=200,key=None):
    target=urlsplit(s.data)
    c=http.client.HTTPConnection(target.hostname,target.port,timeout=5)
    try:
        h=dict(s.test if key is None else key)
        if data is not None:
            h["Content-Type"]="text/plain;charset=UTF-8"
        c.request("POST" if data is not None else "GET",path,data,h)
        r=c.getresponse()
        raw=r.read().decode()
        assert r.status==code and r.getheader("cache-control")=="no-store",(r.status,code,raw[:42])
        return raw
    finally:
        c.close()


class Socket(WS):
    def text(self,text):
        body=text.encode()
        mask=os.urandom(4)
        size=len(body)
        length=bytes([128+size]) if size<126 else struct.pack(">BH",254,size)
        self.socket.sendall(bytes([129])+length+mask+bytes(b^mask[i%4] for i,b in enumerate(body)))

    def packet(self):
        h=self.input.read(2)
        if not h or h[0]==136:
            return None
        assert h[0]==129 and h[1]<127
        n=h[1] if h[1]<126 else struct.unpack(">H",self.input.read(2))[0]
        return self.input.read(n).decode()


def new(s):
    packet=polling_wire(s)
    assert packet.startswith("0")
    open=json.loads(packet[1:])
    assert open["maxPayload"]==65536 and open["upgrades"]==["websocket"]
    return open["sid"]


def polling(s):
    for target in [root+"EIO=3&transport=polling",poll+"&EIO=4",poll+"&unseen=yes",root+"EIO=4&transport=jsonp"]:
        polling_wire(s,target,code=400)
    polling_wire(s,key={},code=401)
    polling_wire(s,poll+"&sid=absent",code=404)
    Socket(s,ws,{},401)
    Socket(s,ws,{**s.test,"Origin":"https://other.invalid"},403)
    Socket(s,ws.replace("4","3"),s.test,400)
    sid=new(s)
    url=poll+"&sid="+sid
    foreign=bearer(s.issue(label="default",scopes=["service"],ttl_seconds=90)["test"])
    polling_wire(s,url,'40{"role":"buyer"}',403,foreign)
    polling_wire(s,url,'40{"role":"buyer"}',403,{**s.test,"X-Mock-Run":"other"})
    assert polling_wire(s,url,'40{"role":"buyer"}')=="ok"
    welcome=polling_wire(s,url).split("\x1e")
    assert welcome[0].startswith("40{") and welcome[1].startswith('42["ready",')
    polling_wire(s,url,'421["subscribe","north"]\x1e422["echo",123]')
    response=polling_wire(s,url).split("\x1e")
    assert json.loads(response[0][3:])==[dict(ok=True,room="north")] and response[1]=="432[123]"
    with ThreadPoolExecutor() as pool:
        pending=pool.submit(polling_wire,s,url)
        wait(lambda:state(s),lambda v:any(e["poll_waiting"] and e["sid"]==sid for e in v["engines"]))
        polling_wire(s,url,code=409)
        command(s,"send",service="events",expected=1,namespace="root",event="notice",data={"n":3})
        assert pending.result(timeout=4).startswith('42["notice"')
    upgrade=Socket(s,ws+"&sid="+sid,s.test)
    upgrade.text("2probe")
    assert upgrade.packet()=="3probe"
    assert polling_wire(s,url)=="6"
    upgrade.close()
    wait(lambda:state(s),lambda v:any(e["sid"]==sid and e["transport"]=="polling" for e in v["engines"]))
    polling_wire(s,url,'423["echo","after"]')
    assert polling_wire(s,url)=='433["after"]'
    call(s.control,ctl,s.test,"POST",dict(action="io_status"),401)
    command(s,"send",403,service="events",namespace="root",expected=1,event="news",room="other",data={})
    command(s,"control",409,expected=0,service="events",op="drain")
    control(s,"drain")
    assert not state(s)["engines"] and not state(s)["recoverable"]
    polling_wire(s,url,code=404)
    polling_wire(s,code=404)
    control(s,"resume")


def malformed(s):
    for data in ['42not-an-event','40{"role":"buyer","role":"buyer"}','451-1["picture",{"_placeholder":true,"num":2}]',
                 '452-1["picture",[{"_placeholder":true,"num":0},{"_placeholder":true,"num":0}]]',
                 '451-1["picture","absent"]','bAA==','421["echo",1,2]','40{"role":"buyer"}\x1e40{"role":"buyer"}',
                 '451-7["picture",{"_placeholder":true,"num":0}]\x1e421["echo",1]']:
        sid=new(s)
        polling_wire(s,poll+"&sid="+sid,data,400)
        polling_wire(s,poll+"&sid="+sid,code=404)
    session=new(s)
    polling_wire(s,poll+"&sid="+session,"b?",400)
    polling_wire(s,poll+"&sid="+session,"4"*65537,400)
    control(s,"drain")
    control(s,"resume")
    for _ in range(32):
        new(s)
    polling_wire(s,code=429)
    control(s,"drain")
    assert len(state(s)["packets"])<=128
    control(s,"resume")


def expired(s):
    client=Socket(s,ws,s.test)
    sid=json.loads(client.packet()[1:])["sid"]
    client.text('40{"role":"buyer"}')
    hello=json.loads(client.packet()[2:])
    ready=json.loads(client.packet()[2:])
    client.close()
    wait(lambda:state(s),lambda v:v["recoverable"]==1)
    assert "pid" in hello and hello["pid"] not in str(state(s))
    time.sleep(.5)
    again=Socket(s,ws,s.test)
    assert json.loads(again.packet()[1:])["sid"]!=sid
    again.text("40"+json.dumps(dict(role="buyer",pid=hello["pid"],offset=ready[-1])))
    assert again.packet()=='44{"message":"recovery_expired"}'
    again.close()
    control(s,"drain")
    control(s,"resume")
    other=Socket(s,ws,s.test)
    other.packet()
    other.text('40{"role":"buyer"}')
    other.packet()
    other.packet()
    assert other.packet()=="2"
    assert other.packet() is None
    other.close()


def revoked(s):
    control(s,"drain")
    control(s,"resume")
    permit=s.issue(label="default",scopes=["service"],ttl_seconds=30)
    key=bearer(permit["test"])
    client=Socket(s,ws,key)
    client.packet()
    client.text('40{"role":"buyer"}')
    client.packet()
    client.packet()
    call(s.control,"/control/v1/keys/"+str(permit["id"]),s.owner,"DELETE",expected=200)
    assert client.packet() is None
    client.close()
    Socket(s,ws,key,401)


def run():
    with Server(exe,"--services") as s:
        if not inspect(s)["websocket"]:
            manage(s,"preview",400,expected=0,project=profile)
            command(s,"status",404)
            print("M57: transport absent, adapter and control refused")
            return
        invalid=deepcopy(profile)
        invalid["services"][0]["config"]["namespaces"][0]["events"][0]["name"]="connect"
        manage(s,"preview",400,expected=0,project=invalid)
        doc=deepcopy(profile)
        doc["services"][0]["config"].update(heartbeat_ms=2500,recovery_ms=350,timeout_ms=500)
        install(s,doc)
        polling(s)
        malformed(s)
        expired(s)
        revoked(s)
        result=command(s,"client",expected=1,probe=dict(service="events",namespace="root",role="buyer",
            event="echo",data=dict(count=5),equals=dict(count=6)))
        assert not result["passed"]
        control(s,"drain")
        manage(s,"drain",expected=1)
        assert not state(s)["engines"]
        polling_wire(s,code=404)
    print("M57: raw polling, interrupted upgrade, wrong actor, malformed frames, deadlines, expired recovery, quota, deliberate mismatch and drain passed")


if __name__=="__main__":
    run()
