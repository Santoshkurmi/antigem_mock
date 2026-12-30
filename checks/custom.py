"""Wire framing, import review, scope and bounded extension checks."""
from copy import deepcopy
from pathlib import Path
from urllib.parse import urlsplit
import base64
import hashlib
import http.client
import json
import struct
import sys
from server import Server,call,bearer

exe=str(Path(sys.argv[1]).resolve())
constrained=sys.argv[2:]==["--without-extensions"]
ctl="/control/v1/custom"
prefix="/custom/v1"
example=json.loads(Path("examples/custom.json").read_text())
spec=json.loads(Path("examples/custom-openapi.json").read_text())


def status(s):
    return call(s.control,ctl,s.owner)


def admin(s,action,code=200,**body):
    return call(s.control,ctl,s.owner,"POST",dict(action=action,**body),code)


def review(s,doc,code=200):
    return admin(s,"preview",code,expected=status(s)["revision"],document=doc)


def publish(s,doc,code=200):
    v=review(s,doc)
    return admin(s,"activate",code,expected=status(s)["revision"],document=v["document"],reviewed=v["review"])


def module(body=b"\x20\x00\x41\x01\x6a",prefix=b"",memory=b"",out=127):
    # Closed map(i32) -> i32, with a single local parameter.
    header=b"\0asm\x01\0\0\0"
    sig=bytes([1,6,1,0x60,1,127,1,out])
    function=bytes([3,2,1,0])
    export=bytes([7,7,1,3])+b"map"+bytes([0,0])
    code=bytes([10,len(body)+4,1,len(body)+2,0])+body+b"\x0b"
    return dict(abi="map-i32/v1",capabilities=["map_i32"],
                base64=base64.b64encode(header+sig+prefix+function+memory+export+code).decode())


