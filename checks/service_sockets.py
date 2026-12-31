"""Independent raw WebSocket clients. No simulator codec used for observations."""
import json
import os
from pathlib import Path
import socket
import struct
import sys
import time

from server import Server,bearer
from accounts import control,advance
from services import manage,inspect
from duplex import WS

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-sockets.json").read_text())
route="/services/v1/updates/events"
proto={"Sec-WebSocket-Protocol":"shop-v1"}


class Peer(WS):
    def __init__(self,s,status=101,key=None,headers=None,path=route):
        super().__init__(s,path,{**proto,**(key if key is not None else s.test),**(headers or {})},status)
        if status==101:
            self.greeting=self.read()
            self.id=self.greeting["session"]

    def fragment(self,opcode,body,final=True):
        assert len(body)<126
        mask=os.urandom(4)
        self.socket.sendall(bytes([(128 if final else 0)|opcode,128+len(body)])+mask+
                            bytes(b^mask[i%4] for i,b in enumerate(body)))

    def frame(self,opcode):
        head=self.input.read(2)
        assert len(head)==2 and head[0]==128+opcode and head[1]<126,head
        return self.input.read(head[1])

    def closed(self,expected):
        close=self.frame(8)
        assert int.from_bytes(close[:2],"big")==expected,close
        self.close()

    def join(self,room):
        self.send(dict(op="subscribe",room=room))
        assert self.kind("subscribed")["room"]==room

    def event(self,name):
        value=self.kind("event")
        assert value["event"]==name,value
        return value

    def ack(self,n):
        self.send(dict(op="ack",sequence=n))
        assert self.kind("acknowledged")["sequence"]==n


def status(s):
    return manage(s,"socket_status")


def row(s,peer):
    return next((v for v in status(s)["sessions"] if v["session"]==peer.id),None)


def wait(s,peer,test):
    deadline=time.monotonic()+3
    while time.monotonic()<deadline:
        r=row(s,peer)
        if test(r):
            return
        time.sleep(.02)
    raise AssertionError("session did not reach the expected state")


def action(s,op="send",status=200,**args):
    return manage(s,"socket_control",status,expected=1,request=dict(op=op,**args))


def send(s,event="update",code=200,**opts):
    return action(s,status=code,service="updates",event=event,data={"n":1},**opts)


