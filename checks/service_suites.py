"""A suite uses actual service calls, isolated matrix rows and independent oracles."""
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from xml.etree import ElementTree
from server import Server,call
from services import inspect,manage
from service_data import start_project,request,info,order
from service_client import wait,client
from service_behavior import add,example,wire,install
from service_collections import shop as buyer,checkout,bind

exe=str(Path(sys.argv[1]).resolve())


def source(name):
    return json.loads(Path("examples/"+name+".json").read_text())


def op(s,action,code=200,**fields):
    return client(s,"suite_"+action,code,**fields)


def begin(s,suite,**selection):
    batch=dict(suite=suite,expected=inspect(s)["revision"],**selection)
    plan=op(s,"validate",batch=batch)
    job=op(s,"run",batch=batch,reviewed=plan["review"])
    assert job["state"]=="running" and job["order"]==plan["order"]
    return job["id"]


def finish(s,id):
    return wait(lambda:op(s,"status",id=id),lambda v:v["state"]!="running")


def run(s,suite,**selection):
    return finish(s,begin(s,suite,**selection))


def cli(ready,file,*args,code=0):
    result=subprocess.run([exe,"suite",str(ready),str(file),*args],capture_output=True,timeout=15)
    assert result.returncode==code,(result.returncode,result.stderr[:160],result.stdout[:360])
    return result.stdout.decode()


def shop(s,ready):
    sample=source("service-suite")
    assert op(s,"template",name="shop")["suite"]==sample
    baseline=info(s)
    r=run(s,sample)
    assert r["passed"] and r["completed"]==4,r
    assert r["pin"]["project"]=="flow-shop" and r["pin"]["storage"]=="persistent"
    cases={row["id"]:row for row in r["results"]}
    assert cases["purchase-0"]["steps"][0]["recovered"]
    assert cases["wrong-0"]["difference"]==dict(step="buy",code="json",path="/total_cents",expected=1121,actual=1120)
    assert info(s)==baseline
    assert op(s,"restore",id=r["id"])["suite"]==sample
    original=Path("examples/service-suite.json")
    first=json.loads(cli(ready,original,"--format","json"))
    assert first["order"]==r["order"]
    assert first["review"]==r["review"]
    status=cli(ready,original,"--only","purchase-0")
    assert "PASS purchase-0" in status
    output=ElementTree.fromstring(cli(ready,original,"--format","junit"))
    assert output.get("tests")=="4" and output.get("failures")=="0"
    cli(ready,original,"--expected","0",code=2)


def suite(cases):
    return dict(schema="antigem.api-suite/v1",id="testing",environment="local",seed=137,cases=cases)


def step(id,path,method="GET",status=200,body=None,**opts):
    req=dict(url=path,method=method)
    if body is not None:
        req["body"]=body
    return dict(id=id,status=status,request=req,**opts)


def scenario(name,steps,service="shop",**opts):
    return dict(id=name,service=service,steps=steps,**opts)


