"""Compare logical branch previews with an independent HTTP consumer and interruption observer."""
from base64 import b64decode
from copy import deepcopy
import http.client
import json
from pathlib import Path
import socket
import sys
import time
from urllib.parse import urlsplit

from server import Server,call,raw,bearer
from accounts import control,advance
from concurrent.futures import ThreadPoolExecutor
from services import manage,inspect

exe=str(Path(sys.argv[1]).resolve())
example=json.loads(Path("examples/service-behavior.json").read_text())
prefix="/services/v1/sales"
normal="/quote?tag=blue&tag=sale&filter[price][gte]=10"
order=dict(order=dict(qty=3,item="p123"),details=True)
locale={"x-client-locale":"en"}
special=dict(discount=20,item="p123",quantity=3)


def install(s,doc):
    version=inspect(s)["revision"]
    preview=manage(s,"preview",expected=version,project=doc)
    manage(s,"activate",expected=version,project=doc,reviewed=preview["review"])


def add(doc,name,choices,mode="fixed",method="GET",**fields):
    service=doc["services"][0]
    service["document"]["routes"].append(dict(id=name,auth="default",method=method,path="/"+name,
        extract=fields,response=dict(status=200,framing="json",records=[{}])))
    service["behaviors"][name]=dict(seed=31,branches=[dict(id=name,mode=mode,choices=choices)])


def open_request(s,path,method="GET",headers=None,body=None,code=200):
    addr=urlsplit(s.data)
    conn=http.client.HTTPConnection(addr.hostname,addr.port,timeout=5)
    fields={**s.test,**(headers or {})}
    if body is not None:
        fields["Content-Type"]="application/json"
        body=json.dumps(body)
    conn.request(method,prefix+path,headers=fields,body=body)
    response=conn.getresponse()
    assert response.status==code,(path,response.status,code)
    return conn,response


def wire(s,*args,**kwargs):
    conn,r=open_request(s,*args,**kwargs)
    try:
        return r.read(),{k.lower():v for k,v in r.getheaders()}
    finally:
        conn.close()


def wait(s,route,states):
    end=time.monotonic()+5
    while time.monotonic()<end:
        found=[r for r in inspect(s)["decisions"] if r["route"]==route and "delivery" in r]
        if found and found[-1]["delivery"]["state"] in states:
            return found[-1]
        time.sleep(.01)
    raise AssertionError((route,states,found[-1]["delivery"] if found else "no record"))


