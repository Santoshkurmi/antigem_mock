"""Observe a real socket independently of the bounded synthetic trace."""
from copy import deepcopy
import http.client
import hashlib
import json
from pathlib import Path
import sys
import time
from urllib.parse import urlsplit
from server import Server,call
from services import inspect,manage
from service_behavior import install,add
from service_client import wait
from service_suites import run

exe=str(Path(sys.argv[1]).resolve())
ctl="/control/v1/service-traces"
api="/services/v1/pricing/"
project=json.loads(Path("examples/service-drift.json").read_bytes())


def op(s,action,code=200,**opts):
    return call(s.control,ctl,s.owner,"POST",dict(action="trace_"+action,**opts),code)


def policy(s,run="trial",**opts):
    return dict(dict(service="pricing",run=run,actor="tester",key_id=s.keys["id"],synthetic=True,
        routes=["quote"],request=["tier","comment"],response=["amount","currency","offer","reason"],
        limit=32,ttl_ms=30000),**opts)


def start(s,**opts):
    expected=inspect(s)["revision"]
    grant=op(s,"review",expected=expected,policy=policy(s,**opts))["pending"]
    op(s,"decide",409,expected=expected,reviewed="stale",approve=True)
    answer=op(s,"decide",expected=expected,reviewed=grant["review"],approve=True)
    assert answer["session"]["policy"]==grant["policy"]
    return answer


def send(s,request=None,run="trial",status=200,actor="tester",ms=250):
    headers={**s.test,"X-Mock-Run":run,"X-Mock-Actor":actor,"X-Mock-Time-Ms":str(ms)}
    return call(s.data,api+"quote",headers,"POST",request if request is not None else dict(tier="ordinary"),status)


def rows(s):
    return op(s,"status")["rows"]


def compare(s):
    install(s,project)
    call(s.control,ctl,s.test,"POST",dict(action="trace_status"),401)
    assert send(s)["amount"]==1200 and not rows(s)
    for bad in [dict(response=["access_token"]),dict(synthetic=False),dict(key_id=400),dict(limit=0),dict(headers=["authorization"])]:
        op(s,"review",403,policy=policy(s,**bad),expected=1)
    start(s)
    send(s,actor="another")
    assert not rows(s)
    assert send(s,dict(tier="ordinary",debug="drop_this"))["amount"]==1200
    masked=rows(s)[0]
    assert masked["masked_inputs"]==1 and masked["complete"]
    assert "drop_this" not in str(op(s,"inspect",id=masked["id"]))
    op(s,"play",409,id=masked["id"])
    send(s,dict(tier="vip",comment="PRIVATE_MARKER"))
    assert op(s,"status")["rejected"]==1
    send(s,dict(tier="vip",password="anything"))
    assert op(s,"status")["rejected"]==2
    item=dict(tier="vip",comment="unused")
    assert send(s,item)["amount"]==900
    ref=rows(s)[0]["id"]
    send(s,ms=1800)
    other=rows(s)[0]["id"]
    assert op(s,"inspect",id=ref)["response"]==dict(amount=900,currency="USD",offer="spring")
    assert op(s,"play",id=ref)["same"]
    assert op(s,"play",id=ref)["verdict_digest"]==op(s,"play",id=ref)["verdict_digest"]
    delta=op(s,"compare",first=ref,second=other)
    factors=delta["replay"]["changed_when_varied_alone"]
    assert factors["request"] and not factors["clock"]
    assert delta["branches"]==["vip","standard"] and delta["clock_changed"] and delta["changed"]
    assert {v["field"] for v in delta["stimulus"]["input"]}=={"tier","comment"}
    issue=send(s,{},status=422)
    assert issue["error"]["code"]=="validation_failed"
    summary=op(s,"summary",service="pricing")
    assert summary["unused"]==["rates"]
    current=summary["routes"][0]
    assert current["validation"]["required"]==1 and current["status"]=={"200":3,"422":1}
    assert current["branches"]==dict(vip=1,standard=2)
    assert current["unobserved_branches"]==["europe","blocked"]
    assert current["p95_us"]>=current["p50_us"]>0
    assert [v["hits"] for v in current["variants"]]==[3,0]
    draft=op(s,"infer",ids=[ref,other])
    assert not draft["enabled"] and draft["review_required"] and draft["samples"]==2
    assert any(v["kind"]=="optional_observed" and v["field"]=="offer" for v in draft["output"]["issues"])
    send(s,dict(tier="europe"))
    europe=rows(s)[0]["id"]
    mixed=op(s,"infer",ids=[ref,other,europe])
    assert any(v["kind"]=="ambiguous_types" for v in mixed["output"]["issues"])
    assert sorted(mixed["output"]["draft"]["properties"]["offer"]["type"])==["integer","string"]
    send(s,dict(tier="blocked"),status=409)
    old_error=rows(s)[0]["id"]
    op(s,"infer",409,ids=[ref,old_error])
    ids=[v["id"] for v in rows(s)]
    export=op(s,"export",ids=ids)
    chunk=op(s,"next",ticket=export["ticket"],cursor=0)
    assert chunk["cursor"]==4 and "bundle" not in chunk
    op(s,"next",409,ticket=export["ticket"],cursor=0)
    op(s,"cancel",ticket=export["ticket"])
    op(s,"next",409,ticket=export["ticket"],cursor=4)
    ticket=op(s,"export",ids=ids)["ticket"]
    op(s,"next",ticket=ticket,cursor=0)
    package=op(s,"next",ticket=ticket,cursor=4)
    assert len(package["bundle"]["records"])==len(ids)
    assert not any(marker in str(package) for marker in ["drop_this","PRIVATE_MARKER","password","mock-test-","anything"])
    updated=deepcopy(project)
    data=updated["services"][0]
    branches=data["behaviors"]["quote"]["branches"]
    del branches[0]["choices"][0]["body"]["amount"]
    branches[2]["choices"][0]["status"]=422
    data["contracts"]["quote"]["output"]["required"]=["currency"]
    install(s,updated)
    assert not op(s,"status")["session"]
    assert not op(s,"play",id=ref)["same"]
    start(s,run="second")
    send(s,item,run="second")
    after=rows(s)[0]["id"]
    changes=op(s,"compare",first=ref,second=after)
    assert changes["definition_changed"] and not changes["same_run"]
    assert changes["data"]==[dict(field="amount",kind="removed",breaking_candidate=True)]
    send(s,dict(tier="blocked"),run="second",status=422)
    error=op(s,"compare",first=old_error,second=rows(s)[0]["id"])
    assert error["status_changed"] and error["statuses"]==[409,422]
    pair=dict(first=ref,second=after,expected=2,reduce=True)
    proposal=op(s,"extract",**pair)
    assert proposal["removed"]==["body.comment"] and "suite" not in proposal
    op(s,"extract",409,reviewed="wrong",**pair)
    approved=op(s,"extract",reviewed=proposal["review"],**pair)
    assert not approved["enabled"] and not approved["sent"]
    report=run(s,approved["suite"])
    assert not report["passed"] and report["results"][0]["difference"]["path"]=="/amount"
    manage(s,"restore",expected=2)
    assert run(s,approved["suite"])["passed"]
    assert any(v["kind"]=="missing_required" and v["breaking"] for v in op(s,"infer",ids=[after])["output"]["issues"])
    before=inspect(s)["active"]
    op(s,"purge",expected=3)
    assert inspect(s)["active"]==before and not rows(s)
    op(s,"inspect",404,id=ref)
    assert run(s,approved["suite"])["passed"]
    playback=dict(id=ref,bundle=package["bundle"],digest=package["digest"])
    assert op(s,"play_bundle",**playback)["same"] and rows(s)==[]
    return playback