def check(s):
    call(s.control,ctl,s.test,expected=401)
    auth=bearer(s.issue(scopes=["custom"],label="shop",ttl_seconds=120)["test"])
    other=bearer(s.issue(scopes=["custom"],label="other",ttl_seconds=120)["test"])
    assert status(s)["extensions"]!=constrained
    assert admin(s,"example")==example
    def send(path,body,code=200,key=auth,method="POST"):
        return call(s.data,prefix+path,key,method,body,code)
    path="/orders/r17?language=en"
    data=dict(request=dict(message="Hello"))
    send(path,data,404)
    candidate=review(s,example)
    assert status(s)["revision"]==0
    bad=deepcopy(example)
    bad["routes"][0]["response"]["status"]=202
    admin(s,"activate",409,expected=0,document=bad,reviewed=candidate["review"])
    assert publish(s,example)["revision"]==1
    admin(s,"activate",409,expected=0,document=example,reviewed=candidate["review"])
    assert send(path,data,201)=={"order":"r17","locale":"en","answer":"Hello, local client! 🌲"}
    send(path,data,403,key=other)
    send(path,data,403,key=s.test)
    send(path,data,403,key=bearer(s.issue(scopes=["custom"],models=[],label="shop",ttl_seconds=60)["test"]))
    send(path+"&language=fr",data,400)
    send("/orders/r17",data,400)
    send("/orders/%2e%2e?language=en",data,400)
    send(path,{"request":{"message":"SECRET_SENTINEL"}},400)
    send(path,{},400)
    send(path,data,404,method="PUT")
    call(s.data,"/control/v1/keys",auth,expected=403)
    for key,value,code in [("repeat",100000,413),("headers",{"connection":"upgrade"},400),
                           ("headers",{"set-cookie":"fake"},400),("headers",{"x-fixture-data":"hi\r\nX-Evil: true"},400),
                           ("records",[{"$get":"not_declared"}],400),("status",302,400),("event","bad\nname",400)]:
        invalid=deepcopy(example)
        invalid["routes"][0]["response"][key]=value
        review(s,invalid,code)
    for route in ["/orders/new","/orders/{other}"]:
        shadow=deepcopy(example["routes"][0])
        shadow["id"]="another"
        shadow["path"]=route
        review(s,example|{"routes":example["routes"]+[shadow]},409)
    review(s,example|{"routes":[example["routes"][0]|{"path":"/control/{order}"}]},409)
    assert status(s)["revision"]==1
    assert admin(s,"import",document=spec,auth="shop")["routes"][0]["path"]=="/shipments/{order}"
    for malformed in [spec|{"servers":[{"url":"https://invalid.example"}]},
                      spec|{"paths":{"/a":{"$ref":"https://invalid.example"}}}]:
        admin(s,"import",400,document=malformed,auth="shop")
    converted=admin(s,"import",document=spec,auth="shop")
    assert status(s)["revision"]==1
    publish(s,converted)
    assert send("/shipments/r1?unit=kg",None,method="GET")=={"weight":2}
    routes=[]
    for framing in ["json","ndjson","sse","length","array","binary"]:
        records=[{"line":{"$get":"index"},"text":{"$get":"answer"}}]
        res=dict(status=200,framing=framing,headers={"x-fixture-mode":framing},records=records,repeat=3)
        if framing=="sse":res["event"]="inventory"
        if framing=="json":res["repeat"]=1
        if framing=="binary":
            res["records"]=["AAH/"]
            res["repeat"]=1
        routes.append(dict(id=framing,path="/"+framing,auth="shop",method="POST",extract={"answer":"body.value"},response=res))
    mapped=example|{"routes":routes}
    publish(s,mapped)
    host=urlsplit(s.data)
    assert host.hostname=="127.0.0.1"
    for route in routes:
        key=route["id"]
        conn=http.client.HTTPConnection(host.hostname,host.port,timeout=5)
        text="tile 🌲\nnext"
        conn.request("POST",prefix+"/"+key,json.dumps({"value":text}),auth|{"Content-Type":"application/json"})
        r=conn.getresponse()
        assert r.status==200 and r.getheader("X-Fixture-Mode")==key and r.getheader("x-content-type-options")=="nosniff"
        assert not r.getheader("Set-Cookie")
        wire=r.read()
        conn.close()
        expected=[dict(line=i,text=text) for i in range(3)]
        if key=="binary":
            assert wire==b"\x00\x01\xff"
        elif key=="json":
            assert json.loads(wire)==expected[0]
        elif key=="array":
            assert json.loads(wire)==expected
        elif key=="sse":
            assert [json.loads(x.removeprefix(b"event: inventory\ndata: ")) for x in wire.split(b"\n\n")[:-1]]==expected
        elif key=="ndjson":
            assert [json.loads(x)for x in wire.splitlines()]==expected
        else:
            values=[]
            while wire:
                n=struct.unpack(">I",wire[:4])[0]
                values.append(json.loads(wire[4:n+4]))
                wire=wire[n+4:]
            assert values==expected
    huge=deepcopy(mapped)
    huge["routes"][1]["response"]["repeat"]=128
    publish(s,huge)
    send("/ndjson",{"value":"abc "*900},413)
    admin(s,"rollback",expected=status(s)["revision"])
    if constrained:
        admin(s,"inspect",503,module=module())
        assert send("/json",dict(value=4))["text"]==4
        return
    def bind(m):
        info=admin(s,"inspect",module=m)
        digest=info["digest"]
        assert hashlib.sha256(base64.b64decode(m["base64"])).hexdigest()==digest
        assert digest not in status(s)["approved"]
        r=deepcopy(routes[0])
        r["id"]="map"
        r["path"]="/compute"
        r["extension"]={"digest":digest,"input":"answer"}
        r["response"]["records"]=[{"$get":"result"}]
        doc=example|{"routes":[r,routes[0]]}
        publish(s,doc,503)
        admin(s,"approve",409,module=m,reviewed="0"*64)
        admin(s,"approve",module=m,reviewed=digest)
        publish(s,doc)
        return digest
    admin(s,"inspect",400,module=module()|{"abi":"unknown"})
    admin(s,"inspect",400,module=module()|{"capabilities":["network"]})
    admin(s,"inspect",400,module=module(memory=bytes([5,3,1,0,2])))
    admin(s,"inspect",400,module=module(body=b"\x42\x01",out=126))
    imports=bytes([2,7,1,1,97,1,98,0,0])
    assert admin(s,"inspect",400,module=module(prefix=imports))["error"]["code"]=="extension_capability"
    good=bind(module())
    for _ in range(2):
        assert send("/compute",dict(value=41))==42
    send("/compute",dict(value="41"),400)
    runaway=bind(module(body=bytes([3,64,12,0,11,0])))
    assert send("/compute",dict(value=1),400)["error"]["code"]=="extension_trap"
    assert runaway in status(s)["quarantined"]
    send("/compute",dict(value=1),503)
    assert send("/json",dict(value=4))["text"]==4
    admin(s,"rollback",expected=status(s)["revision"])
    assert send("/compute",dict(value=41))==42
    admin(s,"quarantine",digest=good)
    send("/compute",dict(value=1),503)
    assert send("/json",dict(value=4))["text"]==4


with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as service:
    check(service)
print("M42: strict custom mapping, OpenAPI review, six framings and extension boundaries passed", "declarative" if constrained else "with WASM")
