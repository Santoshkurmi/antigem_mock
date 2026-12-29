"""Gemini and Interactions are distinct protocol peers."""
import http.client
import json
from pathlib import Path
import sys
import time
from urllib.parse import urlsplit
from server import Server, call

beta="/gemini/v1beta/"
models=beta+"models/demo-a:"
interact=beta+"interactions"
cache=beta+"cachedContents"
scenario=str(Path("examples/gemini.json").resolve())


def contents(text):
    return {"contents":[{"parts":[{"text":text}]}]}


def streamed(s,url,body,lost=False,extra=None):
    headers={"x-goog-api-key":s.keys["test"],"Content-Type":"application/json"}
    c=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=5)
    c.request("POST",url,json.dumps(body),headers| (extra or {}))
    response=c.getresponse()
    assert response.status==200, response.status
    try:
        payload=response.read()
        assert not lost
    except http.client.IncompleteRead as exc:
        assert lost
        payload=exc.partial
    finally:
        c.close()
    if response.getheader("content-type")=="application/json":
        if lost:
            assert payload.startswith(b"[") and not payload.endswith(b"]")
            return []
        return json.loads(payload)
    assert response.getheader("content-type")=="text/event-stream"
    return [json.loads(l[6:]) for l in payload.splitlines() if l.startswith(b"data: ")]


def verify(s):
    h={"x-goog-api-key":s.keys["test"]}
    other={"x-goog-api-key":s.issue(ttl_seconds=60)["test"]}
    def post(path,body,status=200,header=h):
        return call(s.data,path,header,"POST",body,status)
    gen=models+"generateContent"
    stream=models+"streamGenerateContent"
    multi=contents("multi")|{"generationConfig":{"candidateCount":3,"temperature":0.2,"maxOutputTokens":20},
                            "systemInstruction":{"parts":[{"text":"fixture"}]}}
    r=post(gen.replace("demo-a","demo%2Da"),multi)
    assert [c["index"] for c in r["candidates"]]==[0,1,2]
    assert r["candidates"][2]["content"]["parts"][0]["text"]=="Hill"
    assert r["usageMetadata"]["totalTokenCount"]==14
    assert post(models+"countTokens",multi)["totalTokens"]==10
    post(gen.replace("demo-a","demo%2Fa"),multi,400)
    post(gen,multi|{"generationConfig":{"candidateCount":9}},400)
    post(gen,multi|{"generationConfig":{"unknown":True}},400)
    post(gen,multi|{"generationConfig":{"candidateCount":5}},400)
    post(gen,{"contents":[{"role":"assistant","parts":[{"text":"Hello"}]}]},400)
    blocked=post(gen,contents("blocked"))
    assert "candidates" not in blocked and blocked["promptFeedback"]["blockReason"]=="SAFETY"
    assert post(gen,contents("empty"))["candidates"]==[{"index":0,"finishReason":"MAX_TOKENS"}]
    thought=post(gen,contents("summary"))["candidates"][0]["content"]["parts"][0]
    assert thought["thought"] and "thoughtSignature" in thought
    post(gen,contents("lookup"),400)
    tool=contents("lookup")|{"tools":[{"functionDeclarations":[{"name":"read_note","parameters":{"type":"object"}}]}]}
    action=post(gen,tool)["candidates"][0]["content"]["parts"][0]
    assert action["functionCall"]["args"]=={"id":12} and action["thoughtSignature"]
    tool["contents"]+=[{"role":"model","parts":[action]},
        {"role":"user","parts":[{"functionResponse":{"name":"read_note","response":{"result":"ok"}}}]}]
    post(gen,tool)
    for suffix in ["","?alt=sse"]:
        records=streamed(s,stream+suffix,multi)
        assert len({r["responseId"] for r in records})==1
        assert len(records[-1]["candidates"])==3
        first=[r["candidates"][0]["content"]["parts"][0]["text"] for r in records[:-1] if r["candidates"][0]["index"]==0]
        assert "".join(first)=="Snow 🌲"
        partial=streamed(s,stream+suffix,contents("cut"),True)
        assert all("finishReason" not in r["candidates"][0] for r in partial)
    post(stream.replace("v1beta","v1"),multi,400)
    memo=post(cache,contents("prefix")|{"model":"models/demo-a","ttl":"60s"})
    name=memo["name"]
    assert call(s.data,beta+name,h)==memo
    cached=multi|{"cachedContent":name}
    assert post(gen,cached)["usageMetadata"]["cachedContentTokenCount"]==4
    post(gen,cached,404,other)
    post(gen.replace("demo-a","demo-b"),cached,404)
    call(s.data,beta+name,h,"DELETE")
    post(gen,cached,404)
    data={"model":"demo-a","input":"summary","store":True}
    root=post(interact,data)
    assert [x["type"] for x in root["steps"]]==["thought","model_output"]
    assert root["steps"][0]["signature"]
    url=interact+"/"+root["id"]
    assert call(s.data,url,h)==root
    call(s.data,url,other,expected=404)
    child=data|{"input":[{"type":"text","text":"multi"}],"previous_interaction_id":root["id"],"store":False}
    result=post(interact,child)
    assert result["previous_interaction_id"]==root["id"]
    call(s.data,interact+"/"+result["id"],h,expected=404)
    post(interact,child,404,other)
    call(s.data,url,h,"DELETE")
    post(interact,child,404)
    reply=post(interact,data,504,h|{"x-mock-deadline-ms":"0"})
    assert reply["error"]["code"]=="deadline_exceeded"
    steps=streamed(s,interact,data|{"stream":True})
    assert [x["event_type"] for x in steps]==["interaction.created","step.start","step.stop","step.start",
        "step.delta","step.delta","step.stop","interaction.completed"]
    partial=streamed(s,interact,data|{"stream":True},True,{"x-mock-deadline-ms":"35"})
    assert not any(v["event_type"]=="interaction.completed" for v in partial)
    print("M09: versions, escaped ID, candidates, safety, cached prefix, interaction isolation and deadlines passed")


if __name__=="__main__":
    exe=str(Path(sys.argv[1]).resolve())
    with Server(exe,"--scenario",scenario) as s:
        verify(s)
        s.shutdown()
    with Server(exe,"--scenario",scenario,"--gemini-api","v1") as s:
        h={"x-goog-api-key":s.keys["test"]}
        call(s.data,beta+"models",h,expected=404)
        call(s.data,interact,h,"POST",{},404)
        call(s.data,"/gemini/v1/models",h)
        s.shutdown()
    with Server(exe,"--scenario",scenario,"--gemini-api","v1beta","--response-ttl","0") as s:
        h={"x-goog-api-key":s.keys["test"]}
        call(s.data,"/gemini/v1/models",h,expected=404)
        call(s.data,interact,h,"POST",{"model":"demo-a","input":"multi","store":True},400)
        call(s.data,interact,h,"POST",{"model":"demo-a","input":"multi"})
        call(s.data,models+"generateContent",h,"POST",contents("multi"))
        s.shutdown()
    with Server(exe,"--scenario",scenario,"--response-ttl","1") as s:
        h={"x-goog-api-key":s.keys["test"]}
        data={"model":"demo-a","input":"multi","store":True}
        old=call(s.data,interact,h,"POST",data)
        time.sleep(1.1)
        call(s.data,interact,h,"POST",data|{"previous_interaction_id":old["id"]},404)
        s.shutdown()
