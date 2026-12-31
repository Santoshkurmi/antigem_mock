"""Conversion checks using independent specimens and an actual fixed local curl."""
import base64
from copy import deepcopy
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import shlex
import subprocess
import sys
from threading import Thread
from server import Server
from services import inspect,manage
from service_client import Echo,OBSERVED,EXE,client,raw,send
from service_collections import start,wait
from postman_schema import PIN

postman=Path("examples/postman-collection.json").read_text()
variables=Path("examples/postman-environment.json").read_text()
current=json.loads(Path("examples/service-collection-inventory.json").read_text())


def op(s,action,code=200,**params):
    return client(s,"exchange_"+action,code,**params)


def convert(s,source,previous=None):
    prior=dict(current=previous) if previous is not None else {}
    stage=op(s,"begin",input=source,**prior)
    assert stage["state"]=="staged" and "draft" not in stage
    stage=op(s,"step",id=stage["id"],count=16)
    assert stage["state"]=="review",stage["report"]
    assert stage["changes"] and not stage["activated"]
    op(s,"accept",409,id=stage["id"],reviewed="stale",**prior)
    accepted=op(s,"accept",id=stage["id"],reviewed=stage["review"],**prior)
    assert accepted["state"]=="accepted" and not accepted["activated"]
    assert "draft" not in stage and accepted["changes"]==stage["changes"]
    op(s,"accept",409,id=stage["id"],reviewed=stage["review"],**prior)
    return accepted


def export(s,fmt,collection,**opts):
    return op(s,"export",format=fmt,collection=collection,environment="local",**opts)["output"]


def wire(s,collection,step,peer):
    req=deepcopy(collection["steps"][step]["request"])
    req["url"]=peer+req["url"]
    req["variables"]={**collection.get("variables",{}),**collection["environments"]["local"],**req.get("variables",{})}
    reply=send(s,req)
    assert reply["state"]=="complete"
    path,method,headers,body=OBSERVED[-1]
    assert raw(reply)==body
    return path,method,headers.get_all("x-line"),headers.get("content-type"),body


def postman_checks(s,peer):
    source=dict(text=postman,environment=variables,service="inventory",format="postman",id="demo")
    initial=inspect(s)
    assert op(s,"formats")["sha256"]==PIN
    stage=op(s,"begin",input=source,current=current)
    mid=op(s,"step",id=stage["id"],count=1)
    assert mid["converted"]==1 and mid["total"]==3 and "draft" not in mid
    assert op(s,"cancel",id=mid["id"])["state"]=="cancelled"
    op(s,"step",409,id=mid["id"],count=3)
    assert inspect(s)==initial
    result=convert(s,source,current)
    original=op(s,"source",id=result["id"])
    assert original["source"]["text"]==postman and original["source"]["environment"]==variables
    assert not original["executable"]
    report=result["report"]
    assert all(any(v["category"]==k for v in report["fields"]) for k in ("lossy","supported","preserved_only"))
    assert any(v["reason"]=="disabled_script_inert" for v in report["fields"])
    c=result["draft"]
    assert "pm.test" not in json.dumps(c) and not report["scripts_enabled"]
    assert c["folders"][0]["title"]=="Products" and len(c["steps"][0]["examples"])==1
    assert c["steps"][0]["request"]["query"]==[["region","{{region}}"]]
    original_wire=[wire(s,c,i,peer) for i in range(3)]
    assert original_wire[0][:2]==("/items/p2?region=north","GET")
    assert original_wire[1]==("/products","POST",["one","two"],"application/x-www-form-urlencoded",b"tag=blue+%26+gold&tag=large")
    assert original_wire[2][3:]==("application/json",b'{ "item": "p2" }')
    external=export(s,"postman",c)
    public=export(s,"environment",c)
    assert external["info"]["schema"]==json.loads(postman)["info"]["schema"]
    assert "event" not in external and "pm.test" not in str(external)
    if len(sys.argv)>2:
        Path(sys.argv[2]).write_text(json.dumps(external))
    back=convert(s,dict(source,text=json.dumps(external),environment=json.dumps(public)))["draft"]
    assert [wire(s,back,i,peer) for i in range(3)]==original_wire
    assert inspect(s)==initial
    lost=op(s,"begin",input=dict(source,environment=None),current=c)
    failed=op(s,"step",id=lost["id"],count=16)
    assert failed["state"]=="rejected" and failed["report"]["fields"][-1]["reason"]=="collection_value_missing"
    assert "draft" not in failed and failed["review"] is None
    op(s,"accept",409,id=lost["id"],reviewed="bad",current=c)
    op(s,"rollback",409,id=result["id"],current=dict(c,id="changed"))
    undo=op(s,"rollback",id=result["id"],current=c)
    assert undo["draft"]==current and not undo["activated"]
    assert op(s,"source",id=result["id"])["source"]["text"]==postman
    changed=convert(s,dict(text=variables,format="environment",service="inventory",id="availability",environment_id="third"),current)
    assert changed["draft"]["environments"]["third"]=={"sku":"p2"}
    for value in ["{","[]",'{"info":{},"info":{}}',postman.replace("v2.1.0","v3.0.0")]:
        op(s,"begin",400,input=dict(source,text=value))
    op(s,"begin",400,input=dict(source,environment=variables.replace('"string"','"secret"')))
    unsafe=json.loads(postman)
    unsafe["item"][0]["item"][1]["request"]["header"][0]["key"]="Authorization"
    job=op(s,"begin",input=dict(source,text=json.dumps(unsafe)))
    assert op(s,"step",id=job["id"],count=16)["state"]=="rejected"
    op(s,"source",403,id=job["id"])
    protected=json.loads(postman)
    group=protected["item"][0]
    group["auth"]=dict(type="bearer",bearer=[dict(key="token",type="string",value="{{localProof}}")])
    group["item"][1]["request"]["auth"]={"type":"noauth"}
    converted=convert(s,dict(source,text=json.dumps(protected),binding="buyer"))["draft"]
    assert converted["folders"][0]["auth"]=="bearer" and converted["steps"][1]["auth"]=="none"
    shadow=json.loads(variables)
    shadow["values"].append(dict(key="localProof",value="private-value",enabled=False))
    op(s,"begin",400,input=dict(source,text=json.dumps(protected),environment=json.dumps(shadow),binding="buyer"))
    group["auth"]["bearer"][0]["value"]="literal"
    op(s,"begin",400,input=dict(source,text=json.dumps(protected),binding="buyer"))


