"""Exercise contract diagnostics with synthetic clients independent of the compiler."""
import json
import http.client
import socket
import sys
from pathlib import Path
from copy import deepcopy

from services import inspect, manage
from server import Server,call
from urllib.parse import urlsplit

exe=str(Path(sys.argv[1]).resolve())
guide=json.loads(Path("examples/service-contracts.json").read_text())
spec=json.loads(Path("examples/service-openapi.json").read_text())
route="/services/v1/delivery/slots/1"
good=dict(quantity="3",start=10,end=11,comment=None)


def activate(s,project):
    n=inspect(s)["revision"]
    preview=manage(s,"preview",expected=n,project=project)
    return manage(s,"activate",expected=n,project=project,reviewed=preview["review"])


def check(s):
    def request(body,code=201,target=route,**headers):
        return call(s.data,target,dict(s.test,**headers),"POST",body,code)
    def errors(body,*expected,code=422,**headers):
        response=request(body,code,**headers)
        assert response["error"]["code"]=="validation_failed"
        issues=response["error"]["issues"]
        assert [(v["path"],v["code"]) for v in issues]==list(expected),issues
        return issues
    activate(s,guide)
    assert request(good)==dict(quantity=3,unit="box",start=10)
    errors(dict(start=10,end=11),("/body/quantity","required"))
    errors(dict(good,comment=""),("/body/comment","minLength"))
    errors(dict(good,quantity=None),("/body/quantity","type"))
    errors(dict(good,quantity="03"),("/body/quantity","type"))
    errors(dict(good,unit="x"),("/body/unit","enum"))
    errors(dict(good,express=True),("/body/zone","required"))
    errors(dict(good,zone="XX99"),("/body/zone","pattern"))
    errors(dict(good,quantity=11,comment="",end=1),
           ("/body/comment","minLength"),("/body/quantity","maximum"),("/body/start","lt"))
    issues=errors(dict(good,end=10),("/body/start","lt"),**{"Accept-Language":"es"})
    assert issues[0]["message"]=="Elige una hora de fin posterior."
    assert "UNTRUSTED" not in str(errors(dict(good,UNTRUSTED="private"),("/body","additionalProperties")))
    fast=deepcopy(guide)
    contract=fast["services"][0]["contracts"]["book"]
    contract.update(fail_fast=True,statuses={"minLength":400})
    activate(s,fast)
    errors(dict(good,comment="",quantity=88),("/body/comment","minLength"),code=400)
    broken=deepcopy(guide)
    broken["services"][0]["document"]["routes"][0]["response"]["records"]=[{"quantity":0}]
    activate(s,broken)
    errors(good,("/output/quantity","minimum"),code=500)
    broken["services"][0]["contracts"]["book"]["negative"]=True
    activate(s,broken)
    assert request(good)=={"quantity":0}
    assert inspect(s)["decisions"][-1]["negative_fixture"]
    target=urlsplit(s.data)
    connection=http.client.HTTPConnection(target.hostname,target.port,timeout=4)
    try:
        connection.request("POST",route,body=json.dumps(good),headers={**s.test,"Content-Type":"application/json"})
        tagged=connection.getresponse()
        assert tagged.getheader("x-service-negative")=="invalid_output"
        assert json.loads(tagged.read())=={"quantity":0}
    finally:
        connection.close()
    # Input body, header, query, cookie, event, file, identity and foreign-reference checks.
    obj=lambda field,schema:dict(type="object",properties={field:schema},required=[field])
    contract=dict(schema="antigem.contract/v1",inputs={
        "event":obj("ids",dict(type="array",items=dict(type="integer"),uniqueItems=True)),
        "form":obj("code",dict(type="string",minLength=1)),
        "header":obj("x-client-a",dict(enum=["7"])),
        "cookie":obj("fixture_role",dict(enum=["buyer"])),
        "query":obj("page",dict(pattern="^[0-9]+$")),
        "files":obj("photo",dict(type="array",minItems=1,maxItems=1,items=obj("width",dict(maximum=128))))},
        checks=[dict(op="eq",path="/body/user",right="/claim/subject"),
                dict(op="in",path="/body/country",values=["NP","IN"])])
    context=dict(event=dict(ids=[1,2]),form=dict(code="Z"),header={"x-client-a":"7"},
                 cookie=dict(fixture_role="buyer"),query=dict(page="1"),files=dict(photo=[dict(width=32)]),
                 body=dict(user="ada",country="NP"),claim=dict(subject="ada"))
    assert manage(s,"validate",contract=contract,context=context)["valid"]
    required_output=dict(contract,output={"type":"object"})
    assert manage(s,"validate",contract=required_output,context=context)["valid"]
    assert not manage(s,"validate",contract=required_output,context=context,output=None)["valid"]
    bad=deepcopy(context)
    bad["event"]["ids"]=[1,1]
    bad["files"]["photo"]=[dict(width=132)]
    bad["body"]=dict(user="ben",country="xx")
    result=manage(s,"validate",contract=contract,context=bad)
    assert [i["code"] for i in result["report"]["error"]["issues"]]==["uniqueItems","maximum","eq","in"]
    # Changing an input or output contract must never publish uploaded data.
    upload=json.loads(Path("examples/service-uploads.json").read_text())
    upload["id"]=guide["id"]
    service=upload["services"][0]
    service["contracts"]={"photo":dict(schema="antigem.contract/v1",output=obj("wrong",dict(type="integer")))}
    activate(s,upload)
    png=Path("fixtures/media/chart-16x12.png").read_bytes()
    for code in [500,422]:
        r=call(s.data,"/services/v1/listings/photo",dict(s.test,**{"Content-Type":"image/png"}),
               "POST",png,code)
        assert r["error"]["stage"]==("output" if code==500 else "input")
        assert manage(s,"attachments")["files"]==0
        if code==500:
            service["contracts"]["photo"]["inputs"]={"files":obj("image",dict(type="array",maxItems=0))}
            activate(s,upload)


