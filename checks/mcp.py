"""Raw MCP wire oracle independent of the TypeScript client and Rust schemas."""
from copy import deepcopy
import http.client
import json
from pathlib import Path
import selectors
import subprocess
import sys
import time
from urllib.parse import urlsplit

from server import Server,call,bearer
from chat import sample,chat_path

exe=str(Path(sys.argv[1]).resolve())
modern="2026-07-28"
legacy="2025-11-25"
version="io.modelcontextprotocol/protocolVersion"
caps="io.modelcontextprotocol/clientCapabilities"
level="io.modelcontextprotocol/logLevel"
subscription="io.modelcontextprotocol/subscriptionId"
cfg=json.loads(Path("examples/mcp.json").read_text())
catalog=json.loads(Path("examples/toolbox.json").read_text())
fixture=json.loads(Path("examples/project.json").read_text())
info=dict(name="independent-test",version="1.0")
key={"key_id":1,"run":"demo"}
endpoint="/control/v1/mcp"
uri="mock://project/src/price.ts"
headers={"x-mock-actor":"developer","x-mock-run":"demo","Content-Type":"application/json","Accept":"application/json, text/event-stream"}


def rpc(method,i=None,params=None,v=modern,cap=None):
    body={"jsonrpc":"2.0","method":method,"params":deepcopy(params or {})}
    if i is not None:body["id"]=i
    if v!=legacy and i is not None:
        body["params"].setdefault("_meta",{}).update({version:v,caps:cap or {}})
    return body


def exchange(s,body=None,status=200,session=None,v=modern,extra=None,verb="POST",stream=False):
    h=headers|s.test
    if session:h["Mcp-Session-Id"]=session
    if v:h["MCP-Protocol-Version"]=v
    if isinstance(body,dict) and v==modern:
        h["Mcp-Method"]=body.get("method","")
        name={"tools/call":"name","prompts/get":"name","resources/read":"uri"}.get(h["Mcp-Method"])
        if name:h["Mcp-Name"]=body["params"].get(name,"")
    h.update(extra or {})
    c=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=4)
    c.request(verb,"/mcp",json.dumps(body) if body is not None else None,h)
    r=c.getresponse()
    assert r.status==status,(verb,r.status,status,body.get("method")if type(body)is dict else "")
    assert r.getheader("Cache-Control")=="no-store"
    if stream:
        assert r.getheader("Content-Type")=="text/event-stream"
        return c,r
    try:
        data=r.read()
        return (json.loads(data)if data else None,r.getheader("Mcp-Session-Id"))
    finally:c.close()


def request(s,method,i=1,params=None,status=200,**options):
    body=rpc(method,i,params,options.get("v",modern),options.pop("cap",None))
    return exchange(s,body,status,**options)[0]


def event(r):
    while True:
        data=r.readline()
        assert data,"Unexpected end of event stream"
        if data.startswith(b"data: "):
            record=json.loads(data[6:])
            assert r.readline()==b"\n"
            return record


def owner(s,action,status=200,**params):
    return call(s.control,endpoint,s.owner,"POST",dict(action=action,**params),status)


def state(s):
    return call(s.control,endpoint,s.owner)


def registry(s):
    return call(s.control,"/control/v1/toolbox",s.owner)


def configure(s,config):
    return owner(s,"configure",expected=state(s)["revision"],config=config)


def project(s,**req):
    return call(s.control,"/control/v1/projects",s.owner,"POST",{"action":"apply","key":key,"request":req})


def wait(read,predicate):
    end=time.monotonic()+3
    while time.monotonic()<end:
        value=read()
        if predicate(value):return value
        time.sleep(.02)
    raise AssertionError("State transition timeout")


def initialize(s,cap=None):
    init=rpc("initialize",1,dict(protocolVersion=legacy,capabilities=cap or {},clientInfo=info),legacy)
    data,token=exchange(s,init,v=None)
    assert token and data["result"]["protocolVersion"]==legacy
    assert request(s,"tools/list",2,v=legacy,session=token)["error"]["code"]==-32000
    assert request(s,"notifications/initialized",None,v=legacy,session=token,status=202)is None
    return token


