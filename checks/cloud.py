"""Reference wire clients using HTTP/1.1, standard JSON, zlib and struct only."""
import base64
import http.client
import json
from pathlib import Path
import struct
import sys
from urllib.parse import urlsplit,quote
import zlib
from server import Server,call,bearer

exe=str(Path(sys.argv[1]).resolve())
control="/control/v1/cloud"
sample=json.loads(Path("examples/cloud.json").read_text())
clock="/control/v1/clock"
tenant="123456789012"


def receive(s,path,auth,body,mime):
    u=urlsplit(s.data)
    assert u.hostname=="127.0.0.1" and u.scheme=="http"
    c=http.client.HTTPConnection(u.hostname,u.port,timeout=6)
    try:
        c.request("POST",path,json.dumps(body),auth|{"Content-Type":"application/json"})
        r=c.getresponse()
        assert r.status==200 and r.getheader("Content-Type")==mime,(path,r.status)
        assert r.getheader("Cache-Control")=="no-store"
        data=bytearray()
        while piece:=r.read(7):
            data.extend(piece)
            assert len(data)<65536
        return bytes(data),dict(r.getheaders())
    finally:
        c.close()


def frames(data):
    decoded=[]
    while data:
        length,size,prelude=struct.unpack(">III",data[:12])
        assert zlib.crc32(data[:8])==prelude,"prelude"
        assert 16+size<=length<=len(data)
        msg,data=data[:length],data[length:]
        assert zlib.crc32(msg[:-4])==struct.unpack(">I",msg[-4:])[0],"checksum"
        raw=msg[12:12+size]
        fields={}
        while raw:
            n=raw[0]
            key=raw[1:1+n].decode()
            assert raw[n+1]==7 and key not in fields
            v=struct.unpack(">H",raw[n+2:n+4])[0]
            fields[key]=raw[n+4:n+4+v].decode()
            raw=raw[n+4+v:]
        assert fields[":message-type"]=="event" and fields[":content-type"]=="application/json"
        decoded.append((fields[":event-type"],json.loads(msg[12+size:-4])))
    return decoded


def events(s,path,key,data,named=False,done=False):
    raw,_=receive(s,path,key,data,"text/event-stream")
    result=[]
    entries=raw.decode().split("\n\n")
    assert entries.pop()==""
    if done:
        assert entries.pop()=="data: [DONE]"
    for entry in entries:
        lines=entry.splitlines()
        assert lines[-1].startswith("data: ")
        obj=json.loads(lines[-1][6:])
        assert len(lines)==1+named
        if named:assert lines[0]=="event: "+obj["type"]
        result.append(obj)
    return result


def manage(s,action,status=200,**fields):
    revision=call(s.control,control,s.owner)["revision"]
    return call(s.control,control,s.owner,"POST",dict(action=action,expected=revision,**fields),status)


def bind(s,label,profile):
    issued=s.issue(ttl_seconds=600,label=label,scopes=["cloud"])
    profile=profile|{"tenant":label,"key_id":issued["id"]}
    manage(s,"bind",profile=profile)
    return bearer(issued["test"])


