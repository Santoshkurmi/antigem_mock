"""Paho and hand-authored MQTT 3.1.1 packets against the loopback broker."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from copy import deepcopy
import json
from pathlib import Path
from queue import Queue,Empty
import socket
import struct
import sys
import tempfile
import time
from urllib.parse import urlsplit
from service_peers import until,quiet,closed,exact
from services import call,cli,exe,inspect,manage,Server
from service_behavior import install

sys.path.insert(0,str(Path("target/protocol-clients").resolve()))
import paho.mqtt.client as mqtt
from paho.mqtt import __version__
assert __version__=="2.1.0"

project=json.loads(Path("examples/service-mqtt.json").read_bytes())
ctl="/control/v1/service-mqtt"

def body(action,tenant="default",**kw):
    out=dict(action="mqtt_"+action,**kw)
    if action!="status":
        out["service"]="weather"
        out.setdefault("expected",1)
    if action not in ("start","stop","status"):
        out["tenant"]=tenant
    return out

def op(s,action,tenant="default",status=200,**kw):
    return call(s.control,ctl,s.owner,"POST",body(action,tenant,**kw),status)

def view(s,t="default"):
    return op(s,"status")["brokers"][0]["tenants"][t]

def pending(s,n,t="default"):
    until(lambda:any(x["device"]=="viewer" and x["pending"]==n for x in view(s,t)["sessions"]))

def ticket(s,id="viewer",tenant="default"):
    data=op(s,"ticket",tenant,device=id)
    assert data["host"]=="127.0.0.1" and data["username"]==tenant
    assert data["password"] not in json.dumps(op(s,"status"))
    return data

@contextmanager
def device(c,clean=True,resume=False,will=None,manual=False):
    connected=Queue()
    messages=Queue()
    subs=Queue()
    client=mqtt.Client(mqtt.CallbackAPIVersion.VERSION2,client_id=c["client_id"],clean_session=clean,
                      protocol=mqtt.MQTTv311,reconnect_on_failure=False,manual_ack=manual)
    client.username_pw_set(c["username"],c["password"])
    client.on_connect=lambda cl,ud,flags,rc,props:connected.put((rc.value,flags.session_present))
    client.on_message=lambda cl,ud,msg:messages.put(msg)
    client.on_subscribe=lambda cl,ud,mid,codes,props:subs.put([code.value for code in codes])
    if will:
        client.will_set("weather/status",b"offline",qos=will[0],retain=will[1])
    client.connect(c["host"],c["port"],keepalive=10,bind_address="127.0.0.1")
    client.loop_start()
    try:
        assert connected.get(timeout=4)==(0,resume)
        def subscribe(topic,qos=1,answer=None):
            assert client.subscribe(topic,qos)[0]==0
            assert subs.get(timeout=3)==[qos if answer is None else answer]
        def publish(topic,text,qos=1,retain=False):
            sent=client.publish(topic,text,qos,retain)
            sent.wait_for_publish(3)
            assert sent.is_published()
        def receive(text=None,qos=1,retained=False,dup=False):
            if text is None:
                try:messages.get(timeout=.18)
                except Empty:return
                raise AssertionError("unexpected delivery")
            m=messages.get(timeout=3)
            assert (m.payload,m.qos,m.retain,m.dup)==(text.encode(),qos,retained,dup)
            return m
        yield client,subscribe,publish,receive
    finally:
        client.disconnect()
        client.loop_stop()

def word(v):
    return struct.pack("!H",v)

def string(v):
    b=v.encode()
    return word(len(b))+b

def frame(tag,data):
    assert len(data)<128
    return bytes((tag,len(data)))+data

def raw(c,clean=False,code=0,session=0,version=4,idle=10):
    connection=socket.create_connection((c["host"],c["port"]),timeout=3)
    payload=string("MQTT")+bytes([version,194 if clean else 192])+word(idle)
    payload+=string(c["client_id"])+string(c["username"])+string(c["password"])
    connection.sendall(frame(16,payload))
    assert exact(connection,4)==bytes([32,2,session,code])
    return connection

def rejection(s):
    writer=ticket(s,"sensor")
    viewer=ticket(s)
    with raw(writer,True,version=5,code=1) as sock: assert closed(sock)
    with raw(dict(writer,password="invalid"),True,code=5) as sock: assert closed(sock)
    with raw(dict(writer,username="north"),True,code=5) as sock: assert closed(sock)
    for prefix in [b"\xc1\0",b"\xc0\x80\0",b"\x82\xff\x7f",b"\x81\0",b"\x10\x00",b"\xe0\x01x",
                   b"\x40\x02\0\x99",b"\x82\x02\0\0",frame(0x32,string("weather/x")+word(0)+b"x"),
                   frame(0x34,string("weather/x")+word(3)+b"x"),frame(0x30,string("weather/x")+b"\xff"),
                   frame(0x30,string("private/x")+b"x"),frame(0x30,string("weather/+")+b"x")]:
        with raw(writer,True) as sock:
            sock.sendall(prefix)
            assert closed(sock)
    with raw(viewer,True) as sock:
        sock.sendall(frame(0x30,string("weather/x")+b"x"))
        assert closed(sock)
    with raw(viewer,True,idle=1) as sock:
        sock.sendall(b"\xc0\0")
        assert exact(sock,2)==b"\xd0\0"
        assert closed(sock)
    with device(viewer) as (_,sub,_,receive):
        sub("private/#",1,128)
        sub("weather/+",2,128)
        receive()

def exchange(s):
    reader=ticket(s)
    sender=ticket(s,"sensor")
    other=ticket(s,"viewer","north")
    with device(other) as (n,listen,_,get):
        listen("weather/#")
        with device(sender) as (_,_,pub,_):
            pub("weather/now","rain",1,True)
            with device(reader,clean=False,manual=True) as (client,sub,_,receive):
                sub("weather/+")
                first=receive("rain",retained=True)
                client.ack(first.mid,1)
                pub("weather/now","sun",0)
                receive("sun",qos=0)
                pub("weather/now","cloud")
                missed=receive("cloud")
                pending(s,1)
                client.socket().shutdown(socket.SHUT_RDWR)
            pub("weather/now","offline-q0",0)
            pub("weather/now","offline-q1")
            with device(reader,clean=False,resume=True) as (_,_,_,receive):
                assert receive("cloud",dup=True).mid==missed.mid
                receive("offline-q1")
                pending(s,0)
                receive()
            get()
        no_reply(s,"snapshot",lambda:view(s)["snapshot"])
        no_reply(s,"purge",lambda:not view(s)["retained"])
        assert not view(s)["sessions"]
        with raw(reader,code=5) as sock:assert closed(sock)
        no_reply(s,"restore",lambda:view(s)["retained"]==["weather/now"])
        assert ticket(s)["password"]!=reader["password"]
        with device(ticket(s),clean=False,resume=True) as (_,sub,_,receive):
            sub("weather/#")
            receive("rain",retained=True)
            with device(ticket(s,"sensor")) as (_,_,pub,_):
                pub("weather/now","",1,True)
                receive("")
        assert not view(s)["retained"]
        with device(ticket(s,"sensor","north")) as (_,_,pub,_):pub("weather/now","north")
        get("north")
        assert n.is_connected()
    op(s,"purge")
    for q in (0,1):
        with device(ticket(s)) as (_,sub,_,receive):
            sub("weather/#")
            with device(ticket(s,"sensor"),will=(q,False)) as (publisher,_,_,_):
                publisher.socket().shutdown(socket.SHUT_RDWR)
                receive("offline",qos=q)
            with device(ticket(s,"sensor"),will=(q,False)):pass
            receive()

def no_reply(s,action,verify):
    url=urlsplit(s.control)
    payload=json.dumps(body(action)).encode()
    with socket.create_connection((url.hostname,url.port),timeout=3) as transport:
        header=(f"POST {ctl} HTTP/1.1\r\nHost: {url.netloc}\r\nConnection: close\r\n"
                f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
                f"Content-Length: {len(payload)}\r\n\r\n").encode()
        transport.sendall(header+payload)
        until(verify)
        # Observe from another connection. Never consume the management reply.

def slow_qos_zero(s):
    op(s,"purge")
    with raw(ticket(s),True) as reader, raw(ticket(s,"sensor"),True) as publisher:
        subscribe=frame(0x82,word(7)+string("weather/+")+b"\x00")
        reader.sendall(subscribe)
        assert exact(reader,5)==b"\x90\x03\0\x07\x00"
        packet=frame(0x30,string("weather/z")+b"x"*80)
        publisher.sendall(packet*12+b"\xc0\0")
        assert exact(publisher,2)==b"\xd0\0"
        pending(s,0)
        assert exact(reader,len(packet)*12)==packet*12
        reader.sendall(frame(0xa2,word(8)+string("weather/+")))
        assert exact(reader,4)==b"\xb0\x02\0\x08"
        publisher.sendall(packet+b"\xc0\0")
        assert exact(publisher,2)==b"\xd0\0"
        quiet(reader)
    op(s,"purge")

def pressure(s):
    op(s,"purge")
    reader=ticket(s)
    sender=ticket(s,"sensor")
    with raw(reader) as sink,raw(sender,True) as pub:
        sink.sendall(frame(0x82,word(1)+string("weather/#")+b"\x01"))
        assert exact(sink,5)==b"\x90\x03\0\1\1"
        for i in range(1,9):
            pub.sendall(frame(0x32,string("weather/rain")+word(i)+b"1"))
            assert exact(pub,4)==b"\x40\x02"+word(i)
        pending(s,8)
        pub.sendall(frame(0x32,string("weather/rain")+word(9)+b"1"))
        assert closed(pub)
        pending(s,8)
        # Leave the socket unread until the ninth publication has been refused.
        for n in range(1,9):
            expected=frame(0x32,string("weather/rain")+word(n)+b"1")
            assert exact(sink,len(expected))==expected
        sink.sendall(b"\xe0\0")
    with device(reader,clean=False,resume=True) as (_,_,_,receive):
        received=[receive("1",dup=True).mid for _ in range(8)]
        assert len(set(received))==8
        pending(s,0)
        receive()
        # Losing the publisher ACK and repeating the packet is at least once.
        for flag in (0x32,0x3a):
            with raw(sender,True) as pub:
                pub.sendall(frame(flag,string("weather/now")+word(88)+b"again"))
                receive("again")
                if flag==0x3a:assert exact(pub,4)==b"\x40\x02"+word(88)
    op(s,"purge")

def timeline(s):
    packet=dict(topic="weather/lab",text="clear",qos=1)
    steps=[dict(packet,op="publish",at_ms=0),dict(packet,op="expect")]
    spec=dict(device="panel",filter="weather/+",steps=steps)
    assert op(s,"play",**spec)["passed"]
    steps[1].update(text="wrong")
    assert not op(s,"play",**spec)["passed"]
    steps[0].update(topic="outside/scope")
    op(s,"play",status=403,**spec)
    steps[0].update(topic="weather/lab",at_ms=2500)
    with ThreadPoolExecutor() as pool:
        future=pool.submit(op,s,"play",status=404,**spec)
        until(lambda:any(d["device"]=="panel" and d["online"] for d in view(s)["sessions"]))
        assert op(s,"stop")["closed"]
        future.result(timeout=2)
    assert op(s,"status")["brokers"]==[]

def run():
    with tempfile.TemporaryDirectory() as tmp:
        ready=Path(tmp)/"ready.json"
        with Server(exe,"--services","--ready",str(ready)) as s:
            if not inspect(s)["websocket"]:
                manage(s,"preview",400,expected=0,project=project)
                op(s,"status",status=404)
                print("M57B: non-realtime build rejected MQTT")
                return
            for k,v in [("version","5.0"),("port",1883),("session_seconds",0)]:
                bad=deepcopy(project)
                bad["services"][0]["config"][k]=v
                manage(s,"preview",400,expected=0,project=bad)
            install(s,project)
            call(s.control,ctl,s.test,"POST",body("status"),401)
            op(s,"start",status=409,expected=0)
            op(s,"start",status=403,key_id=999)
            no_reply(s,"start",lambda:bool(op(s,"status")["brokers"]))
            result=cli(ready,"POST",ctl,json.dumps(body("start")))
            assert result==op(s,"start")
            op(s,"ticket",device="panel",status=403)
            op(s,"restore",status=404)
            rejection(s)
            exchange(s)
            slow_qos_zero(s)
            pressure(s)
            timeline(s)
            key=s.issue(label="default",scopes=["service"],ttl_seconds=60)["id"]
            op(s,"start",key_id=key)
            with raw(ticket(s)) as sock:
                call(s.control,"/control/v1/keys/"+str(key),s.owner,"DELETE")
                assert closed(sock)
            until(lambda:not op(s,"status")["brokers"])
    with Server(exe,"--services") as s:
        doc=deepcopy(project)
        doc["services"][0]["config"]["session_seconds"]=1
        install(s,doc)
        op(s,"start")
        user=ticket(s)
        with raw(user) as sock:sock.sendall(b"\xe0\x00")
        until(lambda:not view(s)["sessions"])
        with raw(user,session=0) as sock:
            manage(s,"drain",expected=1)
            assert closed(sock)
        manage(s,"restore",expected=2)
        assert not op(s,"status")["brokers"]
    print("M57B: Paho 2.1.0, QoS 0/1, reconnect, bounded inflight, wills, two tenants and denial passed")

if __name__=="__main__":
    run()