def test_data(s,ready,folder):
    item=dict(id="p5",name="Book",price=550,stock=3,sku="B5",description="Initial")
    create=step("create","/api/products","POST",201,dict(kind="form",fields=[[k,str(v)] for k,v in item.items()]))
    patch=step("patch","/api/products/p5","PATCH",200,dict(kind="json",value=dict(price=610)))
    replacement={k:v for k,v in item.items() if k!="description"}
    put=step("replace","/api/products/p5","PUT",200,dict(kind="json",value=replacement))
    delete=step("drop","/api/products/p5","DELETE")
    check=step("gone","/api/products/p5",status=404)
    crud=scenario("crud",[patch,put],setup=[create],teardown=[delete,check],assertions={
        "create":dict(data={"/counts/products":4}),
        "patch":dict(body=dict(item,price=610)),
        "replace":dict(absent=["/description"]),
        "gone":dict(data={"/counts/products":3})})
    filtering=scenario("filter",[step("list","/api/products?filter[price][lte]=500&sort=price&limit=1")],
                       assertions={"list":dict(json={"/total":2,"/data/0/id":"p1"},no_effects=True)})
    unexpected=scenario("unwanted",[create],assertions={"create":dict(no_effects=True)},negative=dict(code="unexpected_write",step="create"))
    missing=scenario("missing",[create],assertions={"create":dict(data={"/events":2})},negative=dict(code="data",step="create"))
    stale=scenario("invalid",[step("negative","/api/products","POST",422,dict(kind="json",value=dict(item,price=-2)))],
        assertions={"negative":dict(no_effects=True)})
    test=suite([crud,filtering,unexpected,missing,stale])
    normal=run(s,test)
    assert normal["passed"],[(v["id"],v["difference"]) for v in normal["results"]]
    byid={r["id"]:r for r in normal["results"]}
    assert byid["missing-0"]["difference"]["path"]=="/events"
    assert [v["phase"] for v in byid["crud-0"]["steps"]]==["setup","main","main","teardown","teardown"]
    request(s,"products/p5",code=404)
    parts=[run(s,test,shard=dict(index=i,total=2)) for i in [1,2]]
    assert all(v["passed"] for v in parts)
    assert parts[0]["order"]==normal["order"][::2] and parts[1]["order"]==normal["order"][1::2]
    assert set(r["id"] for p in parts for r in p["results"])==set(byid)
    other=run(s,dict(test,seed=99))
    assert other["order"]!=normal["order"] and other["digest"]!=normal["digest"]
    op(s,"validate",400,batch=dict(suite=test,expected=1,shard=dict(index=0,total=2)))
    op(s,"validate",400,batch=dict(suite=suite([dict(crud,retries=1)]),expected=1))
    op(s,"validate",409,batch=dict(suite=test,expected=0))
    op(s,"run",409,batch=dict(suite=test,expected=1),reviewed=other["review"])
    wrong=source("service-suite")
    wrong["cases"][-1].pop("negative")
    wrong["cases"][0]["assertions"]["read"]["json"]["/total_cents"]=1121
    file=folder/"wrong.json"
    file.write_text(json.dumps(wrong))
    failed=json.loads(cli(ready,file,"--format","json","--only","purchase-0",code=1))
    assert not failed["passed"] and failed["completed"]==1
    issue=failed["results"][0]["difference"]
    assert issue["expected"]==1121 and issue["actual"]==1120
    report=ElementTree.fromstring(op(s,"report",id=failed["id"],format="junit")["text"])
    assert report.get("failures")=="1" and "/total_cents" in report.find("./testcase/failure").get("message")
    assert "--only purchase-0" in op(s,"report",id=failed["id"],format="text")["text"]
    copy=op(s,"restore",id=failed["id"])["suite"]
    assert copy==wrong
    copy["cases"][0]["assertions"]["read"]["json"]["/total_cents"]=1120
    assert run(s,copy,only="purchase-0")["passed"]
    assert json.loads(file.read_text())==wrong
    negative=dict(unexpected,assertions={})
    assert run(s,suite([negative]))["results"][0]["difference"]["code"]=="negative_not_detected"
    assert info(s)["counts"]["orders"]==0 and info(s)["counts"]["products"]==3
    value=op(s,"boundary",service="shop",path="/api/products",schema=dict(type="object",required=["price"],
        properties=dict(price=dict(type="integer",minimum=1,maximum=9))),sample=dict(price=5))
    assert value["review_required"] and len(value["variants"])>=6
    assert all(v["steps"][0]["status"] is None for v in value["suite"]["cases"])
    op(s,"validate",400,batch=dict(suite=value["suite"],expected=1))
    for item in ["PRIVATE_MARKER","mock-test-hidden","../personal"]:
        op(s,"validate",400,batch=dict(suite=suite([dict(crud,variables=dict(data=item))]),expected=1))