def bedrock(s,key,second):
    base="/cloud/bedrock/us-east-1/"
    root=base+"model/"
    chat=root+"amazon.nova-lite-v1:0/converse"
    scope={"x-mock-signing-scope":tenant+"/us-east-1/bedrock/aws4_request"}
    auth=key|scope
    other=second|{"x-mock-signing-scope":"secondary/us-east-1/bedrock/aws4_request"}
    body={"messages":[{"role":"user","content":[{"text":"review"}]}],"serviceTier":{"type":"priority"}}
    binary="application/vnd.amazon.eventstream"
    call(s.data,chat,key,"POST",body,403)
    call(s.data,chat.replace("us-east-1","invalid"),auth,"POST",body,403)
    call(s.data,chat,auth,"POST",body|{"serviceTier":{"type":"flex"}},403)
    call(s.data,chat,auth,"POST",body|{"guardrailConfig":{}},400)
    blocked={"messages":[{"role":"user","content":[{"text":"blocked"}]}],
             "guardrailConfig":{"guardrailIdentifier":"fixture","guardrailVersion":"1"}}
    assert call(s.data,chat,auth,"POST",blocked)["stopReason"]=="guardrail_intervened"
    for model in ["amazon.nova-lite-v1:0","anthropic.fixture-v1"]:
        path=root+model+"/converse"
        answer=call(s.data,path,auth,"POST",body)
        assert answer["output"]["message"]["content"]==[{"text":"Local fixture"}] and answer["usage"]["totalTokens"]==5
        rows=frames(receive(s,path+"-stream",auth,body,binary)[0])
        assert [k for k,_ in rows]==["messageStart","contentBlockDelta","contentBlockStop","messageStop","metadata"]
        assert rows[1][1]["delta"]["text"]=="Local fixture" and rows[-1][1]["usage"]==answer["usage"]
    request={"messages":[{"role":"user","content":[{"text":"use tool"}]}],
             "toolConfig":{"tools":[{"toolSpec":{"name":"read_note","inputSchema":{"json":{"type":"object"}}}}]}}
    wire,_=receive(s,chat+"-stream",auth,request,binary)
    parts=frames(wire)
    tid=parts[1][1]["start"]["toolUse"]["toolUseId"]
    assert json.loads("".join(v["delta"]["toolUse"]["input"] for k,v in parts if k=="contentBlockDelta"))=={"id":12}
    assert parts[-2][1]["stopReason"]=="tool_use"
    def feedback(content):
        return {"messages":[{"role":"user","content":[{"toolResult":{"toolUseId":tid,"content":content,"status":"success"}}]}]}
    call(s.data,chat,auth,"POST",feedback([]),400)
    reply=feedback([{"text":"ok"}])
    call(s.data,chat,other,"POST",reply,409)
    call(s.data,chat.replace("amazon.nova-lite-v1:0","anthropic.fixture-v1"),auth,"POST",reply,409)
    damaged,_=receive(s,chat+"-stream",auth|{"x-mock-frame":"corrupt"},reply,binary)
    for frame,reason in [(damaged,"checksum"),(bytes([1])+wire[1:],"prelude")]:
        try:
            frames(frame)
        except AssertionError as failure:
            assert str(failure)==reason
        else:
            raise AssertionError("corrupted frame accepted")
    assert call(s.data,chat,auth,"POST",reply)["output"]["message"]["content"][0]["text"]=="Result recorded"
    call(s.data,chat,auth,"POST",reply,409)
    for model,payload in [("amazon.titan-text-lite-v1",{"inputText":"hello"}),
        ("anthropic.fixture-v1",{"anthropic_version":"bedrock-2023-05-31","messages":[{"role":"user","content":"Hi"}],"max_tokens":16})]:
        path=root+model+"/invoke"
        plain=call(s.data,path,auth,"POST",payload)
        stream=frames(receive(s,path+"-with-response-stream",auth,payload,binary)[0])
        assert all(k=="chunk" for k,_ in stream)
        rows=[json.loads(base64.b64decode(v["bytes"],validate=True)) for _,v in stream]
        if "titan" in model:
            assert plain["results"][0]["outputText"]==rows[0]["outputText"]=="Local fixture"
        else:
            assert plain["content"][0]["text"]==rows[2]["delta"]["text"]=="Local fixture"
            assert rows[-1]["type"]=="message_stop"
    call(s.data,root+"unknown/invoke",auth,"POST",{},404)
    path=base+"async-invoke"
    request={"clientRequestToken":"job","modelId":"amazon.mock-video","modelInput":{"prompt":"example"},
             "outputDataConfig":{"s3OutputDataConfig":{"s3Uri":"s3://mock-only/result"}}}
    def start(body):
        return call(s.data,path,auth,"POST",body)["invocationArn"]
    # Disconnect after headers, before reading the async admission receipt.
    endpoint=urlsplit(s.data)
    assert endpoint.hostname=="127.0.0.1"
    c=http.client.HTTPConnection(endpoint.hostname,endpoint.port,timeout=5)
    c.request("POST",path,json.dumps(request),auth|{"Content-Type":"application/json"})
    lost=c.getresponse()
    assert lost.status==200
    lost.close()
    c.close()
    assert call(s.control,control,s.owner)["scopes"][0]["jobs"]==1
    arn=start(request)
    assert call(s.control,control,s.owner)["scopes"][0]["jobs"]==1
    assert start(request)==arn
    failed=request|{"modelInput":{"prompt":"fail"}}
    call(s.data,path,auth,"POST",failed,409)
    failure=start(failed|{"clientRequestToken":"bad"})
    def status(token):
        return call(s.data,path+"/"+quote(token,safe=""),auth)["status"]
    call(s.data,path+"/"+arn,other,expected=404)
    assert status(arn)=="InProgress"
    manage(s,"switch",service="bedrock",disabled=True)
    call(s.data,path+"/"+quote(arn,safe=""),auth,expected=404)
    manage(s,"switch",service="bedrock",disabled=False)
    call(s.control,clock,s.owner,"POST",dict(id="jobs",expected=1,op="advance",ms=100))
    assert status(arn)=="Completed" and status(failure)=="Failed"


