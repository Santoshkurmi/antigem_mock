"""Read independent schemas and PDF pages, then exercise the reference lifecycle."""
from copy import deepcopy
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import socket
import sys
import time
from urllib.parse import urlsplit
import tempfile

from services import Server, call, cli, ctl, exe, inspect, manage
from service_journeys import activate
from service_data import info, order
sys.path.insert(0,str(Path("target/protocol-clients").resolve()))
from jsonschema import Draft7Validator, Draft202012Validator
from lxml import html
from pypdf import PdfReader

schemas=Path("checks/reference-client/node_modules")
oasspec=json.loads((schemas/"@apidevtools/openapi-schemas/schemas/v3.1/schema.json").read_bytes())
aspec=json.loads((schemas/"@asyncapi/specs/schemas/2.6.0-without-$id.json").read_bytes())
project=json.loads(Path("examples/service-data.json").read_text())
buy="shop.data.orders.create"


def action(s,op,code=200,**args):
    if op not in ("status","read") and "expected" not in args:
        args.update(expected=inspect(s)["revision"])
    return manage(s,"reference_"+op,code,**args)


def generate(s):
    review=action(s,"prepare")["staged"]
    assert review["source"]==action(s,"status")["source"] and not review["stale"]
    current=action(s,"commit",id=review["id"])
    assert current["current"]==review
    assert action(s,"commit",id=review["id"])==current
    return review


def read(s,book,key):
    offset=0
    parts=[]
    while offset is not None:
        part=action(s,"read",id=book["id"],format=key,offset=offset)
        assert part["offset"]==offset and len(part["text"].encode())<=24576
        parts.append(part["text"])
        offset=part["next"]
    content="".join(parts)
    expected=next(v for v in book["files"] if v["format"]==key)
    assert sha256(content.encode()).hexdigest()==part["sha256"]==expected["sha256"]
    assert len(content.encode())==expected["bytes"]
    assert not any(k in content for k in (s.keys["owner"],s.keys["test"],"PRIVATE_MARKER","Blue mug", "SECRET_SENTINEL"))
    return content


def inspect_exports(s,book):
    files={f["format"]:read(s,book,f["format"]) for f in book["files"]}
    assert len(files)==7
    index=json.loads(files["index"])
    assert index["source"]==book["source"] and index["generator"]=="antigem.reference/v1.0"
    oas=json.loads(files["openapi"])
    asyncapi=json.loads(files["asyncapi"])
    schema=json.loads(files["schema"])
    Draft202012Validator(oasspec).validate(oas)
    Draft7Validator(aspec).validate(asyncapi)
    Draft202012Validator.check_schema(schema)
    for spec in (oas,asyncapi,schema):
        for ref in re.findall(r'"\$ref":"([^"]+)"',json.dumps(spec,separators=(",",":"))):
            assert ref.startswith("#/")
            value=spec
            for field in ref[2:].split("/"):
                value=value[field]
            assert isinstance(value,dict)
        assert spec["x-antigem"]["source"]==book["source"] and spec["x-antigem"]["losses"]
    pages=html.fromstring(files["html"])
    ids=pages.xpath("//section/@id")
    assert len(ids)==len(set(ids))==1+len(index["services"])+len(index["events"])+len(index["operations"])
    assert all(link.startswith("#") and link[1:] in ids for link in pages.xpath("//a/@href"))
    assert set(re.findall(r'<a id="([^"]+)"',files["markdown"]))==set(ids)
    assert not pages.xpath("//*[@src] | //img | //iframe | //object | //svg")
    assert len(pages.xpath("//script"))==1 and len(pages.xpath("//h1"))==1
    pdf=PdfReader(BytesIO(files["pdf"].encode()),strict=True)
    assert not pdf.is_encrypted and len(pdf.pages)>0
    content=" ".join(p.extract_text() for p in pdf.pages)
    assert index["project"]+" API reference" in content and "Scope and export limits" in content
    if index["operations"]:
        assert index["operations"][0]["method"] in content
    return index,schema,asyncapi,files


def interrupted(s,body,partial):
    target=urlsplit(s.control)
    raw=json.dumps(body).encode()
    headers=(f"POST {ctl} HTTP/1.1\r\nHost: {target.netloc}\r\nAuthorization: {s.owner['Authorization']}\r\n"
             f"Content-Type: application/json\r\nContent-Length: {len(raw)}\r\nConnection: close\r\n\r\n")
    with socket.create_connection((target.hostname,target.port),timeout=4) as sock:
        sock.sendall(headers.encode()+(raw[:-3] if partial else raw))
        if partial:
            sock.shutdown(socket.SHUT_WR)
        else:
            for _ in range(120):
                current=action(s,"status")["current"]
                if current and current["id"]==body["id"]:
                    return
                time.sleep(.01)
            raise AssertionError("unobserved commit")


