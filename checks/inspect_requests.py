"""Exercise redacted views and malformed input through the actual listeners."""
import json
from pathlib import Path
import socket
import sys
from server import Server, call, raw


def check(s):
    path = "/openai/v1/inspect"
    ui = "/control/v1/requests"
    source = json.loads(Path("fixtures/inspect.json").read_text())
    expected = json.loads(Path("fixtures/inspect-expected.json").read_text())
    headers = s.test | {"Accept":"text/event-stream", "X-Note":"PRIVATE_MARKER",
                        "Content-Type":"application/json"}
    actual = call(s.data,path+"?policy=explore",headers,"POST",source)
    assert actual == expected
    denied = call(s.data,path,headers,"POST",source,400)
    assert denied["error"]["param"] == "/messages/2/content/1"
    safe = {"model":"demo-a","messages":[{"role":"user","content":s.keys["owner"]}],
            "metadata":{"credential":s.keys["test"]}}
    response = call(s.data,path,headers,"POST",safe)
    assert response["source"]["temperature"] == "default"
    safe["temperature"] = None
    response = call(s.data,path,headers,"POST",safe)
    assert response["source"]["temperature"] == "null"
    before = call(s.control,ui,s.owner)
    assert len(before["records"]) == 4 and before["records"][0]["accept"] == "sse"
    inspect = "/control/v1/inspect/synthetic"
    synthetic = call(s.control,inspect,s.owner,"POST",source)
    assert synthetic["fields"] == expected and synthetic["structure"][2][1] == {"type":"image"}
    call(s.control,inspect,s.test,"POST",safe,401)
    assert call(s.control,ui,s.owner) == before
    diff = call(s.control,ui+"/diff",s.owner,"POST",{"left":3,"right":4})
    assert set(diff["changed"]) == {"fields"}
    outcomes = [before,response,denied,synthetic,diff]
    for data in [b"\xff",b'{"x":1,"x":2}',b"{}",
                 {"model":"demo-a","messages":[{"role":"PRIVATE_MARKER","content":"s"}]},
                 {"model":"demo-a","messages":[{"role":"user","content":[{"type":"PRIVATE_MARKER"}]}]}]:
        outcomes.append(call(s.data,path,headers,"POST",data,400))
    broken = ("POST /openai/v1/inspect HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
              "Content-Type: application/json\r\nContent-Length: 100\r\n\r\nPRIVATE_MARKER")
    with raw(s,broken) as stream:
        stream.shutdown(socket.SHUT_WR)
        wire=stream.recv(4096)
        assert not wire or wire.startswith(b"HTTP/1.1 400")
        assert b"PRIVATE_MARKER" not in wire
    for _ in range(66):
        call(s.data,path,headers,"POST",safe)
    records=call(s.control,ui,s.owner)
    assert len(records["records"]) == 64 and records["evicted"] >= 11
    outcomes.append(records)
    call(s.control,ui+"/diff",s.owner,"POST",{"left":3,"right":4},404)
    for secret in ["PRIVATE_MARKER",s.keys["owner"],s.keys["test"]]:
        assert secret not in json.dumps(outcomes)
    print("M04: raw requests, normalized projection, invalid input, diff, redaction and eviction passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve())) as s:
        check(s)
        s.shutdown()