def basics(s):
    request(s,"server/discover",status=403)
    owner(s,"configure",400,expected=0,config=cfg|{"versions":["unreviewed"]})
    inventory=deepcopy(catalog)
    call(s.control,"/control/v1/toolbox",s.owner,"POST",dict(action="install",expected=0,inventory=inventory))
    call(s.control,"/control/v1/projects",s.owner,"POST",dict(action="open",key=key,fixture=fixture))
    assert owner(s,"example")==cfg
    configure(s,cfg)
    owner(s,"configure",409,config=cfg,expected=0)
    call(s.control,endpoint,s.test,expected=401)
    bad=bearer(s.issue(ttl_seconds=60,scopes=["generate"])["test"])
    request(s,"server/discover",status=403,extra=bad)
    restricted=bearer(s.issue(ttl_seconds=60,scopes=["mcp"])["test"])
    request(s,"server/discover",status=403,extra=restricted)
    request(s,"server/discover",status=401,extra={"Authorization":"Bearer absent"})
    request(s,"server/discover",status=403,extra={"x-mock-actor":"hidden"})
    request(s,"server/discover",status=403,extra={"Origin":"https://invalid.test"})
    request(s,"server/discover",status=406,extra={"Accept":"application/json"})
    exchange(s,status=405,verb="GET")
    wrong=request(s,"server/discover",v="2024-12-01",status=400)
    assert wrong["error"]["code"]==-32022 and modern in wrong["error"]["data"]["supported"]
    v=request(s,"server/discover",extra={"Mcp-Method":"other"},status=400)
    assert v["error"]["code"]==-32020
    request(s,"resources/read",params={"uri":uri},extra={"Mcp-Name":"mock://other"},status=400)
    assert request(s,"server/discover")["result"]["resultType"]=="complete"
    assert request(s,"ping",status=404)["error"]["code"]==-32601
    assert request(s,"unknown",status=404)["error"]["code"]==-32601
    assert request(s,"tools/list",0)["id"]==0
    first=request(s,"tools/list")["result"]
    assert [d["name"]for d in first["tools"]]==["http_get","search"]
    assert first["ttlMs"]==0 and first["cacheScope"]=="private"
    assert len(request(s,"tools/list",params={"cursor":first["nextCursor"]})["result"]["tools"])==2
    assert request(s,"tools/list",params={"cursor":first["nextCursor"]},extra={"x-mock-actor":"writer"})["error"]["code"]==-32602
    for name in ["missing","file_issue","reserve_stock","fixture_sample"]:
        assert request(s,"tools/call",params={"name":name,"arguments":{}})["error"]["code"]==-32602
    bad_args={"name":"read_note","arguments":{"id":12,"authorization":"SECRET_SENTINEL"}}
    assert request(s,"tools/call",params=bad_args)["error"]["code"]==-32602
    assert request(s,"resources/read",params={"uri":"mock://project/../host"})["error"]["code"]==-32002
    assert request(s,"resources/read",params={"uri":uri})["result"]["contents"][0]["text"]==fixture["entries"][1]["content"]["text"]
    assert request(s,"resources/templates/list")["result"]["resourceTemplates"][0]["uriTemplate"]=="mock://project/{+path}"
    assert "SECRET_SENTINEL" not in json.dumps(state(s))
    return first