def checks(s):
    doc=deepcopy(example)
    add(doc,"cached",[dict(body=dict(price=100),etag=True,cookie=dict(name="fixture_theme",value="blue"))])
    add(doc,"blank",[dict(status=204,encoding="empty")])
    add(doc,"text",[dict(body="Hello 🌲",encoding="text")])
    add(doc,"bytes",[dict(body="AAEC/w==",encoding="binary")])
    row=dict(index={"$get":"index"})
    add(doc,"stream",[dict(encoding="sse",event="change",body=row,repeat=3,delivery=dict(chunk_bytes=7,interval_ms=2,pause_after=9,pause_ms=5))])
    add(doc,"array",[dict(encoding="array",body=row,repeat=4)])
    add(doc,"parts",[dict(encoding="multipart",body=row,repeat=2)])
    add(doc,"number",[dict(encoding="ndjson",body=row,repeat=3)])
    add(doc,"weighted",[dict(weight=2,body="A"),dict(weight=3,body="B")],"weighted")
    add(doc,"sequence",[dict(body="first"),dict(body="second")],"sequence")
    add(doc,"status",[dict(status={"$get":"code"},body=row)],code="query.status|int")
    add(doc,"before",[dict(body="never",delivery=dict(latency_ms=2000))])
    add(doc,"after",[dict(body="a"*48,encoding="text",repeat=128,delivery=dict(chunk_bytes=16,interval_ms=30))])
    add(doc,"cut",[dict(body="abcdefgh",encoding="text",delivery=dict(chunk_bytes=2,interval_ms=10,cut_after=5))])
    add(doc,"deadline",[dict(body="hidden",delivery=dict(latency_ms=80,timeout_ms=10))])
    add(doc,"disconnect",[dict(body="hidden",delivery=dict(disconnect_before=True))])
    add(doc,"ambiguous",[dict(body="conflicting")])
    doc["services"][0]["behaviors"]["ambiguous"]["branches"].append(dict(id="also",choices=[dict(body=1)]))
    add(doc,"miss",[dict(body="never")])
    doc["services"][0]["behaviors"]["miss"]["branches"][0]["when"]=dict(field="turn",gt=9)
    for invalid in [dict(headers={"set-cookie":"bad"}),dict(headers={"x-fixture-name":"a\r\nb"}),
                    dict(repeat=129),dict(delivery=dict(chunk_bytes=131073))]:
        bad=deepcopy(doc)
        add(bad,"invalid",[invalid])
        manage(s,"preview",400,expected=0,project=bad)
    sample=dict(method="POST",target=prefix+normal,account="default",headers=list(locale.items()),body=order)
    first=manage(s,"preview",expected=0,project=doc,sample=sample)
    record=first["decision"]["selection"]
    assert record["branch"]=="special" and record["captures"]==["product"]
    assert 10<=record["cost"]["latency_ms"]<=15
    assert b64decode(first["response"]["base64"])==json.dumps(special,sort_keys=True,separators=(",",":")).encode()
    comparison=manage(s,"preview",expected=0,project=doc,sample=sample,versus=dict(sample,headers=[]))
    assert comparison["comparison"]["changed"]==["locale"]
    assert comparison["comparison"]["first_byte"]==12
    assert not inspect(s)["decisions"]
    install(s,doc)
    def quote(path=normal,body=order,fields=locale,code=200):
        payload,headers=wire(s,path,"POST",fields,body,code)
        return json.loads(payload),headers
    response,headers=quote()
    assert response==special and headers["x-fixture-locale"]=="en"
    assert quote(body=dict(order,details=False))[0]=={"discount":20,"item":"p123"}
    for changed in [dict(fields={}),dict(path=normal.replace("10","100")),dict(path=normal.replace("sale","pink")),
                    dict(body=dict(order,order={"item":"other","qty":3}))]:
        assert quote(**changed)[0]==dict(discount=0)
    slow=dict(locale,**{"x-mock-actor":"slow"})
    assert quote(fields=slow,code=429)[1]["retry-after"]=="1"
    assert quote(fields=slow)[0]==special
    assert quote(fields=dict(slow,**{"x-mock-run":"new"}),code=429)[0]=={"reason":"busy"}
    assert wire(s,"/status?status=201",code=201)[0]==b'{"index":0}'
    wire(s,"/status?status=302",code=400)
    cached,headers=wire(s,"/cached")
    assert json.loads(cached)=={"price":100} and headers["set-cookie"].startswith("fixture_theme=blue;")
    assert wire(s,"/cached",headers={"If-None-Match":headers["etag"]},code=304)[0]==b""
    head,attrs=wire(s,"/cached",method="HEAD")
    assert not head and int(attrs["content-length"])==len(cached)
    assert not wire(s,"/blank",code=204)[0]
    assert wire(s,"/bytes")[0]==bytes([0,1,2,255])
    assert wire(s,"/text")[0]=="Hello 🌲".encode()
    assert json.loads(wire(s,"/array")[0])==[dict(index=i) for i in range(4)]
    assert wire(s,"/parts",headers={"Accept":"multipart/mixed"})[0].count(b"Content-Type: application/json")==2
    assert wire(s,"/number")[0].splitlines()==[b'{"index":0}',b'{"index":1}',b'{"index":2}']
    conn,r=open_request(s,"/stream")
    stream=bytearray()
    for _ in range(200):
        b=r.read(1)
        if not b:
            break
        stream.extend(b)
        time.sleep(.001)
    conn.close()
    assert stream==b''.join(b'event: change\ndata: {"index":%d}\n\n'%i for i in range(3))
    assert wait(s,"stream",{"produced"})["delivery"]["offered_bytes"]==len(stream)
    assert wire(s,"/sequence")[0]==b'"first"'
    assert wire(s,"/sequence")[0]==b'"second"'
    assert json.loads(wire(s,"/sequence",code=410)[0])["error"]["code"]=="sequence_exhausted"
    assert wire(s,"/sequence",headers={"x-mock-actor":"fresh"})[0]==b'"first"'
    wire(s,"/ambiguous",code=409)
    tie=inspect(s)["decisions"][-1]["selection"]
    assert tie["reason"]=="branch_conflict" and sum(b["matched"] for b in tie["candidates"])==2
    wire(s,"/miss",code=404)
    assert inspect(s)["decisions"][-1]["selection"]["reason"]=="branch_miss"
    tape=[wire(s,"/weighted")[0] for _ in range(8)]
    assert set(tape)=={b'"A"',b'"B"'}
    wire(s,"/deadline",code=504)
    wait(s,"deadline",{"timeout"})
    try:
        wire(s,"/disconnect")
        raise AssertionError("disconnect returned a response")
    except http.client.RemoteDisconnected:
        pass
    wait(s,"disconnect",{"disconnected"})
    conn,r=open_request(s,"/cut")
    try:
        r.read()
        raise AssertionError("partial response accepted")
    except http.client.IncompleteRead as err:
        assert err.partial==b"abcde",err.partial
    conn.close()
    wait(s,"cut",{"interrupted"})
    conn,r=open_request(s,"/after")
    assert r.read(16)==b"a"*16
    r.close()
    conn.close()
    wait(s,"after",{"cancelled"})
    with raw(s,f"GET {prefix}/before HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n\r\n") as sock:
        wait(s,"before",{"waiting_headers"})
    wait(s,"before",{"cancelled"})
    # Revoke while the socket is still open and waiting for another chunk.
    temporary=s.issue(scopes=["service"],label="default",ttl_seconds=90)
    conn,r=open_request(s,"/after",headers=bearer(temporary["test"]))
    assert r.read(16)==b"a"*16
    call(s.control,"/control/v1/keys/"+str(temporary["id"]),s.owner,"DELETE",expected=200)
    try:
        r.read()
        raise AssertionError("uninterrupted after revocation")
    except http.client.IncompleteRead:
        pass
    conn.close()
    wait(s,"after",{"revoked"})
    restored=deepcopy(doc)
    restored["services"][0]["behaviors"]["cut"]["branches"][0]["choices"][0].pop("delivery")
    install(s,restored)
    assert wire(s,"/cut")[0]==b"abcdefgh"
    assert tape==[wire(s,"/weighted")[0] for _ in range(8)]


