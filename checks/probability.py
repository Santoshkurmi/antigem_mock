"""Independent deterministic choice campaign on loopback."""
import hashlib
import http.client
import contextlib
from urllib.parse import urlsplit
import json
from pathlib import Path
import sys
import time
from server import Server, call, bearer

def verify(s):
    def send(text="Hello",headers=None,route="simulate",status=200):
        path="/openai/v1/"+route
        body={"model":"demo-a","messages":[{"role":"user","content":text}]}
        return call(s.data,path,s.test|(headers or {}),"POST",body,status)

    def choose(actor,extra=None,op="simulate"):
        return send(headers={"x-mock-actor":actor}|(extra or {}),route=op)["decision"]["draw"]
    def expected(actor,i):
        namespace=["indexed-v1","suite",42,"first","response","request",["default","default",actor,None]]
        key=json.dumps(namespace,separators=(",",":")).encode()
        seed=hashlib.sha256(key+b"slot"+i.to_bytes(8,"little")+bytes(4)).digest()
        return int.from_bytes(seed[:8],"little")%100

    for i in range(12):
        for actor in (["left","right"] if i%2 else ["right","left"]):
            plan=choose(actor,op="explain")
            actual=choose(actor)
            assert actual==plan and actual["ordinal"]==i and actual["bucket"]==expected(actor,i)
            assert "never" not in actual["eligible"]
    # Discard a response after reservation. Its ordinal must still be consumed exactly once.
    target=urlsplit(s.data)
    with contextlib.closing(http.client.HTTPConnection(target.hostname,target.port,timeout=4)) as cut:
        cut.request("POST","/openai/v1/chat/completions",json.dumps({"model":"demo-a",
            "messages":[{"role":"user","content":"Hello"}],"stream":True}),
            s.test|{"Content-Type":"application/json","x-mock-actor":"cut","x-mock-force":"answer"})
        first=cut.getresponse()
        assert first.status==200 and first.read(1)
        first.close()
    assert choose("cut",op="explain")["ordinal"]==1
    assert choose("left",op="explain")["ordinal"]==12
    start=time.monotonic()
    refusal=send(headers={"x-mock-force":"refusal"},route="chat/completions")
    assert refusal["choices"][0]["message"]["refusal"]=="Fixture refused."
    assert time.monotonic()-start>=.004
    send(headers={"x-mock-force":"never"},status=409)
    send("Retry",{"x-mock-attempt":"1"},"chat/completions",429)
    assert send("Retry",{"x-mock-attempt":"2"},"chat/completions")["choices"][0]["message"]["content"]=="Recovered."
    send(headers={"x-mock-load":"12"},route="chat/completions",status=503)
    key=bearer(s.issue(ttl_seconds=60,label="agent")["test"])
    windows=[]
    for i in range(24):
        h={"x-mock-region":"east","x-mock-time-ms":str(i*30000)}
        draw=send("Region",h,"explain")["decision"]["draw"]
        second=send("Region",h|key|{"x-mock-time-ms":str(i*30000+29999)},"explain")["decision"]["draw"]
        assert draw["chosen"]==second["chosen"] and draw["counter"]==i
        windows.append(draw["chosen"])
    assert set(windows)=={"healthy","unavailable"}
    assert send("Region",{"x-mock-force":"healthy"},status=409)["decision"]["reason"]=="force_disabled"
    print("M17: independent actor draws, retries, forced refusal, load and 24 shared windows passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/probability.yaml").resolve())) as s:
        verify(s)
        s.shutdown()