def check(s,ready):
    assert activate(s,project)==1
    call(s.control,ctl,s.test,"POST",dict(action="reference_prepare",expected=1),401)
    action(s,"prepare",409,expected=0)
    action(s,"commit",409,id="absent")
    interrupted(s,dict(action="reference_prepare",expected=1),True)
    assert action(s,"status")["staged"] is None
    review=action(s,"prepare")["staged"]
    action(s,"cancel",id=review["id"])
    assert action(s,"status")["current"] is None
    action(s,"commit",409,id=review["id"])
    assert action(s,"prepare")["staged"]==review
    interrupted(s,dict(action="reference_commit",expected=1,id=review["id"]),False)
    first=action(s,"commit",id=review["id"])["current"]
    assert first==review and first["operations"]==15
    old,schema,events,files=inspect_exports(s,first)
    assert events["channels"]=={} and '"cost"' not in files["index"]
    assert cli(ready,"POST",ctl,json.dumps(dict(action="reference_status")))==action(s,"status")
    assert "products" in files["markdown"] and "Idempotency-Key" in files["html"]
    rule=Draft202012Validator(schema["$defs"][buy+".input"])
    assert rule.is_valid(order) and not rule.is_valid(dict(order,total_cents=5))
    name="shop.data.products.create.input"
    assert "description" in schema["$defs"][name]["properties"]
    before=info(s)
    params=dict(id=first["id"],request=dict(operation=buy,body=order))
    assert action(s,"try",**params)["response"]["body"]["total_cents"]==1120
    assert action(s,"try",**params)["response"]["body"]["id"]=="o1"
    assert before==info(s)
    action(s,"try",403,id=first["id"],request=dict(operation="bad"))
    action(s,"try",400,id=first["id"],request=dict(operation=buy,body=order,target="elsewhere"))
    updated=deepcopy(project)
    fields=updated["services"][0]["database"]["collections"]["products"]["schema"]["properties"]
    del fields["description"]
    fields["price"]["maximum"]=8000
    assert activate(s,updated)==2
    assert action(s,"status")["current"]["stale"]
    action(s,"try",409,**params)
    action(s,"commit",409,id=first["id"])
    action(s,"prepare")
    action(s,"commit",409,id="unreviewed")
    assert action(s,"status")["current"]["id"]==first["id"]
    second=generate(s)
    current=json.loads(read(s,second,"index"))
    new=json.loads(read(s,second,"schema"))["$defs"][name]["properties"]
    assert "description" not in new and new["price"]["maximum"]==8000
    assert [v["id"] for v in old["operations"]]==[v["id"] for v in current["operations"]]
    assert action(s,"restore",id=first["id"])["current"]["stale"]
    assert read(s,first,"html")==files["html"]
    assert not action(s,"restore",id=second["id"])["current"]["stale"]


def other():
    for name in ("mixed","contracts","identities","behavior","uploads","sockets","socketio","flow"):
        with Server(exe,"--services") as s:
            if not inspect(s)["websocket"] and name in ("mixed","sockets","socketio"):
                continue
            p=json.loads(Path(f"examples/service-{name}.json").read_bytes())
            if name=="contracts":
                field=p["services"][0]["contracts"]["book"]["inputs"]["body"]["properties"]["unit"]
                field["enum"].append('<img onerror="alert(1)">')
            activate(s,p)
            book=generate(s)
            index,_,events,files=inspect_exports(s,book)
            if name=="mixed":
                assert events["channels"] and any(e["name"]=="order_created" for e in index["events"])
                assert "checkout" in files["markdown"] and "workflow" in files["openapi"]
                action(s,"try",403,id=book["id"],request=dict(operation=buy,body=order))
            if name=="contracts":
                assert "&lt;img" in files["html"] and "<img" not in files["html"]
                assert "/body/start" in files["markdown"]
            if name=="identities":
                assert "ada" not in files["index"]
                action(s,"try",403,id=book["id"],request=dict(operation=index["operations"][0]["id"]))


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as folder:
        ready=Path(folder)/"ready.json"
        with Server(exe,"--services","--ready",str(ready)) as s:
            check(s,ready)
    other()
    print("M59: OpenAPI 3.1, AsyncAPI 2.6, JSON Schema 2020-12, PDF pages, local links, hostile text, interrupted generation, stale restore and isolated try passed")
