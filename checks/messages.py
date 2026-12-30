"""Anthropic fixtures with independent event-order assertions."""
from pathlib import Path
from urllib.parse import urlsplit
import http.client
import json
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from server import Server, call

route="/anthropic/v1/messages"
version={"anthropic-version":"2026-10-21"}
tool={"name":"read_note","input_schema":{"type":"object"}}


def args(name):
    return {"model":"demo-a","system":[{"type":"text","text":"fixture"}],
            "messages":[{"role":"user","content":name}],"max_tokens":60,"tools":[tool]}


def events(server,headers,name):
    c=http.client.HTTPConnection("127.0.0.1",urlsplit(server.data).port,timeout=5)
    c.request("POST",route,json.dumps(args(name)|{"stream":True}),headers|{"Content-Type":"application/json"})
    stream=c.getresponse()
    assert stream.status==200 and stream.getheader("content-type")=="text/event-stream"
    records=[]
    lost=False
    try:
        payload=stream.read()
    except http.client.IncompleteRead as exc:
        payload=exc.partial
        lost=True
    finally:
        stream.close()
        c.close()
    assert lost==(name in ("partial","close"))
    for frame in payload.split(b"\n\n")[:-1]:
        line,encoded=frame.split(b"\n")
        assert line.startswith(b"event: ")
        value=json.loads(encoded.removeprefix(b"data: "))
        assert line[7:].strip().decode()==value["type"]
        records.append(value)
    return records


def verify(s):
    key={"x-api-key":s.keys["test"]}
    auth=key|version
    def send(body,status=200,headers=auth,path=route):
        return call(s.data,path,headers,"POST",body,status)
    for h in [key, key|{"anthropic-version":"invalid"},auth|{"anthropic-beta":"resumable-messages"}]:
        denied=send(args("mixed"),400,h)
        assert denied["type"]=="error" and denied["error"]["type"]=="invalid_request_error"
    send(args("mixed"),headers=s.test,path="/anthropic-gateway/v1/messages")
    send(args("mixed"),401,auth,path="/anthropic-gateway/v1/messages")
    send(args("mixed"),headers=key|{"anthropic-version":"2023-06-01"})
    send(args("mixed")|{"max_tokens":0},400)
    send(args("mixed")|{"max_tokens":2049},400)
    send(args("mixed")|{"tools":[]},400)
    assert send(args("mixed"),path=route+"/count_tokens")=={"input_tokens":17}
    assert send(args("pause"))["stop_reason"]=="pause_turn"
    assert send(args("decline"))["stop_reason"]=="refusal"
    assert send(args("overload"),529)["error"]["type"]=="overloaded_error"
    hosted=send(args("hosted")|{"tools":[{"type":"web_search_20250305","name":"web_search"}]})
    assert [v["type"] for v in hosted["content"]]==["text","server_tool_use","web_search_tool_result"]
    message=send(args("mixed"))
    assert message["usage"]=={"input_tokens":17,"output_tokens":3,"cache_read_input_tokens":4,"cache_creation_input_tokens":2}
    follow=args("mixed")
    follow["messages"]+=[{"role":"assistant","content":message["content"]},
                         {"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_read","content":"ok"},{"type":"text","text":"pause"}]}]
    assert send(follow)["stop_reason"]=="pause_turn"
    follow["messages"][-1]["content"][0]["tool_use_id"]="unrelated"
    send(follow,400)
    e=events(s,auth,"mixed")
    assert [r["type"] for r in e][:2]==["message_start","ping"]
    assert [r["type"] for r in e][-2:]==["message_delta","message_stop"]
    assert e[-2]["usage"]==message["usage"]
    assert e[-2]["delta"]["stop_reason"]=="tool_use"
    assert [r["index"] for r in e if r["type"]=="content_block_start"]==[0,1,2]
    assert [r["index"] for r in e if r["type"]=="content_block_stop"]==[0,1,2]
    deltas=[r["delta"] for r in e if r["type"]=="content_block_delta"]
    assert "".join(d.get("text","") for d in deltas)=="Local answer 🌲Next"
    assert json.loads("".join(d.get("partial_json","") for d in deltas))=={"id":12}
    assert events(s,auth,"partial")[-1]["delta"]["partial_json"]=="{"
    assert events(s,auth,"overload")[-1]["error"]["type"]=="overloaded_error"
    assert events(s,auth,"close")[-1]["type"]=="content_block_delta"
    assert events(s,auth,"future_event")[1]["type"]=="future_event"
    assert events(s,auth,"wrong_order")[0]["type"]=="content_block_stop"
    assert [r["index"] for r in events(s,auth,"duplicate_index") if r["type"]=="content_block_start"]==[0,0]
    # A single advance releases all remaining frames and the transport
    # failure together. The HTTP writer must drain the promised prefix.
    clock="/control/v1/clock"
    call(s.control,clock,s.owner,"POST",{"op":"pause","expected":0,"id":"pause"})
    with ThreadPoolExecutor(1) as pool:
        for i in range(3):
            result=pool.submit(events,s,auth,"partial")
            until=time.monotonic()+3
            while not call(s.control,clock,s.owner)["waiting"]:
                assert time.monotonic()<until
                time.sleep(.01)
            call(s.control,clock,s.owner,"POST",{"op":"advance","ms":5000,"expected":i+1,"id":"jump"+str(i)})
            prefix=result.result(timeout=6)
            assert prefix[-1]["delta"]=={"type":"input_json_delta","partial_json":"{"}
            assert all(r["type"]!="message_stop" for r in prefix)
    print("M08: versions, blocks, tool results, cache usage, pause, refusal and faults passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/messages.json").resolve())) as server:
        verify(server)
        server.shutdown()
