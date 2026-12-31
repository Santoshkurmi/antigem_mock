"""Metadata feed, inspection permissions and deliberate loss of an observer."""
import http.client
import json
from pathlib import Path
import sys
import time
from urllib.parse import urlsplit
from server import Server,call,bearer
import sessions

events="/control/v1/events"
requests="/control/v1/requests"
capture="/control/v1/captures"
viewers="/control/v1/viewers"
workspace="/control/v1/workspace"
exe=str(Path(sys.argv[1]).resolve())


def watch(s,key,cursor=None):
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.control).port,timeout=6)
    conn.request("GET",events,headers=key|({} if cursor is None else {"Last-Event-ID":str(cursor)}))
    res=conn.getresponse()
    assert res.status==200 and res.getheader("Content-Type")=="text/event-stream"
    return conn,res


def page(stream):
    res=stream[1]
    while True:
        line=res.readline()
        assert line
        if line.startswith(b"id: "):
            seq=int(line[4:])
            assert res.readline()==b"event: page\n"
            body=json.loads(res.readline()[6:])
            assert res.readline()==b"\n"
            assert body["cursor"]==seq
            return body


def close(stream):
    stream[1].close()
    stream[0].close()


def verify(s):
    control=lambda path,data=None,code=200:call(s.control,path,s.owner,"POST" if data else "GET",data,code)
    data=control(viewers,{"action":"create","seconds":60},201)
    reader=bearer(data["viewer"])
    assert call(s.control,workspace,reader)["role"]=="viewer"
    assert control(workspace)["role"]=="owner"
    call(s.control,events,s.test,expected=401)
    call(s.control,events,s.owner|{"Last-Event-ID":"-1"},expected=400)
    call(s.control,viewers,reader,"POST",{"action":"create","seconds":20},403)
    for path in ["/control/v1/catalog","/control/v1/keys",capture,"/control/v1/ledger"]:
        call(s.control,path,reader,expected=403)
    stream=watch(s,reader)
    initial=page(stream)
    assert initial["cursor"]==0 and initial["reset"] and not initial["records"]
    other=watch(s,s.owner)
    assert page(other)==initial
    call(s.control,events,s.owner,expected=429)
    def send(text,synthetic=True):
        headers=s.test|({"x-mock-synthetic":"true"} if synthetic else {})
        body={"model":"demo-a","messages":[{"role":"user","content":text}]}
        return call(s.data,"/openai/v1/chat/completions",headers,"POST",body)
    send("Hello")
    first=page(stream)
    seq=first["cursor"]
    assert len(first["records"])==1 and "details" not in first["records"][0]
    assert "Hello" not in json.dumps(first)
    close(stream)
    close(other)
    control(capture,{"action":"read","id":1},404)
    control(capture,{"action":"start","seconds":900})
    send("omitted",False)
    text='<img src="test" onerror="window.fixture=1"> & script'
    send(text)
    send("Bearer forbidden")
    send("mock-viewer-"+"a"*48)
    for n in [2,4,5]:control(capture,{"action":"read","id":n},404)
    assert control(capture,{"action":"read","id":3})["messages"]==[{"role":"user","text":text}]
    assert control(capture,{"action":"search","text":"SCRIPT"})["ids"]==[3]
    redacted=call(s.control,requests+"/3",reader)
    assert not redacted["captured"]
    assert redacted["details"]["request"]["shape"]["messages"]=={"items":1}
    assert redacted["fields"]["messages"][0]["text_bytes"]==len(text.encode())
    assert text not in json.dumps(control(requests))
    assert text not in json.dumps(control(requests+"/3"))
    assert control(requests+"/3")["captured"]
    control(capture,{"action":"clear"})
    assert not control(requests+"/3")["captured"]
    time.sleep(.18)
    stream=watch(s,reader,seq)
    resumed=page(stream)
    assert not resumed["reset"] and not resumed["gap"] and [v["id"] for v in resumed["records"]]==[2,3,4,5]
    close(stream)
    for _ in range(140):send("Hello",False)
    stream=watch(s,reader,seq)
    newer=page(stream)
    assert newer["gap"] and newer["reset"] and newer["cursor"]>seq
    assert len(newer["records"])==64 and newer["oldest"]==82
    control(requests+"/1",code=404)
    control(viewers,{"action":"revoke","id":data["id"]})
    assert stream[1].read()==b""
    close(stream)
    call(s.control,workspace,reader,expected=401)
    temporary=control(viewers,{"action":"create","seconds":1},201)
    short=bearer(temporary["viewer"])
    # The viewer lease was issued earlier. Deliberately separate the clocks
    # so its stream closing cannot stand in for the capture deadline.
    time.sleep(.22)
    started=control(capture,{"action":"start","seconds":1})
    expires=time.monotonic()+1
    assert started["enabled"] and 0<started["remaining_ms"]<=1000
    send("temporary")
    assert control(requests+"/146")["captured"]
    watch_short=watch(s,short)
    assert page(watch_short)["total"]==146
    assert watch_short[1].read()==b""
    close(watch_short)
    call(s.control,workspace,short,expected=401)
    time.sleep(max(0,expires-time.monotonic()))
    assert not control(requests+"/146")["captured"]
    assert control(capture)==dict(enabled=False,count=0,remaining_ms=None)
    control(capture,{"action":"read","id":146},404)
    print("M21: scoped viewers, cursor resume, eviction gap, reader cap, opt-in capture and revocation passed")


if __name__=="__main__":
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        verify(s)
        s.shutdown()
    with Server(exe,"--scenario",sessions.lost) as s:
        sessions.synthetic(s,True)
        members=call(s.control,requests,s.owner)["records"]
        rows=[call(s.control,requests+"/"+str(r["id"]),s.owner) for r in members]
        changes=[r["details"]["transition"] for r in rows if r.get("details",{}).get("transition")]
        assert changes[0]["before"]=="ready" and changes[0]["after"]=="reading"
        assert any(r.get("details",{}).get("timeline") for r in rows)
        s.shutdown()
