"""Independent HTTP and owner preview oracles for the opt-in v2 service router."""
import base64
import hashlib
import http.client
import json
from pathlib import Path
import socket
import sys
from urllib.parse import urlsplit
from server import Server, call, raw
from services import manage, inspect

exe = str(Path(sys.argv[1]).resolve())
prefix = "/services/v1/catalog"
path = "/v1/stores/7/search?tag=early&tag=late&filter%5Bprice%5D%5Bgte%5D=23"
form = "q=a+b%2Bc%26d%3De+%E2%98%83&active=false"
media = "application/x-www-form-urlencoded"
fields = [("X-CLIENT-locale","fr"), ("Cookie","fixture_theme=blue; hidden=value")]
expected = dict(store=7, minimum=23, labels=["early","late"], query="a b+c&d=e ☃",
                active=False, locale="fr", theme="blue")
example = json.loads(Path("examples/http-service.json").read_text())


def route(method, name, target, **extract):
    return dict(method=method, id=name, path=target,auth="default",extract=extract,
                response=dict(status=200,framing="json",records=[{k:{"$get":k} for k in extract}]))


def exercise(s):
    def send(method, target, code, payload=b"", mime=None, headers=()):
        peer = urlsplit(s.data)
        h = http.client.HTTPConnection(peer.hostname,peer.port,timeout=5)
        try:
            h.putrequest(method,prefix+target)
            for k,v in s.test.items():
                h.putheader(k,v)
            if mime:
                h.putheader("Content-Type",mime)
            for k,v in headers:
                h.putheader(k,v)
            if isinstance(payload,str):
                payload=payload.encode()
            h.putheader("Content-Length",str(len(payload)))
            h.endheaders(payload)
            r=h.getresponse()
            content=r.read()
            assert r.status==code,(method,target[:42],r.status,code,content[:120])
            assert r.getheader("access-control-allow-origin") is None
            return dict(r.headers.items()),content
        finally:
            h.close()

    doc=example["services"][0]["document"]
    doc["routes"].extend([
        route("GET","code","/p/{code:int}",code="path.code",labels="query.name[]?"),
        route("GET","name","/p/new"),
        route("OPTIONS","options","/p/{code:int}"),
        route("GET","trail","/path/{rest:*}",segments="path.rest"),
        route("POST","nested","/json",qty="body.items.0.qty",clear="body.clear?",has="body.clear|exists",
              empty="body.empty",ok="body.enabled",absent="body.unknown?",present="body.unknown|exists"),
        route("PUT","save","/text",value="text",regions="header.x-client-region[]"),
        route("PATCH","raw","/blob",length="binary.size",digest="binary.sha256"),
        route("DELETE","erase","/erase/{id}",id="path.id",force="query.force|bool"),
        route("POST","many","/many",fields="form.item[]"),
        route("HEAD","explicit","/head"),
    ])
    base=dict(method="POST",target=prefix+path,account="default",headers=fields,content_type=media,raw=form)
    preview=manage(s,"preview",expected=0,project=example,sample=base)
    assert json.loads(base64.b64decode(preview["response"]["base64"]))==expected
    masked=manage(s,"preview",expected=0,project=example,sample=base,versus=dict(base,raw="q=do-not-echo&active=true"))
    assert masked["comparison"]["changed"]==["active","phrase"]
    assert "do-not-echo" not in str(masked) and "response" not in masked
    assert masked["decision"]["fields"]["labels"]==dict(origin="query",count=2,shape="array")
    assert not inspect(s)["decisions"] and not inspect(s)["runs"]
    for bad,code in [(route("GET","overlap","/p/54"),409),(route("GET","tail","/path/a/b"),409),
                     (route("GET","malformed","/x/{t:*}/extra"),400),(route("POST","reserved","/control/v1"),409),
                     (route("GET","bad","/test",t="header.Authorization"),400),
                     (route("GET","bad","/test",t="cookie.session"),400),
                     (route("GET","bad","/test",t="query.token"),400)]:
        doc["routes"].append(bad)
        manage(s,"preview",code,expected=0,project=example)
        doc["routes"].pop()
    manage(s,"activate",expected=0,project=example,reviewed=preview["review"])
    first=send("POST",path,200,form,media,fields)[1]
    assert json.loads(first)==expected and first==base64.b64decode(preview["response"]["base64"])
    send("POST",path,400,form+"&q=two",media,fields)
    send("POST",path,400,form.replace("false","0"),media,fields)
    send("POST",path,400,form,media,fields+[("x-client-LOCALE","en")])
    send("POST",path,400,form,media,fields+[("Cookie","fixture_theme=dark")])
    send("POST",path,415,form,"application/xml")
    send("POST",path,415,form,media,[("Content-Encoding","gzip")])
    send("POST",path,415,form,media,[("Content-Type",media)])
    send("POST",path,415,form,media+";charset=iso-8859-1")
    send("POST",path,400,"q=%ZZ&active=true",media)
    send("POST",path,400,"q=%FF&active=true",media)
    send("POST",path.replace("gte","bogus"),400,form,media)
    send("GET","/unmatched",404)
    send("GET","/p/new",200)
    send("GET","/p/01",404)
    send("GET","/p/9/",400)
    send("GET","/p/9?name=%80",400)
    send("GET","/p/9",406,headers=[("Accept","application/xml")])
    send("GET","/p/9",406,headers=[("Accept","*/*, application/json;q=0")])
    send("GET","/p/9",200,headers=[("Accept","text/*, application/*;q=0.3")])
    headers,_=send("POST","/p/9",405)
    assert set(headers["allow"].split(", "))=={"GET","HEAD","OPTIONS"}
    send("OPTIONS","/p/9",200)
    send("OPTIONS","/p/9",403,headers=[("Origin","https://example.invalid")])
    send("OPTIONS","/path/abc",405)
    _,body=send("GET","/p/9",200)
    assert json.loads(body)==dict(code=9,labels=[])
    head,empty=send("HEAD","/p/9",200)
    assert not empty and int(head["content-length"])==len(body)
    assert not send("HEAD","/head",200)[1]
    trail=send("GET","/path/a+b/%E2%98%83",200)[1]
    assert json.loads(trail)==dict(segments=["a+b","☃"])
    for bad in ["a%2Fb","a%5Cb","%2e%2e","%252F","%00","%FF","x//y","%2"]:
        send("GET","/path/"+bad,400)
    nested=dict(items=[dict(qty=0)],clear=None,empty="",enabled=False)
    actual=json.loads(send("POST","/json",200,json.dumps(nested),"application/json")[1])
    assert actual==dict(qty=0,clear=None,has=True,empty="",ok=False,absent=None,present=False)
    meta=inspect(s)["decisions"][-1]["fields"]
    assert meta["clear"]["shape"]=="null" and meta["absent"]["shape"]=="missing"
    send("POST","/json",400,'{"items":[],"items":[]}',"application/json")
    body=send("PUT","/text",200,"hello 🌲","text/plain; charset=UTF-8",
              [("x-client-region","a"),("X-Client-Region","b")])[1]
    assert json.loads(body)==dict(value="hello 🌲",regions=["a","b"])
    for n in [65535,65536,65537]:
        raw_bytes=b"\xff"*n
        _,body=send("PATCH","/blob",413 if n>65536 else 200,raw_bytes,"application/octet-stream")
        if n<=65536:
            assert json.loads(body)==dict(length=n,digest=hashlib.sha256(raw_bytes).hexdigest())
    assert json.loads(send("DELETE","/erase/k?force=true",200)[1])==dict(id="k",force=True)
    for n in [127,128,129]:
        body=send("POST","/many",413 if n>128 else 200,"&".join(["item=v"]*n),media)[1]
        if n<=128:
            assert len(json.loads(body)["fields"])==n
    before=inspect(s)["decisions"]
    for head in ["Content-Length: 1\r\nContent-Length: 2", "Transfer-Encoding: invalid"]:
        with raw(s,f"POST {prefix}/many HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                   f"Content-Type: {media}\r\n{head}\r\n\r\nxx") as sock:
            reply=sock.recv(4096)
            assert reply.startswith(b"HTTP/1.1 400") or reply.startswith(b"HTTP/1.1 501")
    assert len(before)<32

    for _ in range(5):
        with raw(s,f"POST {prefix}/many HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                   f"Content-Type: {media}\r\nContent-Length: 99\r\n\r\nitem=") as sock:
            sock.shutdown(socket.SHUT_WR)
            sock.recv(4096)
    assert inspect(s)["decisions"]==before
    assert json.loads(send("POST","/many",200,"item=x&item=y",media)[1])==dict(fields=["x","y"])
    assert manage(s,"drain",expected=1)["active"] is None
    send("GET","/p/9",404)
    assert manage(s,"restore",expected=2)["revision"]==3
    send("GET","/p/9",200)


with Server(exe,"--services") as server:
    exercise(server)
    server.shutdown()
print("M51: typed HTTP, repeated fields, masked comparison, forms, binary, denial, disconnect and recovery passed")