def curl_checks(s,peer):
    def command(text,**options):
        return dict(format="curl",id="exchange",service="inventory",text=text,**options)
    def execute(output):
        # Never use a shell. Pass a reviewed argv only to a pinned, independent loopback server.
        args=shlex.split(output["command"])
        assert args[:3]==["curl","-q","--globoff"]
        index=args.index("--url")+1
        prefix=s.data+"/services/v1/inventory"
        assert args[index].startswith(prefix+"/")
        args[index]=peer+args[index][len(prefix):]
        stdin=base64.b64decode(output["stdin_base64"]) if output["stdin_base64"] else b""
        result=subprocess.run([*args,"--silent","--noproxy","*","--max-time","5"],input=stdin,capture_output=True,check=True,timeout=7)
        path,method,headers,body=OBSERVED[-1]
        assert result.stdout==body
        return path,method,headers.get_all("x-line"),headers.get("content-type"),body
    raw_text="""curl -X POST 'https://shop.invalid/forms?tag=red&tag=blue' -H 'X-Line: first' -H "X-Line: second" --data-raw 'quote=it'"'"'s&blue=1'"""
    binary=bytes(range(256))
    for source,expected in [
        (command(raw_text),b"quote=it's&blue=1"),
        (command("curl --url /test --data-urlencode 'item=A & B' --data-urlencode 'item=B'"),b"item=A%20%26%20B&item=B"),
        (command("curl /bytes -H 'Content-Type: application/octet-stream' --data-binary @-",stdin_base64=base64.b64encode(binary).decode()),binary),
        (command("curl -X PATCH /raw -H 'Content-Type: application/json; charset=UTF-8' --data-raw '{  \"unit\":  3 }'"),b'{  "unit":  3 }'),
        (command("curl /literal --data-raw '@text'"),b"@text")
    ]:
        c=convert(s,source)["draft"]
        before=wire(s,c,0,peer)
        assert before[-1]==expected
        output=export(s,"curl",c,request_id="request")
        assert execute(output)==before
        reloaded=convert(s,command(output["command"],stdin_base64=output["stdin_base64"]))["draft"]
        assert wire(s,reloaded,0,peer)==before
    multipart=convert(s,command("curl /files -F 'note=Hello there' --form-string 'note=another'"))["draft"]
    exported=export(s,"curl",multipart,request_id="request")
    read=convert(s,command(exported["command"]))["draft"]
    assert wire(s,read,0,peer)==wire(s,multipart,0,peer)
    observed=execute(exported)
    assert observed[-1].count(b'name="note"')==2 and b"Hello there" in observed[-1]
    n=len(OBSERVED)
    for bad in ["curl /x -d @file","curl /x -H @file","curl /x --data-binary @-",
                "curl /x --config local","curl /x -F 'a=@image'","curl /x -F 'a=<stdin'",
                "curl /x -L","curl /x --insecure","curl /x -u synthetic","curl /x -H 'Cookie: a=b'",
                "curl /x | other","curl /x > out","curl /x; other","curl /x $(other)","curl /x `other`",
                "curl /x --data \"$HOME\"","curl 'unclosed","curl /x /y","curl https://other.invalid/path",
                "curl /x --data-raw 'password=red'","curl /x?token=red","curl /x --data-urlencode k@file"]:
        op(s,"begin",400,input=command(bad))
    assert len(OBSERVED)==n


def openapi_checks(s):
    raw=Path("examples/service-openapi.json").read_text()
    source=dict(text=raw,format="openapi",id="warehouse",service="bookings",values=dict(shop="42"))
    op(s,"begin",400,input=dict(source,values={}))
    final=convert(s,source)
    draft=final["draft"]
    assert draft["steps"][0]["id"]=="reserve" and draft["steps"][0]["status"]==201
    contract=manage(s,"openapi_import",document=json.loads(raw),id="warehouse",service="bookings",auth="default")
    preview=manage(s,"preview",expected=0,project=contract["project"])
    manage(s,"activate",expected=0,project=contract["project"],reviewed=preview["review"])
    job=wait(s,start(s,draft))
    assert job["passed"] and job["results"][0]["status"]==201


if __name__=="__main__":
    with ThreadingHTTPServer(("127.0.0.1",0),Echo) as http:
        thread=Thread(target=http.serve_forever,daemon=True)
        thread.start()
        try:
            port=str(http.server_address[1])
            with Server(EXE,"--services","--client-peer",port) as server:
                postman_checks(server,"http://127.0.0.1:"+port)
                curl_checks(server,"http://127.0.0.1:"+port)
                openapi_checks(server)
        finally:
            http.shutdown()
            thread.join()
    print("M54B: Postman and environment round trips, inert scripts, native curl bytes, review, rollback, denial and OpenAPI operation passed")
