"""Independent Responses lifecycle reader. No native client utilities."""
from server import Server, call, bearer
from pathlib import Path
from urllib.parse import urlsplit
import http.client
import json
import sys
import time

route="/openai/v1/responses"
base={"model":"demo-a","input":"Hello"}
profile="/openresponses/v1/responses"
scenario=str(Path("examples/preview.yaml").resolve())


def stream(s, path, body, cancel=False):
    port=urlsplit(s.data).port
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=5)
    out=[]
    try:
        c.request("POST",path,json.dumps(dict(body,stream=True)),s.test|{"Content-Type":"application/json"})
        r=c.getresponse()
        assert r.status==200 and r.getheader("Content-Type")=="text/event-stream"
        try:
            while line:=r.readline():
                assert line.startswith(b"event: ")
                packet=r.readline()
                assert packet.startswith(b"data: ") and r.readline()==b"\n"
                v=json.loads(packet[6:])
                assert v["sequence_number"]==len(out)
                assert v["type"]==line[7:].strip().decode()
                out.append(v)
                if cancel:return out
        except http.client.IncompleteRead:
            assert body["input"]=="Interrupt"
        finally:
            r.close()
    finally:
        c.close()
    return out


def create(s,expected=200,**options):
    return call(s.data,route,s.test,"POST",base|options,expected)


def verify(s):
    root=create(s,store=True,instructions="ephemeral")
    item=root["output"][0]
    assert item["id"].startswith("msg_") and item["id"]!=root["id"]
    assert root["status"]=="completed" and item["content"][0]["text"]=="Hello, local client! 🌲"
    url=route+"/"+root["id"]
    assert call(s.data,url,s.test)==root
    other=bearer(s.issue(ttl_seconds=60)["test"])
    call(s.data,url,other,expected=404)
    call(s.data,url,other,"DELETE",expected=404)
    call(s.data,route,other,"POST",dict(base,previous_response_id=root["id"]),404)
    children=[]
    for text in ["first","second"]:
        content=[{"role":"user","content":[{"type":"input_text","text":text}]}]
        child=create(s,store=True,previous_response_id=root["id"],input=content)
        children.append(child["id"])
        assert child["instructions"] is None and child["previous_response_id"]==root["id"]
        history=call(s.data,route+"/"+child["id"]+"/input_items",s.test)["data"]
        assert len(history)==3 and history[1]==item and history[-1]["content"][0]["text"]==text
    assert children[0]!=children[1]
    deleted=call(s.data,url,s.test,"DELETE")
    assert deleted["object"]=="response.deleted" and deleted["deleted"]
    create(s,404,previous_response_id=root["id"])
    create(s,400,previous_response_id="malformed")
    for flag in [{},{"store":False}]:
        temp=create(s,**flag)
        call(s.data,route+"/"+temp["id"],s.test,expected=404)
    assert create(s,400,background=True)["error"]["code"]=="unsupported_operation"
    assert call(s.data,profile,s.test,"POST",base|{"local:debug":12})["object"]=="response"
    call(s.data,profile,s.test,"POST",dict(base,store=True),400)
    for path in [route,profile]:
        e=stream(s,path,dict(base,store=path==route))
        expected=["created","in_progress","output_item.added","content_part.added","output_text.delta",
                  "output_text.delta","output_text.done","content_part.done","output_item.done","completed"]
        assert [x["type"] for x in e]==["response."+k for k in expected]
        final=e[-1]["response"]
        assert e[0]["response"]["id"]==final["id"] and e[0]["response"]["output"]==[]
        assert e[-2]["item"]==final["output"][0] and e[-3]["part"]==e[-2]["item"]["content"][0]
        assert "".join(d["delta"] for d in e[4:6])==e[-3]["part"]["text"]
        assert all(x["item_id"]==e[-2]["item"]["id"] for x in e[3:-2])
        assert final["usage"]["total_tokens"]==7
        if path==route:assert call(s.data,path+"/"+final["id"],s.test)==final
    for text,outcome in [("Incomplete","incomplete"),("Fail","failed")]:
        r=stream(s,route,dict(base,input=text))[-1]
        assert r["type"]=="response."+outcome==("response."+r["response"]["status"])
        if outcome=="incomplete":assert r["response"]["output"][0]["status"]=="incomplete"
        else:assert r["response"]["error"]["code"]=="server_error"
    for cancel in [False,True]:
        log=stream(s,route,dict(base,store=True,input="Hello" if cancel else "Interrupt"),cancel)
        assert log[-1]["type"]==("response.created" if cancel else "response.output_text.delta")
        time.sleep(.25)
        call(s.data,route+"/"+log[0]["response"]["id"],s.test,expected=404)
    first=create(s,store=True,instructions="PRIVATE_MARKER")["id"]
    for _ in range(128):
        last=create(s,store=True)["id"]
    call(s.data,route+"/"+first,s.test,expected=404)
    call(s.data,route+"/"+last,s.test)
    assert "PRIVATE_MARKER" not in json.dumps(call(s.control,"/control/v1/requests",s.owner))
    print("M07: stateless, branching, denial, typed events, cancellation, incomplete and missing terminal passed")


if __name__=="__main__":
    exe=str(Path(sys.argv[1]).resolve())
    with Server(exe,"--scenario",scenario) as s:
        verify(s)
        s.shutdown()
    with Server(exe,"--scenario",scenario,"--response-ttl","1") as s:
        root=create(s,store=True)
        time.sleep(1.1)
        create(s,404,previous_response_id=root["id"])
        s.shutdown()
    with Server(exe,"--scenario",scenario,"--response-ttl","0") as s:
        create(s,400,store=True)
        assert create(s)["status"]=="completed"
        s.shutdown()