def exchange(s):
    args=dict(id="store",service="stock",auth="default")
    draft=manage(s,"openapi_import",document=spec,**args)
    assert draft["review_required"] and inspect(s)["active"] is None
    original=draft["project"]
    report=manage(s,"openapi_export",project=original,service="stock",samples=draft["samples"])
    rebuilt=manage(s,"openapi_import",document=report["document"],**args)
    assert rebuilt["project"]==original and rebuilt["samples"]==draft["samples"]
    schema=original["services"][0]["contracts"]["reserve"]["inputs"]["body"]
    candidates=manage(s,"cases",schema=schema,sample={"quantity":3})
    expected={"positive":True,"quantity-missing":False,"quantity-null":False,"quantity-minimum":True,
              "quantity-below":False,"quantity-maximum":True,"quantity-above":False}
    assert {c["id"]:c["valid"] for c in candidates["cases"]}==expected
    activate(s,original)
    def reserve(q,status):
        return call(s.data,"/services/v1/stock/shops/7/reservations",s.test,"POST",{"quantity":q},status)
    assert reserve(1,201)==dict(accepted=True)
    assert reserve(11,422)["error"]["issues"][0]["code"]=="maximum"
    changed=deepcopy(spec)
    changed["components"]["schemas"]["Quantity"]["maximum"]=20
    weakened=manage(s,"openapi_import",document=changed,**args)
    activate(s,weakened["project"])
    assert reserve(11,201)==dict(accepted=True)
    manage(s,"restore",expected=2)
    reserve(11,422)
    active=inspect(s)
    for sub in [{"$ref":"https://example.invalid/schema"},{"$ref":"#/components/schemas/Quantity"},
                {"pattern":"(?=not-supported)"},{"multipleOf":2}]:
        changed["components"]["schemas"]["Quantity"]=sub
        manage(s,"openapi_import",400,document=changed,**args)
    manage(s,"openapi_export",400,project=guide,service="delivery",samples={})
    # Interrupt a real import upload on the authenticated owner endpoint.
    peer=urlsplit(s.control)
    incoming=json.dumps(dict(action="openapi_import",document=spec,**args)).encode()
    with socket.create_connection((peer.hostname,peer.port),timeout=4) as sock:
        headers=(f"POST /control/v1/services HTTP/1.1\r\nHost: {peer.netloc}\r\n"
                 f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
                 f"Content-Length: {len(incoming)}\r\n\r\n").encode()
        sock.sendall(headers+incoming[:len(incoming)//2])
        sock.shutdown(socket.SHUT_WR)
        sock.recv(2048)
    assert inspect(s)==active


with Server(exe,"--services") as server:
    check(server)
    server.shutdown()
with Server(exe,"--services") as server:
    exchange(server)
    server.shutdown()
print("M51C: contracts, ordered failures, file rollback, boundary cases and OpenAPI drift controls passed")