def run(s):
    control(s,"pause")
    config=project["services"][0]["config"]
    config.update(ttl_ms=60000,window=2,replay=2,capacity=2,heartbeat_ms=1000)
    proposal=manage(s,"preview",expected=0,project=project)
    manage(s,"activate",expected=0,project=project,reviewed=proposal["review"])
    Peer(s,401,key={})
    Peer(s,403,headers={"Origin":"https://example.invalid"})
    Peer(s,403,headers={"Sec-WebSocket-Protocol":"other"})
    Peer(s,404,path=route+"x")
    wrong=bearer(s.issue(scopes=["service"],label="other",ttl_seconds=90)["test"])
    Peer(s,403,key=wrong)
    Peer(s,403,key=bearer(s.issue(scopes=["models"],label="default",ttl_seconds=90)["test"]))
    a=Peer(s); b=Peer(s); c=Peer(s)
    assert len({a.id,b.id,c.id})==3
    assert a.greeting["protocol"]=="shop-v1"
    a.join("orders"); b.join("orders"); c.join("inventory")
    c.send({"op":"subscribe","room":"denied"})
    assert c.kind("error")["code"]=="room_denied"
    a.fragment(1,b"hello")
    assert a.frame(1)==b"welcome"
    a.fragment(2,b"\x00\x80",False)
    a.fragment(0,b"\xff")
    assert a.frame(2)==b"\x00\x80\xff"
    a.fragment(1,b"{")
    a.kind("error")
    a.send(dict(op="publish",id="bad",event="status",data={"state":"invalid"},room="orders"))
    assert a.kind("error")["code"]=="invalid_message"
    first=dict(op="publish",id="one",event="status",data={"state":"paid"},room="orders")
    a.send(first,True)
    receipt=a.kind("accepted")["delivery"]
    assert receipt["recipients"]==2
    observed=[p.event("order") for p in [a,b]]
    assert observed[0]==observed[1] and observed[0]["id"]==receipt["id"] and row(s,c)["sequence"]==0
    a.send(first)
    assert a.kind("accepted")["duplicate"]
    a.ack(1)
    b.close()
    wait(s,b,lambda r:r and not r["connected"])
    resume={"x-mock-resume":b.id,"x-mock-cursor":"0"}
    foreign=bearer(s.issue(label="default",scopes=["service"],ttl_seconds=60)["test"])
    Peer(s,403,key=foreign,headers=resume)
    again=Peer(s,headers=resume)
    assert again.greeting["type"]=="resumed" and again.event("order")==observed[1]
    again.ack(1)
    action(s,"revoke",session=again.id,room="orders")
    again.send(dict(op="subscribe",room="orders"))
    assert again.kind("error")["code"]=="room_denied"
    assert send(s,room="orders")["recipients"]==1
    a.ack(a.event("update")["sequence"])
    a.send(dict(op="publish",event="question",id="ask",data="stock"))
    a.kind("accepted")
    assert a.event("answer")["data"]==dict(available=True)
    a.ack(3)
    assert send(s,session=c.id,delivery={"drop":True})["dropped"]
    held=send(s,"hold",session=c.id,delivery=dict(hold=True))
    assert row(s,c)["queued"][0]["held"]
    action(s,"release",session=c.id,id=held["id"],data="edited")
    assert c.event("hold")["data"]=="edited"
    c.ack(1)
    delayed=send(s,"slow",session=c.id,delivery={"delay_ms":100})
    now=send(s,"fast",session=c.id,delivery={"duplicate":True})
    fast=c.event("fast")
    assert fast["id"]==now["id"] and fast==c.event("fast")
    advance(s,100)
    assert c.event("slow")["id"]==delayed["id"]
    # A stalled consumer stops receiving after two unacknowledged events.
    send(s,"pending",session=c.id)
    last=send(s,"cancel",session=c.id)
    send(s,"overflow",429,session=c.id)
    assert len(row(s,c)["queued"])==2
    action(s,"cancel",session=c.id,id=last["id"])
    c.ack(3)
    assert c.event("pending")["sequence"]==4
    c.ack(4)
    c.close()
    wait(s,c,lambda r:r and not r["connected"])
    Peer(s,409,headers={"x-mock-resume":c.id,"x-mock-cursor":"0"})
    b=again
    advance(s,1000)
    assert b.frame(9)==b"tick"
    b.fragment(10,b"tick")
    action(s,"close",session=b.id,code=4100)
    b.closed(4100)
    a.frame(9)
    assert any(item["direction"]=="control" for item in status(s)["timeline"])
    assert not any("edited" in str(item) or "paid" in str(item) for item in status(s)["timeline"])
    advance(s,59000)
    a.closed(1008)
    wait(s,a,lambda r:not r or not r["connected"])
    new=Peer(s)
    manage(s,"drain",expected=1)
    new.closed(1001)
    Peer(s,404)
    assert not inspect(s)["active"]
    s.shutdown()


def limits(s):
    control(s,"pause")
    p=manage(s,"preview",expected=0,project=project)
    manage(s,"activate",expected=0,project=project,reviewed=p["review"])
    clients=[Peer(s) for _ in range(32)]
    Peer(s,429)
    assert len(status(s)["sessions"])==32
    # Let a room-wide fan-out happen before any peer reads. All receive the same ID.
    event=send(s,"notice")
    assert event["recipients"]==32
    for c in clients:
        assert c.event("notice")["id"]==event["id"]
    assert len(status(s)["timeline"])<=128
    action(s,"drain",service="updates")
    for c in clients:
        c.closed(1001)
    wait(s,clients[0],lambda _:not status(s)["sessions"])
    s.shutdown()


if __name__=="__main__":
    with Server(exe,"--services") as server:
        run(server)
    with Server(exe,"--services") as server:
        limits(server)
    print("M53: scoped handshake, room isolation, fragmented binary, replay, loss, backpressure, expiry and drain passed")