def live(s,first):
    options={"toolsListChanged":True,"promptsListChanged":True,"resourcesListChanged":True,"resourceSubscriptions":[uri]}
    listen=rpc("subscriptions/listen",40,{"notifications":options})
    c,r=exchange(s,listen,stream=True)
    ack=event(r)
    assert ack["method"]=="notifications/subscriptions/acknowledged"
    assert ack["params"]["_meta"][subscription]==40 and ack["params"]["notifications"]==options
    resources=request(s,"resources/list")["result"]
    edit=json.loads(Path("examples/project-steps.json").read_text())["steps"][3]
    project(s,**(edit|{"expected":1}))
    assert event(r)["method"]=="notifications/resources/updated"
    stale=request(s,"resources/list",params={"cursor":resources["nextCursor"]})
    assert stale["error"]["code"]==-32602
    project(s,op="edit",expected=2,id="create",change={"kind":"create","path":"new.txt","content":{"kind":"text","text":"example"}})
    assert event(r)["method"]=="notifications/resources/list_changed"
    # Only the first dropped event is suppressed. Recover by reading the list.
    owner(s,"drop_notification")
    owner(s,"templates",expected=state(s)["prompt_revision"],templates={"custom":"Check {topic}"})
    wait(lambda:state(s),lambda a:a["dropped"]==1)
    assert request(s,"prompts/list")["result"]["prompts"][0]["name"]=="custom"
    # The operator must be able to change schemas while an approval is pending.
    callmsg=rpc("tools/call",70,{"name":"create_event","arguments":{"title":"Demo"},"_meta":{"progressToken":"ticket"}})
    pending,stream=exchange(s,callmsg,stream=True)
    assert event(stream)["params"]["message"]=="Awaiting approval"
    assert request(s,"tools/list",70)["error"]["code"]==-32600
    owner(s,"templates",expected=state(s)["prompt_revision"],templates={"updated":"Again {topic}"})
    assert event(r)["method"]=="notifications/prompts/list_changed"
    inventory=deepcopy(catalog)
    inventory["revision"]=2
    inventory["tools"][0]["revision"]=2
    inventory["tools"][0]["arguments"]["properties"]["resource"]["enum"]=["orders"]
    call(s.control,"/control/v1/toolbox",s.owner,"POST",{"action":"install","inventory":inventory,"expected":1})
    assert event(r)["method"]=="notifications/tools/list_changed"
    assert event(stream)["result"]["isError"] and not stream.read()
    pending.close()
    assert request(s,"tools/list",params={"cursor":first["nextCursor"]})["error"]["code"]==-32602
    args={"name":"http_get","arguments":{"resource":"events"}}
    assert request(s,"tools/call",params=args)["error"]["code"]==-32602
    args.update(arguments={"resource":"orders"},_meta={"io.antigem/catalog":1})
    assert request(s,"tools/call",params=args)["error"]["code"]==-32602
    r.close();c.close()
    wait(lambda:state(s),lambda a:a["active"]==0)
    conn,resp=exchange(s,rpc("subscriptions/listen",41,{"notifications":options}),stream=True)
    assert event(resp)["params"]["_meta"][subscription]==41
    resp.close();conn.close()

    # An HTTP disconnect while waiting for permission must cancel the operation.
    conn,resp=exchange(s,callmsg,stream=True)
    assert event(resp)["method"]=="notifications/progress"
    job=next(v for v in registry(s)["calls"]if v["stage"]=="approval")
    resp.close();conn.close()
    find=lambda:next(v for v in registry(s)["calls"]if v["binding"]==job["binding"])
    wait(find,lambda a:a["stage"]=="canceled")
    assert find()["attempt"] is None
    before=len(registry(s)["calls"])
    owner(s,"partial_reply")
    conn,resp=exchange(s,rpc("tools/call",71,{"name":"read_note","arguments":{"id":12}}),stream=True)
    data=resp.read()
    assert data.endswith(b'{"jsonrpc":') and len(registry(s)["calls"])==before
    conn.close()
    conn,resp=exchange(s,rpc("tools/call",72,{"name":"search","arguments":{"query":"local"},"_meta":{"progressToken":0,level:"info"}}),stream=True)
    assert event(resp)["method"]=="notifications/message"
    assert [event(resp)["params"]["progress"]for _ in range(2)]==[1,2]
    assert event(resp)["id"]==72
    resp.close();conn.close()


def inputs(s):
    configure(s,cfg|{"sampling":True,"elicitation":True})
    args={"name":"fixture_sample","arguments":{}}
    blocked=request(s,"tools/call",params=args,status=400)
    assert blocked["error"]["code"]==-32021
    supported={"sampling":{}}
    begin=request(s,"tools/call",params=args,cap=supported)["result"]
    assert begin["resultType"]=="input_required"
    assert begin["inputRequests"]["sample"]["method"]=="sampling/createMessage"
    # This client always supplies an invented stub. There is no backing model.
    reply={"model":"test","role":"assistant","content":{"type":"text","text":"stub"}}
    continuation=args|{"requestState":begin["requestState"],"inputResponses":{"sample":reply}}
    assert request(s,"tools/call",params=continuation,cap=supported,extra={"x-mock-actor":"writer"})["error"]["code"]==-32602
    big=deepcopy(continuation)
    big["inputResponses"]["sample"]["content"]["text"]="x"*8200
    request(s,"tools/call",params=big,cap=supported,status=413)
    result=request(s,"tools/call",params=continuation,cap=supported)
    assert result["result"]["resultType"]=="complete" and not result["result"]["isError"]
    assert "stub" not in json.dumps(result)
    assert request(s,"tools/call",params=continuation,cap=supported)["error"]["code"]==-32602
    token=initialize(s,{"elicitation":{"form":{}}})
    legacy_request=lambda name,i,params=None,**kw:request(s,name,i,params,session=token,v=legacy,**kw)
    assert legacy_request("ping",3)["result"]=={}
    assert legacy_request("ping",3)["error"]["code"]==-32600
    request(s,"ping",4,session=token,v=legacy,status=404,extra={"x-mock-actor":"writer"})
    legacy_request("logging/setLevel",4,{"level":"info"})
    legacy_request("resources/subscribe",5,{"uri":uri})
    conn,resp=exchange(s,session=token,v=legacy,verb="GET",stream=True)
    owner(s,"templates",expected=state(s)["prompt_revision"],templates={"check":"Verify {topic}"})
    assert event(resp)["method"]=="notifications/prompts/list_changed"
    resp.close();conn.close()
    asking=rpc("tools/call",7,{"name":"fixture_ask","arguments":{}},legacy)
    conn,resp=exchange(s,asking,v=legacy,session=token,stream=True)
    prompt=event(resp)
    assert prompt["method"]=="elicitation/create" and "id" in prompt
    msg={"jsonrpc":"2.0","id":prompt["id"],"result":{"action":"accept","content":{"label":"sample"}}}
    wrong=deepcopy(msg)
    wrong["result"]["content"]["label"]="x"*8192
    exchange(s,wrong,413,v=legacy,session=token)
    exchange(s,msg|{"id":"unrelated"},400,v=legacy,session=token)
    exchange(s,msg,202,v=legacy,session=token)
    assert not event(resp)["result"]["isError"]
    resp.close();conn.close()
    exchange(s,msg,400,v=legacy,session=token)
    exchange(s,status=204,verb="DELETE",session=token,v=legacy)
    request(s,"ping",8,v=legacy,session=token,status=404)
    assert state(s)["pending_input"]==0
    pending,stream=exchange(s,rpc("tools/call",81,{"name":"create_event","arguments":{"title":"Grant change"},"_meta":{"progressToken":"p"}}),stream=True)
    assert event(stream)["method"]=="notifications/progress"
    configure(s,cfg|{"actors":["writer"]})
    assert event(stream)["error"]["code"]==-32000
    stream.close();pending.close()
    configure(s,cfg)
    owner(s,"disable",expected=state(s)["revision"],version=modern)
    assert request(s,"server/discover",status=400)["error"]["code"]==-32022
    assert initialize(s)
    assert call(s.data,chat_path,s.test,"POST",sample)["object"]=="chat.completion"
    assert "PRIVATE_MARKER" not in json.dumps(state(s)) and s.keys["test"] not in json.dumps(state(s))

