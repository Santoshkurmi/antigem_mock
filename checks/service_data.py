"""Independent SQLite, wire and CLI checks for saved and disposable service projects."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit,urlencode
from server import Server,bearer,raw,call
from services import inspect,manage
from accounts import control,advance

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-data.json").read_text())
prefix="/services/v1/shop/api/"
order=dict(items=[dict(id="p1",quantity=1),dict(id="p3",quantity=1)],coupon="SAVE20")


def request(s,path,method="GET",body=None,code=200,headers=None,form=False):
    url=urlsplit(s.data)
    conn=http.client.HTTPConnection(url.hostname,url.port,timeout=7)
    try:
        hdr=dict(headers) if headers and "X-Mock-Service-Key" in headers else {**s.test,**(headers or {})}
        if body is not None:
            if form:
                body=urlencode(body)
                hdr["Content-Type"]="application/x-www-form-urlencoded"
            else:
                body=json.dumps(body)
                hdr["Content-Type"]="application/json"
        conn.request(method,prefix+path,headers=hdr,body=body)
        res=conn.getresponse()
        payload=json.loads(res.read())
        assert res.status==code,(method,path,res.status,code,str(payload)[:128])
        return payload,res.getheader("etag")
    finally:
        conn.close()


def info(s,run="main",tenant="default"):
    return manage(s,"data_status",service="shop",tenant=tenant,run=run)


def admin(s,command,run="main",tenant="default",version=None,status=200,**options):
    return manage(s,"data_manage",status,expected=inspect(s)["revision"],
                  request=dict(command=command,service="shop",tenant=tenant,run=run,
                               expected=version or info(s,run,tenant)["version"],**options))


def start_project(folder,name="store",source=project):
    body=dict(action="project_create",slot=name,project=source)
    subprocess.run([exe,"services",str(folder),"exec","-"],input=json.dumps(body).encode(),
                   stdout=subprocess.DEVNULL,check=True,timeout=5)
    return ["--services","--service-root",str(folder),"--service-project",name]


def files(path):
    return {p.relative_to(path):p.read_bytes() for p in path.rglob("*") if p.is_file()}


def run(folder):
    subprocess.run([exe,"services",str(folder),"init-store","shop"],check=True,stdout=subprocess.DEVNULL)
    opts=["--services","--service-root",str(folder),"--service-project","shop"]
    original=files(folder)
    item=dict(id="p5",name="Green book",price=22,stock=3,sku="B-5",description="Original")
    with Server(exe,*opts) as s:
        assert info(s)["mode"]=="persistent"
        record,tag=request(s,"products","POST",item,201,form=True)
        assert record==item and tag
        assert info(s)["counts"]["products"]==4
        assert len(info(s)["routes"])==15
        request(s,"products","POST",dict(item,id="new"),409)
        request(s,"products","POST",dict(item,price=-1,id="invalid",sku="C"),422)
        request(s,"products","POST",dict(item,name="SECRET_SENTINEL",id="no",sku="D"),400)
        assert files(folder)==original
        blocked=subprocess.run([exe,"serve",*opts],timeout=5,capture_output=True)
        assert blocked.returncode==2 and b"service_database_busy" in blocked.stderr
        s.shutdown()
    with Server(exe,*opts) as s:
        assert request(s,"products/p5")== (item,tag)
        newer,tag2=request(s,"products/p5","PATCH",dict(price=23),headers={"If-Match":tag})
        assert newer==dict(item,price=23) and tag!=tag2
        request(s,"products/p5","PATCH",dict(price=99),412,headers={"If-Match":tag})
        request(s,"products/p1","PATCH",dict(price=11),412,headers={"If-Match":tag2})
        new=dict(item,price=24)
        del new["description"]
        assert request(s,"products/p5","PUT",new)[0]==new
        request(s,"products/p5","DELETE")
        request(s,"products/p5",code=404)
        # Tenant scope applies before projection, filtering, search and aggregation.
        b=bearer(s.issue(label="B",scopes=["service"],ttl_seconds=60)["test"])
        page="products?filter[price][lte]=500&sort=price&fields=id,price&limit=1&aggregate=sum:price"
        first=request(s,page)[0]
        assert first["total"]==2 and first["aggregate"]==1000 and first["data"]==[dict(id="p1",price=500)]
        second=request(s,page+"&cursor="+first["next"])[0]
        assert second["next"] is None and second["data"]==[dict(id="p2",price=500)]
        tenant=request(s,page,headers=b)[0]
        assert tenant["total"]==1 and tenant["aggregate"]==100 and tenant["data"][0]["id"]=="p4"
        request(s,page+"&cursor="+first["next"],code=409,headers=b)
        request(s,page.replace("500","600")+"&cursor="+first["next"],code=409)
        for query in ["filter[cost][eq]=300","aggregate=sum:cost","fields=id,cost","sort=cost",
                      "filter[price][unsupported]=1","limit=101","q=x&q=y","filter[price][eq]=wat"]:
            request(s,"products?"+query,code=400)
        assert [r["id"] for r in request(s,"products?q=MUG&sort=-price")[0]["data"]]==["p1","p2"]
        assert request(s,"products?sort=-price&limit=1&offset=1")[0]["data"][0]["id"]=="p1"
        assert "cost" not in request(s,"products/p1")[0]
        request(s,"products/p3","PATCH",dict(name="Lamp"))
        request(s,page+"&cursor="+first["next"],code=409)
        # Scoped references, atomic batches and optimistic locking.
        a={"x-mock-actor":"one"}
        other={"x-mock-actor":"two"}
        fav,fav_tag=request(s,"favorites","POST",dict(item="p1"),201,a)
        fid="favorites/"+fav["id"]
        assert request(s,"favorites",headers=other)[0]["total"]==0
        request(s,fid,code=404,headers=other)
        request(s,"favorites","POST",dict(item="absent"),422,a)
        request(s,"products/p1","DELETE",code=422)
        request(s,fid,"PATCH",dict(note="first"),428,a)
        request(s,fid,"PATCH",dict(note="first"),headers={**a,"If-Match":fav_tag})
        before=info(s)
        changes=[dict(op="patch",collection="products",id="p1",value=dict(price=920)),
                 dict(op="create",collection="products",value=dict(item,sku="A-1"))]
        request(s,"_batch","POST",changes,409)
        assert info(s)==before and request(s,"products/p1")[0]["price"]==500
        changes[0]["value"]["price"]=500
        changes[1]["value"]=dict(item)
        assert len(request(s,"_batch","POST",changes)[0]["results"])==2
        snap=admin(s,"snapshot",snapshot="saved")
        prior=request(s,"products/p5")[1]
        request(s,"products/p5","DELETE")
        admin(s,"reset",status=409,version=snap["version"])
        fork=admin(s,"fork",target="copy",snapshot="saved")
        assert not fork["events"] and not fork["receipts"]
        clone={"x-mock-run":"copy"}
        assert request(s,"products/p5",headers=clone)[0]==item
        request(s,"products/p5","PATCH",dict(stock=0),412,{**clone,"If-Match":prior})
        assert request(s,"favorites",headers={**a,**clone})[0]["total"]==1
        request(s,"products/p5",code=404)
        admin(s,"drop_snapshot",snapshot="saved")
        # Truncate a request before the database handler receives the final bytes.
        incomplete={"items":[{"id":"p1","quantity":1},{"id":"p2","quantity":2}]}
        request(s,"orders","POST",incomplete,409,{"x-mock-run":"purchase"})
        assert request(s,"products/p1",headers={"x-mock-run":"purchase"})[0]["stock"]==1
        data=json.dumps(order).encode()
        def upload(op):
            return (f"POST {prefix}orders HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                    f"X-Mock-Run: purchase\r\nIdempotency-Key: {op}\r\nContent-Type: application/json\r\n"
                    f"Content-Length: {len(data)}\r\n\r\n")
        with raw(s,upload("cancel")) as sock:
            sock.sendall(data[:-3])
            sock.shutdown(socket.SHUT_WR)
            sock.recv(4096)
        assert info(s,"purchase")["events"]==0
        with raw(s,upload("buy")) as sock:
            sock.sendall(data)
            assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 201")
        assert info(s,"purchase")["events"]==1
        s.proc.kill()
        s.proc.wait(timeout=4)
    # Read SQLite from a separate process lifetime before asking the service to retry.
    stores=list((Path.home()/".antigem_mock").glob("services-*.sqlite3"))
    matches=[]
    for path in stores:
        assert path.stat().st_mode & 0o077 == 0
        with sqlite3.connect("file:"+str(path)+"?mode=ro",uri=True) as connection:
            matches.extend(connection.execute("SELECT payload FROM datasets WHERE run='purchase'"))
        connection.close()
    assert len(matches)==1
    saved=json.loads(matches[0][0])
    assert len(saved["events"])==len(saved["receipts"])==1
    assert saved["rows"]["orders"]["o1"]["data"]["total_cents"]==1120
    assert all(saved["rows"]["products"][k]["data"]["stock"]==0 for k in ("p1","p3"))
    with Server(exe,*opts) as s:
        paid={"x-mock-run":"purchase","Idempotency-Key":"buy"}
        result,_=request(s,"orders","POST",order,201,paid)
        assert result==dict(order,id="o1",total_cents=1120)
        reordered={"coupon":"SAVE20","items":[{"quantity":1,"id":"p1"},{"quantity":1,"id":"p3"}]}
        assert request(s,"orders","POST",reordered,201,paid)[0]==result
        request(s,"orders","POST",dict(order,coupon="other"),409,paid)
        assert info(s,"purchase")["events"]==1
        assert info(s,"purchase")["receipts"]==1
        def buy(actor):
            return call_code(s,actor)
        with ThreadPoolExecutor(2) as pool:
            assert sorted(pool.map(buy,["north","south"]))==[201,409]
        assert info(s,"race")["events"]==1 and info(s,"race")["counts"]["orders"]==1
        assert request(s,"products/p2",headers={"x-mock-run":"race"})[0]["stock"]==0
        assert request(s,"products/p2")[0]["stock"]==1
        assert files(folder)==original
        s.shutdown()
    with Server(exe,*opts,"--service-storage","seeded") as s:
        assert info(s)["mode"]=="seeded"
        request(s,"products","POST",item,201)
        revision=inspect(s)["revision"]
        plan=manage(s,"preview",expected=revision,project=project)
        manage(s,"activate",expected=revision,project=project,reviewed=plan["review"])
        request(s,"products/p5",code=404)
        s.shutdown()
    for _ in range(2):
        with Server(exe,*opts,"--service-storage","memory") as s:
            assert info(s)["mode"]=="memory"
            request(s,"products/p5",code=404)
            request(s,"products","POST",item,201)
            s.shutdown()
    with Server(exe,*opts) as s:
        assert info(s,"purchase")["counts"]["orders"]==1
        s.shutdown()


def call_code(s,actor):
    url=urlsplit(s.data)
    conn=http.client.HTTPConnection(url.hostname,url.port,timeout=7)
    try:
        headers={**s.test,"x-mock-run":"race","x-mock-actor":actor,"Content-Type":"application/json"}
        conn.request("POST",prefix+"orders",body=json.dumps(dict(items=[dict(id="p2",quantity=1)])),headers=headers)
        result=conn.getresponse()
        result.read()
        return result.status
    finally:
        conn.close()


def quota(folder):
    source=deepcopy(project)
    schema=source["services"][0]["database"]
    schema["collections"]["temp"]=dict(max_rows=1,ttl_ms=500,schema=dict(type="object",
        properties={"name":{"type":"string"}},additionalProperties=False))
    opts=start_project(folder,"small",source)
    with Server(exe,*opts) as s:
        control(s,"pause")
        first=request(s,"temp","POST",dict(name="one"),201)[0]
        request(s,"temp","POST",dict(name="two"),413)
        advance(s,499)
        assert request(s,"temp/"+first["id"])[0]==first
        b=bearer(s.issue(label="B",scopes=["service"],ttl_seconds=60)["test"])
        request(s,"temp","POST",dict(name="second"),201,b)
        advance(s,1)
        request(s,"temp/"+first["id"],code=404)
        assert request(s,"temp","POST",dict(name="two"),201)[0]["id"]!=first["id"]
        assert request(s,"temp",headers=b)[0]["total"]==1
        admin(s,"reset")
        assert request(s,"temp")[0]["total"]==0
        assert request(s,"temp",headers=b)[0]["total"]==1
        s.shutdown()


def permissions(folder):
    source=deepcopy(project)
    service=source["services"][0]
    policy=json.loads(Path("examples/service-identities.json").read_text())["services"][0]["identity"]
    service["identity"]=policy
    policy["routes"]={}
    policy["subjects"]["ada"]["scopes"].append("write")
    policy["subjects"]["ben"]["tenant"]="north"
    service["database"]["collections"]["notes"]=dict(visibility="subject",read_scopes=["read"],write_scopes=["write"],
          schema=dict(type="object",required=["text"],properties={"text":{"type":"string"}},additionalProperties=False))
    opts=start_project(folder,"secured",source)
    with Server(exe,*opts) as s:
        def proof(alias):
            ctl="/control/v1/service-identities"
            grant=call(s.control,ctl,s.owner,"POST",dict(action="provision",expected=1,service="shop",
                                                       subject=alias,key_id=1,ttl_ms=20000))
            secret=call(s.control,ctl,s.owner,"POST",dict(action="reveal",expected=1,handle=grant["handle"]))
            return {"X-Mock-Service-Key":s.keys["test"],"X-Api-Key":secret["api_key"]}
        ada=proof("ada")
        ben=proof("ben")
        request(s,"notes",code=401)
        note=request(s,"notes","POST",{"text":"fixture"},201,ada)[0]
        assert request(s,"notes",headers=ada)[0]["total"]==1
        assert request(s,"notes",headers=ben)[0]["total"]==0
        request(s,"notes/"+note["id"],code=404,headers=ben)
        request(s,"notes","POST",{"text":"private"},403,ben)
        s.shutdown()


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder=Path(tmp)
        run(folder)
        quota(folder)
        permissions(folder)
    print("M52: SQLite restart, form CRUD, isolated queries, snapshots, atomic checkout, races and lost receipt passed")