def test_streams(s):
    doc=deepcopy(example)
    messages=[{"index":i} for i in range(3)]
    for path,encoding in [("stream","sse"),("lines","ndjson")]:
        add(doc,path,[dict(encoding=encoding,event="change" if encoding=="sse" else None,body=dict(index={"$get":"index"}),repeat=3,delivery=dict(chunk_bytes=5,interval_ms=1))])
    add(doc,"cut",[dict(encoding="sse",event="change",body=dict(index={"$get":"index"}),repeat=3,delivery=dict(chunk_bytes=4,interval_ms=2,cut_after=8))])
    add(doc,"closed",[dict(body="never",delivery=dict(disconnect_before=True))])
    add(doc,"retry",[dict(body=dict(ok=False)),dict(body=dict(ok=True))],"sequence")
    add(doc,"bytes",[dict(encoding="binary",body="AAEC/w==")])
    add(doc,"private",[dict(body=dict(price=100),cookie=dict(name="fixture_theme",value="blue"))])
    install(s,doc)
    def case(name,path,expect,negative=None,**opts):
        c=scenario(name,[step("read","/"+path)],"sales",assertions=dict(read=expect),**opts)
        if negative:
            c["negative"]=dict(step="read",code=negative)
        return c
    data=suite([case("ordered","stream",dict(frames=messages,min_ms=1,max_ms=2500)),
        case("partial","cut",dict(frames=messages),"stream_incomplete"),
        case("missing","stream",dict(frames=messages+[dict(index=3)]),"frames"),
        case("swapped","lines",dict(frames=list(reversed(messages))),"frames"),
        case("privacy","private",dict(privacy=True),"privacy"),
        case("binary","bytes",dict(bytes=4,sha256=hashlib.sha256(bytes([0,1,2,255])).hexdigest())),
        case("ready","retry",dict(json={"/ok":True},eventually=dict(deadline_ms=1200,interval_ms=20,attempts=3))),
        case("exhausted","bytes",dict(bytes=5,eventually=dict(deadline_ms=1200,interval_ms=20,attempts=3)),"bytes",retries=1)])
    result=run(s,data)
    assert result["passed"],[(v["id"],v["difference"]) for v in result["results"]]
    rows={r["id"]:r for r in result["results"]}
    assert rows["ready-0"]["steps"][0]["attempts"]==2
    assert rows["exhausted-0"]["steps"][0]["attempts"]==3
    no_response=run(s,suite([case("closed","closed",dict(frames=messages),"stream_incomplete")]))
    assert not no_response["passed"] and no_response["results"][0]["difference"]["code"]=="transport_failed"
    independent=wire(s,"/stream")[0]
    assert [json.loads(line[6:]) for line in independent.splitlines() if line.startswith(b"data: ")]==messages
    fail=run(s,suite([case("wrong","bytes",dict(bytes=6),retries=2)]))
    assert not fail["passed"] and fail["results"][0]["attempt"]==3 and len(fail["results"][0]["prior_failures"])==2
    slow=scenario("stop",[step("wait","/bytes",wait_ms=4500)],"sales")
    started=begin(s,suite([slow]))
    wait(lambda:op(s,"status",id=started),lambda v:v.get("current") is not None)
    partial=op(s,"report",id=started,format="junit")
    assert partial["partial"] and ElementTree.fromstring(partial["text"]).get("errors")=="1"
    op(s,"cancel",id=started)
    assert finish(s,started)["state"]=="cancelled"
    op(s,"cancel",409,id=started)
    markdown=op(s,"report",id=started,format="markdown")["text"]
    assert "cancelled" in markdown and "mock-test-" not in markdown
    assert run(s,data,only="ordered-0")["passed"]


def test_identity(s):
    install(s,buyer)
    private=bind(s)
    suite_doc=suite([dict(id="buyer",collection=checkout)])
    op(s,"validate",403,batch=dict(suite=suite_doc,expected=1))
    result=run(s,suite_doc,bindings={"buyer":private})
    assert result["passed"],result["results"]
    for form in ["json","markdown","text","junit"]:
        raw=op(s,"report",id=result["id"],format=form)["text"]
        assert not any(word in raw for word in (private,"mock-test-","app_session","access_token","refresh_token","PRIVATE_MARKER"))
    assert private not in str(op(s,"restore",id=result["id"]))


def test_nonjson(s):
    from base64 import b64encode
    doc=source("service-uploads")
    doc["services"].extend(source("services")["services"])
    install(s,doc)
    asset=Path("fixtures/media/chart-16x12.png").read_bytes()
    upload=dict(kind="binary",media="image/png",base64=b64encode(asset).decode())
    profile=source("service-actions")["actions"][0]
    call(s.control,"/control/v1/service-actions",s.owner,"POST",dict(action="action_define",expected=1,profile=profile))
    image=scenario("image",[step("photo","/photo","POST",200,upload)],"listings",
        assertions={"photo":dict(data={"/files":1},json={"/pixels":192})})
    invoke=scenario("fixture",[step("invoke","/_actions/thumbnail","POST",200,dict(kind="json",value=dict(
        id="sample",mode="fixture",input=dict(image="sample.png"))))],"inventory",
        assertions=dict(invoke=dict(json={"/result/width":240},data={"/actions":1})))
    result=run(s,suite([image,invoke]))
    assert result["passed"],result["results"]
    assert manage(s,"attachments")["files"]==0
    assert b64encode(asset).decode() not in op(s,"report",id=result["id"],format="json")["text"]


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as root:
        folder=Path(root)
        ready=folder/"instance"
        args=start_project(folder,source=source("service-flow"))
        initial={p:p.read_bytes() for p in folder.rglob("*") if p.is_file()}
        with Server(exe,*args,"--ready",str(ready)) as s:
            shop(s,ready)
            test_data(s,ready,folder)
        with Server(exe,*args) as s:
            assert run(s,source("service-suite"))["passed"]
            assert info(s)["counts"]["orders"]==0
        assert all(p.read_bytes()==raw for p,raw in initial.items())
    with Server(exe,"--services") as s:
        test_streams(s)
    with Server(exe,"--services") as s:
        test_identity(s)
    with Server(exe,"--services") as s:
        test_nonjson(s)
    print("M56: isolated suites, receipts, missing events, wrong totals, partial streams, seeded shards, CI formats, cancellation and single rerun passed")