def detached(s,packet):
    install(s,project)
    assert op(s,"play_bundle",**packet)["same"]
    altered=deepcopy(packet)
    altered["bundle"]["records"][0]["request"]["tier"]="PRIVATE_MARKER"
    op(s,"play_bundle",409,**altered)
    altered["digest"]=hashlib.sha256(json.dumps(altered["bundle"],separators=(",",":"),sort_keys=True).encode()).hexdigest()
    op(s,"play_bundle",403,**altered)
    assert rows(s)==[] and inspect(s)["decisions"]==[]


def clock_effect(s):
    current=deepcopy(project)
    current["services"][0]["behaviors"]["quote"]["branches"][0]["when"]={"field":"time_ms","gte":500}
    install(s,current)
    start(s)
    assert send(s,ms=100)["amount"]==1200
    assert send(s,ms=600)["amount"]==900
    outcome=op(s,"compare",first=1,second=2)
    factors=outcome["replay"]["changed_when_varied_alone"]
    assert factors["clock"] and not factors["request"] and not factors["history"]


def partial(s):
    doc=deepcopy(project)
    add(doc,"cut",[dict(body=dict(status="processing"),delivery=dict(cut_after=5,chunk_bytes=2,interval_ms=20))])
    install(s,doc)
    start(s,routes=["cut"],response=["status"])
    url=urlsplit(s.data)
    conn=http.client.HTTPConnection(url.hostname,url.port,timeout=4)
    conn.request("GET",api+"cut",headers={**s.test,"X-Mock-Run":"trial","X-Mock-Actor":"tester"})
    try:
        conn.getresponse().read()
        raise AssertionError("incomplete response reported success")
    except http.client.IncompleteRead as err:
        assert err.partial
    finally:
        conn.close()
    item=wait(lambda:rows(s),bool)[0]
    assert not item["complete"]
    op(s,"inspect",409,id=item["id"])
    op(s,"infer",409,ids=[item["id"]])
    op(s,"export",409,ids=[item["id"]])
    start(s,ttl_ms=250)
    time.sleep(.3)
    assert op(s,"status")["session"] is None
    start(s,limit=1)
    send(s)
    send(s)
    assert len(rows(s))==2
    op(s,"stop",expected=1)
    send(s)
    assert len(rows(s))==2
    start(s,limit=48)
    for n in range(48):
        send(s,dict(tier="ordinary",comment=str(n)))
    current=op(s,"status")
    assert len(current["rows"])==48 and current["evicted"]==2 and current["session"]["remaining"]==0


if __name__=="__main__":
    with Server(exe,"--services") as s:
        packet=compare(s)
    with Server(exe,"--services") as s:
        detached(s,packet)
    with Server(exe,"--services") as s:
        clock_effect(s)
    with Server(exe,"--services") as s:
        partial(s)
    print("M56A: masked trace, branch and variant coverage, missing and optional fields, status drift, interrupted export, minimized regression and restore passed")