def virtual_time(s):
    start=control(s,"pause")["now_ms"]
    doc=deepcopy(example)
    add(doc,"clock",[dict(body="late",delivery=dict(latency_ms=50))])
    branch=doc["services"][0]["behaviors"]["clock"]["branches"][0]
    branch["when"]={"any":[{"field":"time_ms","gte":start+10},{"field":"last_rule","eq":"clock"}]}
    install(s,doc)
    wire(s,"/clock",code=404)
    advance(s,10)
    with ThreadPoolExecutor(1) as workers:
        response=workers.submit(wire,s,"/clock")
        wait(s,"clock",{"waiting_headers"})
        advance(s,49)
        assert not response.done()
        advance(s,1)
        assert json.loads(response.result(timeout=4)[0])=="late"
    control(s,"resume")
    # Even with an earlier request time hint the previous branch is visible.
    assert json.loads(wire(s,"/clock",headers={"X-Mock-Time-Ms":"0"})[0])=="late"


def contextual(s):
    def choices(field,expected):
        return dict(branches=[
            dict(id="selected",priority=1,when={"field":field,"eq":expected},choices=[dict(body="yes")]),
            dict(id="fallback",choices=[dict(body="no")])])
    app=json.loads(Path("examples/service-identities.json").read_text())
    app["services"][0]["identity"]["routes"]["orders"].pop("owner_path")
    app["services"][0]["identity"]["routes"]["orders"].pop("tenant_path")
    app["services"][0]["behaviors"]={"orders":choices("vars.buyer","ada")}
    sample=dict(method="GET",target="/services/v1/shop/shops/north/buyers/ada/orders",account="default")
    def label(name):
        return manage(s,"preview",expected=0,project=app,sample=dict(sample,principal=dict(subject=name,scheme="bearer")))["decision"]["selection"]["branch"]
    assert label("ada")=="selected" and label("ben")=="fallback"
    upload=json.loads(Path("examples/service-uploads.json").read_text())
    upload["services"][0]["behaviors"]={"photo":choices("vars.pixels",192)}
    install(s,upload)
    for name,expected in [("chart-16x12.png","yes"),("chart-64x48.png","no")]:
        assert call(s.data,"/services/v1/listings/photo",{**s.test,"Content-Type":"image/png"},
            "POST",Path("fixtures/media",name).read_bytes())==expected
    assert len(inspect(s)["decisions"])==2


if __name__=="__main__":
    with Server(exe,"--services") as server:
        virtual_time(server)
        server.shutdown()
    with Server(exe,"--services") as server:
        contextual(server)
        server.shutdown()
    with Server(exe,"--services") as server:
        checks(server)
        server.shutdown()
    print("M51D: choices, independent actors, cache, formats, stream interruption and seeded replay passed")
