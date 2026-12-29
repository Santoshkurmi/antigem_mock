"""Only the fixture's author-supplied, visible blocks can be returned."""
import json
from pathlib import Path
import sys
import time

from server import Server, call
from responses import stream, route
from messages import events, args, version, route as messages_route
from gemini import contents, models, interact


def verify(s):
    akey={"x-api-key":s.keys["test"]}|version
    gkey={"x-goog-api-key":s.keys["test"]}
    other={"x-api-key":s.issue(ttl_seconds=90)["test"]}|version
    def am(name, status=200, key=akey,**params):
        return call(s.data,messages_route,key,"POST",args(name)|params,status)
    def echo(block,status,other_key=akey,index=0,model="demo-a"):
        items=([{"type":"text","text":"shift"}] if index else []) + [block]
        return am("again",status,other_key,model=model,messages=[
            {"role":"assistant","content":items},{"role":"user","content":"another"}])
    first=am("once")
    block=first["content"][0]
    assert block["type"]=="thinking" and block["signature"]
    assert first["usage"]["output_tokens_details"]["thinking_tokens"]==4
    echo(block,400,other)
    echo(block,400,index=1)
    echo(block,400,model="demo-b")
    echo(dict(block,signature=block["signature"]+"x"),400)
    echo(dict(block,thinking="changed"),400)
    echo(block,200)
    echo(block,400)
    for invalid in ["missing","stale","mismatch"]:
        echo(am(invalid)["content"][0],400)
    masked=am("masked")
    assert masked["content"][0]["type"]=="redacted_thinking" and "Synthetic" not in json.dumps(masked)
    echo(masked["content"][0],200)
    assert [b["type"] for b in am("interleave")["content"]]==["text","tool_use","thinking","text"]
    assert [b["type"] for b in am("only")["content"]]==["thinking"]
    assert am("summary",thinking={"type":"enabled","budget_tokens":2})["stop_reason"]=="max_tokens"
    assert [b["type"] for b in am("summary",thinking={"type":"disabled"})["content"]]==["text"]
    am("summary",400,model="demo-b")
    expired=am("expires")["content"][0]
    e=events(s,akey,"interleave")
    assert [d["delta"]["type"] for d in e if d["type"]=="content_block_delta" and d["index"]==2]==["thinking_delta","signature_delta"]
    def oa(name, status=200,**extra):
        return call(s.data,route,s.test,"POST",{"model":"demo-a","input":name}|extra,status)
    o=oa("summary",reasoning={"effort":"high","summary":"auto"})
    assert o["output"][0]["type"]=="reasoning" and o["output"][1]["type"]=="message"
    assert o["usage"]["output_tokens_details"]["reasoning_tokens"]==4
    assert oa("empty")["output"][0]["summary"][0]["text"]==""
    assert oa("omit")["output"][0]["type"]=="message"
    assert oa("masked")["output"][0]["summary"]==[]
    short=oa("summary",max_output_tokens=2)
    assert short["status"]=="incomplete" and short["usage"]["output_tokens"]==2
    call(s.data,"/openai/v1/chat/completions",s.test,"POST",{"model":"demo-a","messages":[{"role":"user","content":"summary"}]},400)
    oa("summary",400,reasoning={"effort":"invented"})
    follow=[o["output"][0],{"role":"user","content":"again"}]
    call(s.data,route,s.test,"POST",{"model":"demo-a","input":follow})
    call(s.data,"/openresponses/v1/responses",s.test,"POST",{"model":"demo-a","input":follow},400)
    t=stream(s,route,{"model":"demo-a","input":"summary"})
    assert "response.reasoning_summary_text.delta" in [v["type"] for v in t]
    assert t[-2]["output_index"]==1
    b=stream(s,route,{"model":"demo-a","input":"broken"})
    assert b[-1]["type"]=="response.reasoning_summary_text.delta"
    path=models+"generateContent"
    g=call(s.data,path,gkey,"POST",contents("summary"))
    thought=g["candidates"][0]["content"]["parts"][0]
    assert thought["thought"] and thought["thoughtSignature"]
    body={"contents":[{"role":"model","parts":[thought]},*contents("next")["contents"]]}
    call(s.data,path,gkey,"POST",body)
    echo({"type":"thinking","signature":thought["thoughtSignature"],"thinking":thought["text"]},400)
    interaction=call(s.data,interact,gkey,"POST",{"model":"demo-a","input":"summary"})
    assert interaction["steps"][0]["type"]=="thought" and interaction["usage"]["total_thought_tokens"]==4
    assert "Synthetic" not in json.dumps(call(s.control,"/control/v1/requests",s.owner))
    assert block["signature"] not in json.dumps(call(s.control,"/control/v1/requests",s.owner))
    time.sleep(1.05)
    echo(expired,400)
    return block


if __name__=="__main__":
    exe=str(Path(sys.argv[1]).resolve())
    path=str(Path("examples/reasoning.json").resolve())
    with Server(exe,"--scenario",path) as s:
        block=verify(s)
        s.shutdown()
    with Server(exe,"--scenario",path) as peer:
        headers={"x-api-key":peer.keys["test"]}|version
        body=args("again")
        body["messages"].insert(0,{"role":"assistant","content":[block]})
        call(peer.data,messages_route,headers,"POST",body,400)
        peer.shutdown()
    print("M11: summary, redaction, interrupted block, interleaving, budget and scoped echo checks passed")
