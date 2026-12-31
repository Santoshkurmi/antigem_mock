"""The request graph and the independent wire client must agree on state."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
from pathlib import Path
import sys
import tempfile
import time
from urllib.parse import urlsplit
from accounts import control,advance
from server import Server,bearer,call
from services import manage,inspect
from service_data import request,info,start_project,order,prefix
from service_client import wait

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-flow.json").read_text())
graph=project["services"][0]["workflows"]
example=dict(method="POST",path="/api/orders",tenant="default",actor="buyer",body=order)


def edit(s,source=project,ops=None,code=200,**params):
    return manage(s,"flow_edit",code,expected=inspect(s)["revision"],service="shop",project=source,edits=ops or [],**params)


def debug(s,source=project,sample=example,**controls):
    return manage(s,"flow_debug",expected=inspect(s)["revision"],service="shop",project=source,sample=sample,controls=controls)


def activate(s,source):
    expected=inspect(s)["revision"]
    preview=manage(s,"preview",expected=expected,project=source)
    assert preview["workflows"]["shop"]["digest"]==edit(s,source)["plan"]["digest"]
    return manage(s,"activate",expected=expected,project=source,reviewed=preview["review"])


def reports(s):
    return manage(s,"flow_status")


def pending(s,run):
    return wait(lambda:next((p for p in reports(s)["pending"] if p["run"]==run),None),lambda v:v is not None)


def headers(run,key=None):
    return {"X-Mock-Run":run,"X-Mock-Actor":"buyer",**({"Idempotency-Key":key} if key else {})}


def step_checks(s):
    source=json.loads(Path("examples/service-data.json").read_text())
    generated=manage(s,"flow_scaffold",expected=1,project=source,service="shop")
    assert generated["project"]["services"][0]["database"]==source["services"][0]["database"]
    assert len(generated["routes"])==15 and generated["plan"]["revision"]==1
    assert debug(s,generated["project"])["answer"]["body"]["total_cents"]==1120
    for op in ["get","create","list","delete","patch","replace"]:
        generic=manage(s,"flow_scaffold",expected=1,project=source,service="shop",
                       route=dict(collection="products",operation=op,flow="handler"))
        assert generic["plan"]["routes"][0]["operation"]==op
        if op=="get":
            record=debug(s,generic["project"],sample=dict(method="GET",path="/api/products/p1",tenant="default",actor="buyer"))
            assert record["answer"]["body"]["price"]==500 and "cost" not in record["answer"]["body"]
    initial=edit(s)
    assert not initial["activated"] and initial["changes"]==[]
    assert initial["plan"]["effects"]["checkout"]["writes"]==["orders","products"]
    assert any(row["path"]=="/api/orders" and row["method"]=="POST" for row in initial["routes"])
    def patch(fn,name,**values):
        return dict(op="put",function=fn,node=name,value={**graph["functions"][fn]["nodes"][name],**values})
    cases=[
        ([patch("checkout","total",flow="checkout")],"flow_cycle"),
        ([patch("checkout","total",value={"ref":"missing"})],"flow_unbound"),
        ([patch("checkout","total",value=123)],"flow_type"),
        ([patch("checkout","prepare",join="payment")],"flow_join_missing"),
        ([patch("checkout","prepare",lanes={name:dict(flow="reserve",value={"ref":"input"}) for name in ["a","b"]})],"flow_resource_conflict"),
        ([dict(op="put",function="checkout",node="orphan",value={"kind":"return","value":{}})],"flow_unreachable"),
        ([patch("reserve","lines",limit=300)],"flow_budget"),
        ([dict(op="entry",function="checkout",node="payment")],"flow_unreachable")
    ]
    for ops,reason in cases:
        actual=edit(s,ops=ops,code=400)
        assert actual["error"]["code"]==reason,(actual,reason)
    partial=debug(s,steps=1)
    assert partial["state"]=="paused" and partial["steps"]==1
    markers=edit(s,ops=[dict(op="breakpoints",value=["checkout.save"])])["project"]
    paused=debug(s,markers)
    assert paused["state"]=="paused" and paused["paused"]["variables"]["total"]==1120
    step=debug(s,markers,steps=paused["steps"]+1,after=paused["steps"]+1)
    assert step["steps"]==paused["steps"]+1 and step["trace"][-1]["id"]=="checkout.save"
    traced=debug(s,markers,ignore_breakpoints=True)
    assert traced["answer"]["status"]==201 and traced["answer"]["body"]["total_cents"]==1120
    assert traced["events"]==[dict(name="order_created",data=dict(order="o1",subtotal=1400,total_cents=1120))]
    assert traced["elapsed_ms"]==25 and not traced["committed"]
    assert [row["id"] for row in traced["trace"][:5]]==["channel.channel","channel.gate","channel.ok","validate.check","validate.ok"]
    assert len({r["lane"] for r in traced["trace"] if "lane" in r})==2
    hidden=debug(s,sample=dict(example,body=dict(order,password="PRIVATE_MARKER")),steps=1)
    assert "PRIVATE_MARKER" not in str(hidden) and "[masked]" in str(hidden)
    cancelled=debug(s,cancel_at="line.cost")
    assert cancelled["state"]=="cancelled" and len(cancelled["changes"])==1 and not cancelled["committed"]
    assert info(s)["events"]==0
    invalid=debug(s,sample=dict(example,body=dict(items=[])))
    assert invalid["state"]=="rejected" and invalid["answer"]["status"]==422
    # Typed edits and applying the resulting source go through the same compiler.
    changed=edit(s,ops=[patch("pricing","offer",value=10)])
    assert changed["changes"] and changed["plan"]["functions"]["pricing"]["revision"]==2
    direct=edit(s,changed["project"],baseline=graph)
    assert direct["plan"]==changed["plan"] and direct["changes"]==changed["changes"]
    assert debug(s,changed["project"])["answer"]["body"]["total_cents"]==1260
    return changed["project"]


def check(s):
    control(s,"pause")
    v2=step_checks(s)
    query="?filter[price][lte]=500&sort=price&limit=1"
    a=debug(s,sample=dict(method="GET",path="/api/products"+query,tenant="default",actor="buyer"))
    actual,_=request(s,"products"+query,headers=headers("debug"))
    assert a["answer"]["body"]==actual and [p["id"] for p in actual["data"]]==["p1"] and actual["total"]==2
    more=query+"&cursor="+actual["next"]
    assert request(s,"products"+more,headers=headers("debug"))[0]["data"][0]["id"]=="p2"
    request(s,"products"+more.replace("500","900"),headers=headers("debug"),code=409)
    second=bearer(s.issue(label="B",scopes=["service"],ttl_seconds=90)["test"])
    request(s,"products"+more,headers={**headers("debug"),**second},code=409)
    assert request(s,"products",headers=second)[0]["total"]==1
    with ThreadPoolExecutor() as pool:
        denied=pool.submit(request,s,"orders","POST",dict(order,decline=True),402,headers("rejected","invalid"))
        assert pending(s,"rejected")["staged"]==2
        advance(s,25)
        assert denied.result(timeout=4)[0]["error"]["code"]=="payment_declined"
    request(s,"orders","POST",dict(items=[]),422,headers("rejected","invalid"))
    request(s,"orders","POST",order,403,{**headers("rejected"),"X-Fixture-Channel":"blocked"})
    assert info(s,"rejected")["events"]==0 and request(s,"products/p1",headers=headers("rejected"))[0]["stock"]==1
    # Batching must not bypass an operation replaced by a graph.
    request(s,"_batch","POST",[dict(collection="orders",op="create",value=dict(order,total_cents=1))],405,headers("rejected"))
    url=urlsplit(s.data)
    peer=http.client.HTTPConnection(url.hostname,url.port,timeout=4)
    replay=headers("retry","committed")
    peer.request("POST",prefix+"orders",json.dumps(order),{**s.test,**replay,"Content-Type":"application/json"})
    preview=pending(s,"retry")
    assert preview["staged"]==3 and preview["events"]==1 and preview["wait_ms"]==25
    assert info(s,"retry")["counts"]["orders"]==0
    advance(s,25)
    wait(lambda:info(s,"retry"),lambda v:v["counts"]["orders"]==1)
    # Discard the committed response without reading its status or body.
    peer.close()
    receipt=request(s,"orders","POST",order,201,replay)[0]
    assert receipt["total_cents"]==1120 and receipt["id"]=="o1" and reports(s)["history"][-1]["state"]=="replayed"
    request(s,"orders","POST",dict(order,coupon="new"),409,replay)
    for product in ("p1","p3"):
        assert request(s,"products/"+product,headers=replay)[0]["stock"]==0
    assert info(s,"retry")["events"]==info(s,"retry")["receipts"]==1
    with ThreadPoolExecutor(max_workers=4) as pool:
        def issue(run,body=order,key="hold",status=201):
            return pool.submit(request,s,"orders","POST",body,status,headers(run,key))
        cancelling=issue("cancel",status=409)
        staged=pending(s,"cancel")
        assert staged["staged"]==3
        manage(s,"flow_cancel",409,expected=0,id=staged["id"])
        manage(s,"flow_cancel",expected=1,id=staged["id"])
        assert cancelling.result(timeout=4)[0]["error"]["code"]=="flow_cancelled"
        assert info(s,"cancel")["receipts"]==info(s,"cancel")["events"]==0
        assert request(s,"products/p1",headers=headers("cancel"))[0]["stock"]==1
        single=dict(items=[dict(id="p2",quantity=1)])
        # Both requests stage against the same initial data before the clock moves.
        def race(identity):
            conn=http.client.HTTPConnection(url.hostname,url.port,timeout=4)
            try:
                conn.request("POST",prefix+"orders",json.dumps(single),{**s.test,**headers("race",identity),
                             "X-Mock-Actor":identity,"Content-Type":"application/json"})
                answer=conn.getresponse()
                return answer.status,json.loads(answer.read())
            finally:
                conn.close()
        racers=[pool.submit(race,v) for v in ("left","right")]
        wait(lambda:reports(s)["pending"],lambda v:len(v)==2)
        advance(s,25)
        answers=sorted(j.result(timeout=4) for j in racers)
        assert [a[0] for a in answers]==[201,409] and answers[0][1]["total_cents"]==500
        assert info(s,"race")["counts"]["orders"]==1 and info(s,"race")["events"]==1
        assert request(s,"products/p2",headers=headers("race"))[0]["stock"]==0
        assert activate(s,v2)["revision"]==2
        old=issue("pinned")
        assert pending(s,"pinned")["workflow_revision"]==2
        patch=dict(op="function",function="pricing",value=graph["functions"]["pricing"])
        restored=edit(s,v2,[patch])["project"]
        assert restored["services"][0]["workflows"]["functions"]["pricing"]["revision"]==3
        assert activate(s,restored)["revision"]==3
        assert debug(s,v2)["answer"]["body"]["total_cents"]==1260
        assert debug(s,restored)["answer"]["body"]["total_cents"]==1120
        new=issue("fresh")
        assert pending(s,"fresh")["workflow_revision"]==3
        advance(s,25)
        assert old.result(timeout=4)[0]["total_cents"]==1260
        assert new.result(timeout=4)[0]["total_cents"]==1120
    assert reports(s)["pending"]==[]


def revoked():
    protected=json.loads(Path("examples/service-collection-shop.json").read_text())
    protected["services"][0]["workflows"]=graph
    with Server(exe,"--services","--service-storage","memory") as s:
        control(s,"pause")
        activate(s,protected)
        def account(action,**params):
            return call(s.control,"/control/v1/service-identities",s.owner,"POST",dict(action=action,expected=1,**params))
        handle=account("provision",key_id=1,ttl_ms=60000,service="shop",subject="ada")["handle"]
        private=account("reveal",handle=handle)
        auth={"X-Mock-Service-Key":s.keys["test"],"X-Api-Key":private["api_key"],**headers("revoked","secretcase")}
        with ThreadPoolExecutor() as pool:
            attempt=pool.submit(request,s,"orders","POST",order,401,auth)
            assert pending(s,"revoked")["events"]==1
            account("revoke",handle=handle)
            advance(s,25)
            assert attempt.result(timeout=4)[0]["error"]["code"]=="app_unauthorized"
        assert info(s,"revoked","north")["counts"]["orders"]==0
        assert not any(x in str(reports(s)) for x in [*private.values(),handle,"secretcase"])


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        args=start_project(Path(tmp),"flow",project)
        with Server(exe,*args) as server:
            check(server)
        with Server(exe,*args) as server:
            original=request(server,"orders","POST",order,201,headers("retry","committed"))[0]
            assert original["total_cents"]==1120 and info(server,"retry")["counts"]["orders"]==1
            assert info(server,"cancel")["counts"]["orders"]==0
        with Server(exe,*args,"--service-storage","readonly") as server:
            request(server,"orders","POST",order,403,headers("locked"))
            assert info(server,"locked")["events"]==0
            assert request(server,"products",headers=headers("locked"))[0]["total"]==3
    revoked()
    print("M54D: typed compiler, reusable flows, breakpoints, S02, S06, S07, rollback, concurrent buyers, pinned revision and restart passed")
