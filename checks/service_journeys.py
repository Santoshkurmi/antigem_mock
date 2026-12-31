"""Independent REST, WebSocket and chat clients for one explicitly linked project."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
from pathlib import Path
import sys
import tempfile
from urllib.parse import urlsplit
from server import Server,call,bearer
from services import inspect,manage
from service_data import order,info,start_project
from service_sockets import Peer,wait,row

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-journey.json").read_text())
chat=dict(model="order-local",messages=[dict(role="user",content="status")])
api="/control/v1/service-journeys"


def work(s,action,code=200,**args):
    data=dict(action="journey_"+action,**args)
    if action not in ("compare","status"):
        data["expected"]=inspect(s)["revision"]
    return call(s.control,api,s.owner,"POST",data,code)


def begin(s,name,actor,fault="",status=200,**opts):
    request=dict(project=project["id"],tenant="default",order=order,run=name,actor=actor,fault=fault)
    request.update(opts)
    return work(s,"begin",status,request=request)


def control(s,op,code=200,**args):
    return work(s,"control",code,request=dict(op=op,**args))


def who(v):
    return {"X-Mock-Run":v["run"],"X-Mock-Actor":v["actor"]}


def send(s,v,key=None,body=order,status=201):
    url=urlsplit(s.data)
    conn=http.client.HTTPConnection(url.hostname,url.port,timeout=4)
    try:
        hdr={**(key or s.test),**who(v),"X-Fixture-Correlation":v["correlation"],
             "Content-Type":"application/json","Idempotency-Key":v["correlation"]}
        conn.request("POST","/services/v1/shop/api/orders",json.dumps(body),hdr)
        response=conn.getresponse()
        raw=json.loads(response.read())
        assert response.status==status,(response.status,raw)
        event=response.getheader("x-service-event")
        if event:
            assert response.getheader("x-service-correlation")==v["correlation"]
        return raw,event
    finally:
        conn.close()


def status(s,v,key=None,code=200):
    path="/openai/v1/chat/completions" if key is not None else "/services/v1/assistant/chat/completions"
    hdr={**(key or s.test),**who(v),"X-Fixture-Correlation":v["correlation"]}
    return call(s.data,path,hdr,"POST",chat,code)


def activate(s,v):
    n=inspect(s)["revision"]
    candidate=manage(s,"preview",expected=n,project=v)
    provision=manage(s,"activate",expected=n,project=v,reviewed=candidate["review"])
    return provision["revision"]


def independent(s):
    provider=s.issue(label="default",ttl_seconds=120,provider="openai",scopes=["generate"],models=["order-local"])
    local=bearer(provider["test"])
    extra=bearer(s.issue(label="default",ttl_seconds=120,provider="openai",scopes=["generate"],models=["order-local"])["test"])
    begin(s,"bad","a",project="elsewhere",status=403)
    begin(s,"bad","a",tenant="B",status=403)
    begin(s,"bad","a",chat_key_id=1,status=403)
    a=begin(s,"north","ada",chat_key_id=provider["id"])
    b=begin(s,"south","bea",order=dict(items=[dict(id="p2",quantity=1)]))
    pa=Peer(s,headers=who(a));pa.join("orders")
    pb=Peer(s,headers=who(b));pb.join("orders")
    wrong=Peer(s,headers=dict(who(a),**{"X-Mock-Actor":"bea"}));wrong.join("orders")
    send(s,dict(a,actor="bea"),status=403)
    send(s,a,body={"items":[]},status=409)
    status(s,a,code=409)
    pb.close()
    wait(s,pb,lambda x:x and not x["connected"])
    with ThreadPoolExecutor() as pool:
        first=pool.submit(send,s,a)
        second=pool.submit(send,s,b,body=dict(items=[dict(id="p2",quantity=1)]))
        ra,ia=first.result(timeout=5)
        rb,ib=second.result(timeout=5)
    assert ra["total_cents"]==1120 and rb["total_cents"]==500 and ia!=ib and ia and ib
    assert row(s,wrong)["sequence"]==0 and row(s,wrong)["queued"]==[]
    assert row(s,pb)["queued"][0]["id"]==ib
    prior=pb.id
    resume={"x-mock-resume":prior,"x-mock-cursor":"0"}
    Peer(s,403,headers={**resume,**who(a)})
    pb=Peer(s,headers={**resume,**who(b)})
    for peer,t,record,event in [(pa,a,ra,ia),(pb,b,rb,ib)]:
        frame=peer.event("order_created")
        assert frame["id"]==frame["data"]["event_id"]==event
        assert frame["data"]["correlation"]==t["correlation"] and frame["data"]["order"]==record["id"]
        assert frame["data"]["total_cents"]==record["total_cents"] and "items" not in frame["data"]
        peer.ack(frame["sequence"])
        answer=status(s,t,local if t==a else None)
        assert answer["journey"]["event_id"]==event and answer["journey"]["total_cents"]==record["total_cents"]
        assert event in answer["choices"][0]["message"]["content"] and "coupon" not in str(answer)
        result=work(s,"status",run=t["run"])
        assert result["passed"] and len(result["changes"])>=2
        assert all(event["correlation"]==t["correlation"] for event in result["timeline"])
    status(s,a,extra,403)
    status(s,dict(a,actor="bea"),local,403)
    call(s.data,"/services/v1/shop/api/orders",dict(s.test,**who(dict(a,actor="bea"))),expected=403)
    assert send(s,a)==(ra,ia)
    assert row(s,pa)["sequence"]==1 and info(s,"north")["receipts"]==1
    call(s.control,f"/control/v1/keys/{provider['id']}",s.owner,"DELETE")
    status(s,a,local,401)
    assert work(s,"status",run="north")["revoked"]
    status(s,a,code=403)
    pa.closed(1008)
    pb.close();wrong.close()
    assert not any(token in str(work(s,"status")) for token in [provider["test"],s.keys["test"]])


def jobs(s):
    run=begin(s,"failed","caseA","socket")
    job=work(s,"execute",run=run["run"])
    assert not job["passed"] and job["committed"] and job["pending"]==["publish"]
    twin=work(s,"fork",run="failed",target="twin")
    assert twin["parent"]=="failed"
    repeat=work(s,"execute",run="twin")
    assert repeat["committed"] and not repeat["passed"]
    assert work(s,"compare",first="failed",second="twin")["same_effects"]
    fixed=work(s,"fork",run="failed",target="fixed",fault="",paused=True)
    assert fixed["paused"]
    work(s,"execute",409,run="fixed")
    control(s,"resume",run="fixed")
    ok=work(s,"execute",run="fixed")
    assert ok["passed"] and ok["pending"]==[]
    diff=work(s,"compare",first="failed",second="fixed")
    assert "acknowledged" in diff["changed"] and diff["same_input"] and not diff["same_effects"]
    control(s,"reconcile",run="failed")
    recovered=work(s,"execute",run="failed")
    assert recovered["passed"] and recovered["event_id"]==job["event_id"] and info(s,"failed")["receipts"]==1
    assert work(s,"compare",first="failed",second="fixed")["both_passed"]
    work(s,"execute",409,run="failed")
    begin(s,"hold","buyer","hold")
    held=work(s,"execute",run="hold")
    assert held["committed"] and not held["chat"]
    control(s,"release",run="hold",status="packed")
    assert work(s,"execute",run="hold")["status"]=="packed"
    begin(s,"late","buyer")
    control(s,"adapter",adapter="chat",enabled=False)
    late=work(s,"execute",run="late")
    assert late["pending"]==["chat"] and late["acknowledged"]
    assert call(s.data,"/services/v1/shop/api/products",s.test)["total"]==3
    control(s,"adapter",adapter="chat",enabled=True)
    assert work(s,"execute",run="late")["passed"]
    begin(s,"unavailable","buyer","http")
    missing=work(s,"execute",run="unavailable")
    assert not missing["committed"] and info(s,"unavailable")["counts"]["orders"]==0
    control(s,"reconcile",run="unavailable")
    assert work(s,"execute",run="unavailable")["passed"]
    assert all(r["run"]!="main" for r in work(s,"status")["runs"])
    begin(s,"paused","viewer",paused=True)
    control(s,"revoke",run="paused")
    work(s,"execute",403,run="paused")


def limits(s):
    crowded=begin(s,"crowded","worker")
    peers=[Peer(s,headers=who(crowded)) for _ in range(5)]
    for peer in peers:
        peer.join("orders")
    _,original=send(s,crowded)
    assert original and work(s,"status",run="crowded")["recipients"]==0
    for peer in peers:
        assert row(s,peer)["sequence"]==0
        peer.send({"op":"unsubscribe","room":"orders"})
        peer.kind("unsubscribed")
        peer.close()
    assert work(s,"execute",run="crowded")["passed"]
    assert info(s,"crowded")["counts"]["orders"]==1
    lost=begin(s,"noack","worker")
    listener=Peer(s,headers=who(lost))
    listener.join("orders")
    _,event=send(s,lost)
    assert listener.event("order_created")["id"]==event
    listener.send({"op":"unsubscribe","room":"orders"})
    listener.kind("unsubscribed")
    listener.close()
    control(s,"reconcile",run="noack")
    recovered=work(s,"execute",run="noack")
    assert recovered["passed"] and recovered["event_id"]==event and info(s,"noack")["receipts"]==1


def check(s):
    assert work(s,"status")["link"] is None
    for changes in [dict(project="foreign"),dict(fanout=500),dict(fields=["cost","id"]),dict(socket="missing"),
                    dict(links=[["shop","assistant"],["shop","updates"],["updates","shop"]])]:
        broken=deepcopy(project)
        broken["services"][-1]["config"].update(changes)
        op=manage(s,"preview",403 if "fields" in changes else 400,project=broken,expected=0)
        if "links" in changes:
            assert op["error"]["code"]=="journey_cycle"
    activate(s,project)
    independent(s)
    jobs(s)
    limits(s)
    mismatched=deepcopy(project)
    mismatched["services"][-1]["config"]["contract"]["properties"]["order"]={"type":"integer"}
    activate(s,mismatched)
    begin(s,"mismatch","buyer")
    row=work(s,"execute",run="mismatch")
    assert not row["passed"] and "missing_event" in row["pending"] and row["committed"]
    control(s,"reconcile",409,run="mismatch")
    assert row["event_id"] is None
    assert not work(s,"status")["disabled"]


def recovery():
    with tempfile.TemporaryDirectory() as root:
        args=start_project(Path(root),"journey",project)
        draft=dict(project=project["id"],run="saved",tenant="default",actor="ada",order=order)
        with Server(exe,*args) as s:
            work(s,"begin",request=dict(draft,fault="socket"))
            prior=work(s,"execute",run="saved")
            assert prior["pending"]==["publish"]
            assert len(prior["changes"])==3 and prior["changes"][0]["before_version"]==0
        with Server(exe,*args) as s:
            work(s,"begin",409,request=draft)
            work(s,"begin",409,request=dict(draft,actor="bea"),recover=True)
            restored=work(s,"begin",request=draft,recover=True)
            assert restored["paused"] and restored["committed"] and restored["event_id"]==prior["event_id"]
            assert restored["timeline"][-1]["step"]=="receipt_recovered"
            control(s,"resume",run="saved")
            after=work(s,"execute",run="saved")
            assert after["passed"] and after["event_id"]==prior["event_id"] and "1120" in after["message"]
            assert info(s,"saved")["counts"]["orders"]==1 and info(s,"saved")["receipts"]==1
            assert not any(r["step"]=="admitted" for r in after["timeline"])


if __name__=="__main__":
    with Server(exe,"--services") as s:
        if inspect(s)["websocket"]:
            check(s)
            recovery()
            print("M55: independent order, concurrent buyer isolation, scoped chat, disconnect, recovery, replay, manual step and missing event passed")
        else:
            manage(s,"preview",400,project=project,expected=0)
            work(s,"status",404)
            print("M55: optional realtime disabled, journey refused")