def special(s,key,other):
    text="Local fixture"
    body=dict(messages=[{"role":"user","content":"test"}])
    root="/cloud/azure/"+tenant+"/openai/"
    path=root+"deployments/blue/chat/completions?api-version="
    for v in ["2024-06-01","2024-10-21","v1"]:
        url=root+"v1/chat/completions" if v=="v1" else path+v
        payload=body|{"model":"blue"} if v=="v1" else body
        assert call(s.data,url,key,"POST",payload)["choices"][0]["message"]["content"]==text
        assert events(s,url,key,payload|{"stream":True},done=True)[1]["choices"][0]["delta"]["content"]==text
        call(s.data,url,other,"POST",payload,404)
    call(s.data,path+"unknown",key,"POST",body,400)
    call(s.data,path.replace("blue","green")+"2024-10-21",key,"POST",body,404)
    vertex=f"/cloud/vertex/v1/projects/{tenant}/locations/us-central1/publishers/google/models/fixture:"
    request={"contents":[{"role":"user","parts":[{"text":"test"}]}],"generationConfig":{"maxOutputTokens":50}}
    plain=call(s.data,vertex+"generateContent",key,"POST",request)
    assert plain["candidates"][0]["content"]["parts"][0]["text"]==text
    assert events(s,vertex+"streamGenerateContent?alt=sse",key,request)==[plain]
    call(s.data,vertex+"generateContent",other,"POST",request,404)
    call(s.data,vertex.replace("us-central1","europe-west1")+"generateContent",key,"POST",request,404)
    workers=f"/cloud/workers/client/v4/accounts/{tenant}/ai/"
    assert call(s.data,workers+"run/@cf/mock/fixture",key,"POST",dict(prompt="test"))["result"]["response"]==text
    url=workers+"v1/chat/completions"
    call(s.data,url,key,"POST",body,403)
    gateway=key|{"cf-aig-gateway-id":"demo"}
    payload=body|{"model":"@cf/mock/fixture"}
    for expected in ["MISS","HIT"]:
        data,headers=receive(s,url,gateway,payload,"application/json")
        assert headers["cf-aig-cache-status"]==expected
        assert json.loads(data)["model"]==payload["model"]
    assert len(events(s,url,gateway,payload|{"stream":True},done=True))==3
    call(s.data,url,other|{"cf-aig-gateway-id":"demo"},"POST",payload,404)
    co="/cloud/cohere/v2/chat"
    coq={"messages":[{"role":"user","content":"cite"}],"model":"command-fixture","citation_options":{"mode":"accurate"}}
    assert call(s.data,co,key,"POST",coq,400)["error"]["code"]=="missing_citation_source"
    coq["documents"]=[{"id":"note","data":{"text":text}}]
    cite=call(s.data,co,key,"POST",coq)["message"]["citations"][0]
    assert text[cite["start"]:cite["end"]]==cite["text"] and cite["sources"][0]["id"]=="note"
    rows=events(s,co,key,coq|{"stream":True},named=True)
    assert [r["type"] for r in rows]==["message-start","content-start","content-delta","content-end","citation-start","citation-end","message-end"]
    assert rows[4]["delta"]["message"]["citations"]==cite
    fim="/cloud/mistral/v1/fim/completions"
    req={"model":"codestral-fixture","prompt":"return a ","suffix":" b;","random_seed":17}
    result=call(s.data,fim,key,"POST",req)
    assert req["prompt"]+result["choices"][0]["message"]["content"]+req["suffix"]=="return a + b;"
    assert events(s,fim,key,req|{"stream":True},done=True)[1]["choices"][0]["delta"]["content"]=="+"
    call(s.data,fim,key,"POST",req|{"suffix":"missing"},400)
    manage(s,"switch",service="cohere",disabled=True)
    call(s.data,co,key,"POST",coq,404)
    assert call(s.data,fim,key,"POST",req)["model"]==req["model"]
    manage(s,"switch",service="cohere",disabled=False)
    call(s.data,co,key,"POST",coq)
    call(s.control,clock,s.owner,"POST",dict(id="ttl",op="advance",expected=2,ms=59900))
    call(s.data,co,key,"POST",coq,403)


with Server(exe) as s:
    call(s.control,clock,s.owner,"POST",dict(id="pause",op="pause",expected=0))
    call(s.control,control,s.test,expected=401)
    manage(s,"bind",403,profile=sample|{"key_id":1})
    manage(s,"bind",400,profile=sample|{"region":"unlisted"})
    key=bind(s,tenant,sample)
    second=bind(s,"secondary",sample|{"deployment":"green","location":"europe-west1","tier":"default"})
    own="/cloud/azure/secondary/openai/deployments/green/chat/completions?api-version=2024-10-21"
    assert call(s.data,own,second,"POST",{"messages":[{"role":"user","content":"test"}]})["model"]=="green"
    bedrock(s,key,second)
    special(s,key,second)
    assert manage(s,"drop",key_id=2)["scopes"][0]["profile"]["tenant"]=="secondary"
print("M37: Bedrock regional and framed operations, tool ownership, async jobs, Azure, Vertex, Workers, Cohere and FIM passed")