def stdio(v):
    p=subprocess.Popen([exe,"mcp","--stdio","--revision",v,"--sample"],stdin=subprocess.PIPE,
                       stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
    def send(*messages):
        data=b"".join(json.dumps(msg).encode()+b"\n" for msg in messages)
        assert p.stdin.write(data)==len(data)
    pending=bytearray()
    def receive():
        deadline=time.monotonic()+4
        with selectors.DefaultSelector()as sel:
            sel.register(p.stdout,selectors.EVENT_READ)
            while b"\n" not in pending:
                assert sel.select(max(0,deadline-time.monotonic())),"Stdio timeout"
                chunk=p.stdout.read(8192)
                assert chunk and len(pending)+len(chunk)<=262144
                pending.extend(chunk)
        end=pending.index(b"\n")+1
        raw=bytes(pending[:end])
        del pending[:end]
        assert b"SECRET_SENTINEL"not in raw
        return json.loads(raw)
    try:
        if v==legacy:
            send(rpc("initialize",1,{"protocolVersion":legacy,"clientInfo":info,"capabilities":{}},legacy))
            assert receive()["result"]["protocolVersion"]==legacy
            send(rpc("notifications/initialized",v=legacy))
        else:
            send(rpc("server/discover",1,v="1900-01-01"))
            assert receive()["error"]["code"]==-32022
        # Submit the collision before observing progress. A slow reader cannot
        # accidentally turn the second request into a later reuse of the ID.
        send(rpc("tools/call","slow",{"name":"search","arguments":{"query":"local"},"_meta":{"progressToken":"progress"}},v),
             rpc("tools/list","slow",v=v))
        pair=[receive(),receive()]
        assert sum(x.get("method")=="notifications/progress" and x["params"]["progressToken"]=="progress" for x in pair)==1,pair
        assert sum(x.get("id")=="slow" and x.get("error",{}).get("code")==-32600 for x in pair)==1,pair
        send(rpc("notifications/cancelled",None,{"requestId":"slow"},v))
        time.sleep(.36)
        send(rpc("prompts/list",5,v=v))
        reply=receive()
        if reply.get("method")=="notifications/progress":
            # A second scheduled progress update may already be in the pipe.
            assert reply["params"]["progressToken"]=="progress" and reply["params"]["progress"]==2
            reply=receive()
        assert reply["id"]==5 and "result" in reply
        p.stdin.write(b"{bad\n")
        assert receive()["error"]["code"]==-32700
        p.stdin.write(b"x"*262145+b"\n")
        assert receive()["error"]["code"]==-32600
        send(rpc("tools/call",6,{"name":"read_note","arguments":{"id":13}},v))
        assert receive()["result"]["structuredContent"]=={"text":"Second note"}
        p.stdin.close()
        assert p.wait(4)==0 and not p.stderr.read()
    finally:
        if p.poll()is None:p.kill();p.wait(4)


if __name__=="__main__":
    for v in [modern,legacy]:stdio(v)
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve()))as server:
        first=basics(server)
        live(server,first)
        inputs(server)
        server.shutdown()
    print("M31: two raw MCP revisions, actor and key scope, live changes, lost notifications, canceled and partial calls, bounded correlated inputs and LLM independence passed")
