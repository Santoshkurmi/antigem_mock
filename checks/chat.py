"""Independent HTTP/1.1 peer. Decode the chunks ourselves to check abrupt EOF."""
import json
from pathlib import Path
import sys
import time
from server import Server, call, bearer, raw

chat_path = "/openai/v1/chat/completions"
sample = json.loads(Path("fixtures/hello-request.json").read_text())


def opened(s, text, usage=True):
    data={"model":"demo-a","messages":[{"role":"user","content":text}],"stream":True}
    if usage:
        data["stream_options"]={"include_usage":True}
    body=json.dumps(data)
    req=(f"POST {chat_path} HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
         f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n{body}")
    return raw(s,req)


def frames(s,text,usage=True):
    start=time.monotonic()
    with opened(s,text,usage) as sock, sock.makefile("rb") as r:
        assert r.readline().startswith(b"HTTP/1.1 200")
        headers=b"".join(iter(r.readline,b"\r\n")).lower()
        assert b"transfer-encoding: chunked" in headers and b"text/event-stream" in headers
        chunks=[]
        while True:
            header=r.readline()
            if not header:
                return chunks, False, time.monotonic()-start
            n=int(header,16)
            if n==0:
                assert r.readline()==b"\r\n"
                return chunks, True, time.monotonic()-start
            chunks.append(r.read(n))
            assert r.read(2)==b"\r\n"


def check(s):
    assert call(s.data,"/openai/v1/models",s.test)["data"]
    res=call(s.data,chat_path,s.test,"POST",sample)
    assert res["object"]=="chat.completion" and res["model"]=="demo-a"
    assert res["choices"]==[{"index":0,"message":{"role":"assistant","content":"Hello, local client! 🌲"},"finish_reason":"stop"}]
    assert res["usage"]=={"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}
    chunks,done,elapsed=frames(s,"Hello")
    assert done and 0.075<=elapsed<5
    assert any(chunk.endswith(b"\xf0") for chunk in chunks)
    events=b"".join(chunks).decode().split("\n\n")
    assert events[-2:]==["data: [DONE]",""]
    records=[json.loads(evt.removeprefix("data: ")) for evt in events[:-2]]
    assert len(records)==5 and len({r["id"] for r in records})==1 and records[0]["id"]!=res["id"]
    assert all(r["model"]=="demo-a" and r["object"]=="chat.completion.chunk" for r in records)
    assert records[-1]["choices"]==[] and records[-1]["usage"]==res["usage"]
    choices=[r["choices"][0] for r in records[:-1]]
    assert all(c["index"]==0 for c in choices)
    assert choices[0]["delta"]["role"]=="assistant"
    assert [c["finish_reason"] for c in choices]==[None,None,None,"stop"]
    assert "".join(c["delta"].get("content","") for c in choices)=="Hello, local client! 🌲"
    bad=call(s.data,chat_path,bearer("bad"),"POST",sample,401)
    assert bad["error"]["type"]=="authentication_error"
    assert call(s.data,chat_path,s.test,"POST",dict(sample,model="nope"),404)["error"]["code"]=="model_not_found"
    assert call(s.data,chat_path,s.test,"POST",dict(sample,messages=[]),400)["error"]["param"]=="/messages"
    call(s.data,chat_path,s.test,"POST",dict(sample,tools=[{"type":"function","function":{"name":"read_file"}}]),400)
    fragments,finished,_=frames(s,"Interrupt")
    assert not finished and b"Partial answer" in b"".join(fragments)
    assert b"[DONE]" not in b"".join(fragments)
    again,finished,_=frames(s,"Hello",False)
    assert finished and b"[DONE]" in b"".join(again) and b'"usage"' not in b"".join(again)
    with opened(s,"Hello") as client:
        assert b"200 OK" in client.recv(4096)
    for _ in range(50):
        logs=call(s.control,"/control/v1/requests",s.owner)["records"]
        if logs[-1]["delivery"]=="canceled":
            break
        time.sleep(0.02)
    assert logs[-1]["delivery"]=="canceled"
    assert "interrupted" in {l["delivery"] for l in logs}
    assert logs[1]["frames"]==6
    assert "Hello," not in json.dumps(logs)
    print("M06: JSON, chunked SSE, split UTF-8, usage, denial, interruption, reconnect and cancel passed")


if __name__=="__main__":
    exe=str(Path(sys.argv[1]).resolve())
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        check(s)
        s.shutdown()
    with Server(exe,"--scenario",str(Path("examples/hello.json").resolve()),"--no-stream") as s:
        call(s.data,chat_path,s.test,"POST",dict(sample,stream=True),400)
        call(s.data,chat_path,s.test,"POST",sample)
        s.shutdown()
