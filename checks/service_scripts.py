"""Exercise reviewed source through real services, a collection and a fresh process."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from accounts import control,advance
from server import Server,call
from services import inspect,manage
from service_data import request,order,info,start_project
from service_client import wait
from service_collections import start,wait as complete,client
from service_sockets import Peer

exe=str(Path(sys.argv[1]).resolve())
path="/control/v1/service-scripts"


def example(name):
    return json.loads(Path(f"examples/{name}.json").read_text())


project=example("service-flow")
for source in ["service-contracts","service-sockets","http-service"]:
    project["services"].extend(example(source)["services"])
spec=example("discount-script")
given=dict(value=1120,now_ms=25,rows=[dict(table="products",id="p1",data=dict(price=500,cost=1))])


def op(s,action,code=200,**args):
    return call(s.control,path,s.owner,"POST",dict(action="script_"+action,**args),code)


def review(s,script=spec,code=200):
    return op(s,"review",code,expected=1,script=script)


def decision(s,v,mode="fixture",code=200):
    return op(s,"decide",code,expected=1,id=v["id"],reviewed=v["digest"],mode=mode)


def grant(s,script=spec,mode="fixture"):
    v=review(s,script)
    assert v["lint"] and not v["enabled"] and v["approval_required"]
    decision(s,v,mode)
    return dict(id=v["id"],expected=1,reviewed=v["digest"])


def revoke(s,id):
    return op(s,"revoke",id=id,expected=1)


def evaluate(s,args,context=given,**params):
    job=op(s,"test",**args,context=context,**params)
    return wait(lambda:op(s,"result",job=job["job"]),lambda row:row["state"]!="pending")


def fixtures(s):
    assert op(s,"status")["approved"]==[]
    old=review(s)
    new=review(s,dict(spec,seed=43))
    assert old["digest"]!=new["digest"]
    decision(s,old,code=409)
    decision(s,new,"deny")
    op(s,"test",409,expected=1,id=spec["id"],reviewed=old["digest"],context=given)
    review(s,dict(spec,source="return ("),400)
    for source in ["return fetch('test')","return process.env","return require('fs')",
                   "return new Date()","return pm.variables","import x from 'y'","return 'PRIVATE_MARKER'"]:
        review(s,dict(spec,source=source),403)
    for field in ("cost","absent"):
        review(s,dict(spec,reads=[dict(table="products",id="p1",fields=[field])]),400)
    review(s,dict(spec,target="line.cost"),400)
    review(s,dict(spec,access=["network"]),403)
    review(s,dict(spec,source="x"*8200),400)
    accepted=grant(s)
    decision(s,old,code=409)
    out=evaluate(s,accepted)
    assert out["state"]=="done" and out["passed"] and out["output"]["value"]==840,out
    trace=evaluate(s,accepted,breakpoint="discount")
    assert trace["state"]=="paused" and trace["output"]["paused"]["value"]["time"]==25
    assert evaluate(s,accepted,breakpoint="discount")["output"]==trace["output"]
    assert not evaluate(s,accepted,{**given,"rows":[dict(table="products",id="p1",data={"price":1})]})["passed"]
    pending=op(s,"test",**accepted,context=given,delay_ms=2000)
    assert op(s,"cancel",job=pending["job"])["state"]=="cancelled"
    assert op(s,"result",job=pending["job"])["state"]=="cancelled"
    op(s,"cancel",409,job=pending["job"])
    exported=op(s,"export",id="loyalty")
    assert not exported["enabled"] and "digest" not in exported and "cost" not in str(exported)
    revoke(s,"loyalty")
    op(s,"test",409,**accepted,context=given)
    for source in ["return 0/0","return () => 0","return api.vars.get('x')","return api.request","return api.db.get('products','p4')",
                   "api.emit('unknown',{}); return 1","return 'x'.repeat(17000)",
                   "return 'x'.repeat(20000000)","while(true){}","return {password:'unsafe'}"]:
        rule=grant(s,dict(spec,source=source))
        result=evaluate(s,rule)
        assert result["state"]=="failed" and not result["passed"],(source,result)
        if "while" in source or "17000" in source:
            assert result["error"]=="script_budget",result
        revoke(s,"loyalty")
    rule=grant(s,dict(spec,source="return api.db.get('products','p1').cost === undefined"))
    assert evaluate(s,rule)["output"]["value"] is True
    revoke(s,"loyalty")
    return trace["output"],exported["script"],accepted


def process(s):
    control(s,"pause")
    grant(s,spec,"live")
    event=dict(spec,id="notice",target="checkout.summary",events=["loyalty"],reads=[],
               source="api.emit('loyalty', {total:api.value.total_cents}); return api.value")
    grant(s,event,"live")
    headers={"Idempotency-Key":"unique","X-Mock-Run":"discount"}
    def create(pool,status):
        job=pool.submit(request,s,"orders","POST",order,status,headers)
        wait(lambda:manage(s,"flow_status"),lambda v:len(v["pending"])==1)
        return job
    with ThreadPoolExecutor() as pool:
        first=create(pool,409)
        revoke(s,"notice")
        advance(s,25)
        assert first.result(timeout=4)[0]["error"]["code"]=="flow_cancelled"
        assert info(s,"discount")["counts"]["orders"]==0
        grant(s,event,"live")
        second=create(pool,201)
        advance(s,25)
        assert second.result(timeout=4)[0]["total_cents"]==840
    assert info(s,"discount")["counts"]["orders"]==1
    assert request(s,"orders","POST",order,201,headers)[0]["total_cents"]==840
    assert request(s,"orders",headers={"X-Mock-Run":"discount"})[0]["data"][0]["total_cents"]==840
    control(s,"resume")


def service(s):
    slot="/services/v1/delivery/slots/1"
    def api(quantity=2,code=201):
        return call(s.data,slot,s.test,"POST",dict(start=1,end=2,quantity=quantity,unit="bag"),code)
    def hook(kind,source):
        return dict(schema=spec["schema"],id=kind,service="delivery",target="book",hook=kind,
                    access=["value","request","response"],source=source)
    assert api()["quantity"]==2
    grant(s,hook("validation","return api.request.body.quantity <= 5"),"live")
    assert api(6,422)["error"]["code"]=="script_validation"
    grant(s,hook("mapping","return {...api.value,quantity:api.request.fields.quantity * 2}"),"live")
    grant(s,hook("response","return {...api.response.body,units:api.value.quantity+1}"),"live")
    assert api()["units"]==5
    grant(s,hook("response","return {quantity:0}"),"live")
    assert api(code=422)["error"]["code"]=="script_validation"
    revoke(s,"response")
    grant(s,dict(hook("response","return {phrase:api.request.fields.phrase}"),service="catalog",target="search"),"live")
    result=call(s.data,"/services/v1/catalog/v1/stores/12/search?tag=blue&filter[price][gte]=50",
                {**s.test,"Content-Type":"application/x-www-form-urlencoded"},"POST","q=linen&active=true")
    assert result==dict(phrase="linen")
    grant(s,dict(hook("socket","return {from:api.event.data,ready:api.value.available}"),service="updates",
                 target="question",access=["event","value"]),"live")
    peer=Peer(s)
    try:
        peer.send(dict(op="publish",event="question",id="ask",data="stock"))
        peer.kind("accepted")
        assert peer.event("answer")["data"]=={"from":"stock","ready":True}
    finally:
        peer.close()


def collection(s):
    value=deepcopy(example("service-collection")["steps"][4]["request"]["body"]["value"])
    c=dict(schema="antigem.collection/v1",id="prices",service="shop",environments=dict(local={}),
           start="buy",steps=[dict(id="buy",status=201,request=dict(method="POST",url="/api/orders",
           body=dict(kind="json",value={**value,"coupon":"regular"})))])
    def rule(hook,source):
        return dict(schema=spec["schema"],id=hook,service="shop",target="prices.buy",hook=hook,variables=["rate"],
                    access=["value","response","assert"],source=source)
    grant(s,rule("pre_request","api.vars.set('rate','SAVE20'); return {...api.value,coupon:api.vars.get('rate')}"),"live")
    post=rule("post_response","api.assert('total',api.vars.get('rate')==='SAVE20' && api.response.body.total_cents===840); return true")
    grant(s,post,"live")
    paused=complete(s,start(s,c,interrupt_after="buy",keep_runs=True))
    assert paused["state"]=="reconcile",paused
    result=complete(s,client(s,"resume",id=paused["id"],checkpoint=paused["checkpoint"],reconcile=True))
    assert result["passed"] and result["results"][0]["recovered"],result
    assert result["results"][0]["assertions"][0]["actual"] is True and info(s,result["runs"][0])["counts"]["orders"]==1
    grant(s,dict(post,source=post["source"].replace("840","841")),"live")
    bad=complete(s,start(s,c))
    assert not bad["passed"] and bad["results"][0]["error"]=="script_assertion",bad
    assert bad["results"][0]["assertions"][0]["actual"] is False


def main():
    with Server(exe,"--services") as s:
        status=op(s,"status")
        assert not status["enabled"]
        review(s,code=403)
    if not status["available"]:
        denied=subprocess.run([exe,"serve","--services","--scripts"],capture_output=True,timeout=4)
        assert denied.returncode and b"script_disabled" in denied.stderr
        print("M55B: engine absent, startup and evaluation denied")
        return
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        args=start_project(root,source=project)+["--scripts"]
        with Server(exe,*args) as s:
            trace,exported,old=fixtures(s)
            process(s)
            service(s)
            collection(s)
            assert op(s,"status")["approved"]
        with Server(exe,*args) as s:
            assert not op(s,"status")["approved"]
            op(s,"test",409,**old,context=given)
            new=grant(s,exported)
            assert new["reviewed"]!=old["reviewed"]
            assert evaluate(s,new,breakpoint="discount")["output"]==trace
            assert info(s,"discount")["counts"]["orders"]==1
            grant(s,spec,"live")
            assert not op(s,"disable")["enabled"]
            assert not op(s,"status")["approved"]
            review(s,code=403)
            assert request(s,"orders","POST",order,201)[0]["total_cents"]==1120
            assert all(b"api.checkpoint" not in p.read_bytes() for p in root.rglob("*") if p.is_file())
    print("M55B: seven hooks, actor projections, OS isolation, checkpoint replay, cancellation, bounded execution, assertion failure and receipt recovery passed")


if __name__=="__main__":
    main()
