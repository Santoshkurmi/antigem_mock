"""Independent clients for provider, stream, transport and harness faults."""
import hashlib
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import time
import tempfile
from urllib.parse import urlsplit

from chat import frames,chat_path
from server import Server,call,bearer
import sessions
import tools

exe=str(Path(sys.argv[1]).resolve())
ctl="/control/v1/faults"
hello={"model":"demo-a","messages":[{"role":"user","content":"Hello"}]}


def status(s):
    return call(s.control,ctl,s.owner)


def activate(s,kind=None,code=200,**options):
    current=status(s)["revision"]
    policy=None
    if kind:
        policy={"schema":"antigem.faults/v1","revision":current+1,"seed":10,
                "rules":[dict(id="inject",priority=1,kind=kind,**options)]}
    return call(s.control,ctl,s.owner,"POST",{"expected":current,"policy":policy},code)


def connect(s,body=hello,path=chat_path,extra=None,timeout=4):
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=timeout)
    auth={"x-goog-api-key":s.keys["test"]} if path.startswith("/gemini/") else s.test
    conn.request("POST",path,json.dumps(body),auth|{"Content-Type":"application/json"}|(extra or {}))
    return conn


def ask(s,status=200,**options):
    conn=connect(s,**options)
    try:
        response=conn.getresponse()
        assert response.status==status,(response.status,status)
        return response,json.loads(response.read())
    finally:conn.close()


def lost(s,**options):
    conn=connect(s,**options)
    try:
        conn.getresponse()
    except (http.client.RemoteDisconnected,ConnectionResetError):
        pass
    else:raise AssertionError("unexpected acknowledgment")
    finally:conn.close()


def api(s):
    initial=status(s)
    assert len(initial["catalog"]["faults"])==17
    assert initial["policy"]["revision"]==1
    call(s.control,ctl,s.test,expected=401)
    call(s.control,ctl,s.owner,"POST",{"expected":0,"policy":None},409)
    activate(s,"dns",400)
    assert initial==status(s)
    ids=[]
    for _ in range(2):
        r,v=ask(s,429)
        assert v["error"]["code"]=="rate_limit_exceeded" and r.getheader("retry-after-ms")=="75"
        ids.append(r.getheader("x-request-id"))
    assert len(set(ids))==2 and None not in ids
    assert ask(s)[1]["choices"][0]["message"]["content"]=="Hello, local client! 🌲"
    # Independently derive 30 percent selection, including the half-second recovery.
    account=bearer(s.issue(label="recovering",ttl_seconds=60)["test"])
    key=b'["campaign-v1",137,"zone","recovering","default","main"]'
    count=0
    resume=0
    for i in range(1,61):
        when=i*250
        rnd=int.from_bytes(hashlib.sha256(key+b"fault"+i.to_bytes(8,"little")+bytes(4)).digest()[:8],"little")%1000000
        inject=when>=resume and rnd<300000
        if inject:
            resume=when+500
            count+=1
        ask(s,503 if inject else 200,extra=account|{"x-mock-time-ms":str(when)})
    assert count==sum(r["decision"]["id"]=="zone" for r in status(s)["history"]) and 0<count<60
    ask(s,extra=account|{"x-mock-time-ms":"30000"})
    ask(s)
    for fault,code in [("auth",401),("invalid_input",400),("timeout",504),("overload",503)]:
        activate(s,fault)
        ask(s,code)
    r,v=ask(s,529,path="/anthropic/v1/messages",extra={"anthropic-version":"2026-10-21"})
    assert v["error"]["type"]=="overloaded_error" and r.getheader("request-id")==v["request_id"]
    r,v=ask(s,503,path="/gemini/v1beta/models/demo-a:generateContent")
    assert v["error"]["status"]=="UNAVAILABLE" and r.getheader("x-mock-fault-id")
    activate(s,"redirect")
    r,_=ask(s,303)
    assert r.getheader("location")=="/openai/v1/check"
    activate(s,"loss")
    lost(s)
    for kind in ["delay_headers","delay_body"]:
        activate(s,kind,delay_ms=150)
        conn=connect(s)
        start=time.monotonic()
        try:
            r=conn.getresponse()
            arrived=time.monotonic()-start
            r.read()
            elapsed=time.monotonic()-start
            assert elapsed>=.13
            if kind=="delay_body":assert arrived<.12
            else:assert arrived>=.13
        finally:conn.close()
    activate(s,"stream_error",after="text")
    records,complete,_=frames(s,"Hello")
    data=b"".join(records)
    assert not complete and b"Hello," in data and b'"error"' in data and b"[DONE]" not in data
    for path,payload,headers,marker in [
        ("/openai/v1/responses",{"model":"demo-a","input":"Hello","stream":True},{},b'"type":"error"'),
        ("/anthropic/v1/messages",dict(hello,stream=True,max_tokens=16),{"anthropic-version":"2026-10-21"},b"overloaded_error"),
        ("/gemini/v1beta/models/demo-a:streamGenerateContent?alt=sse",{"contents":[{"parts":[{"text":"Hello"}]}]}, {}, b"UNAVAILABLE")]:
        conn=connect(s,body=payload,path=path,extra=headers)
        try:
            resp=conn.getresponse()
            assert resp.status==200,(path,resp.status)
            try:resp.read()
            except http.client.IncompleteRead as e:
                assert marker in e.partial and b"Hello," in e.partial and b"response.completed" not in e.partial
            else:raise AssertionError("corrupted stream marked complete")
        finally:conn.close()
    activate(s)
    assert frames(s,"Hello")[1]
    assert not status(s)["policy"]


def commit_loss(s):
    data={"expected":0,"scenario":sessions.fixture(300)}
    call(s.control,"/control/v1/scenario",s.owner,"POST",data)
    activate(s,"post_success",state="new")
    headers={"x-mock-operation":"single","x-mock-run":"ack"}
    ask(s,400,extra={"x-mock-run":"ack"})
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending=pool.submit(lost,s,extra=headers)
        sessions.pending(s,"ack")
        race=ask(s,409,extra=headers)[1]
        assert race["error"]["code"]=="operation_indeterminate"
        pending.result(3)
    record=status(s)["operations"][0]
    assert record["disposition"]=="operation_committed"
    session=sessions.get(s,"ack")
    assert session["state"]=="started" and session["version"]==1
    activate(s)
    r,data=ask(s,409,extra=headers)
    assert r.getheader("x-mock-original-request-id")==record["request_id"]
    assert data["error"]["code"]=="operation_committed" and r.getheader("x-should-retry")=="false"
    assert ask(s,409,body=hello|{"temperature":0},extra=headers)[1]["error"]["code"]=="operation_conflict"
    assert sessions.get(s,"ack")==session
    # A different principal starts a separate session even under the same operation tag.
    key=bearer(s.issue(label="separate",ttl_seconds=30)["test"])
    assert ask(s,extra=headers|key)[1]["choices"][0]["message"]["content"]=="original"
    assert ask(s,extra=dict(headers,**{"x-mock-operation":"next"}))[1]["choices"][0]["message"]["content"]=="continue"


def slow_tools(s):
    # Fix the provider clock inside the argument wait. The independent
    # client's read deadline stays on wall time even if the host is preempted.
    clock="/control/v1/clock"
    call(s.control,clock,s.owner,"POST",{"id":"freeze","expected":0,"op":"pause"})
    activate(s,"stall_arguments",delay_ms=1500)
    body={"model":"demo-b","messages":[{"role":"user","content":"Notes"}],"tools":[tools.tool],"stream":True}
    conn=connect(s,body,timeout=.5)
    read=[]
    try:
        r=conn.getresponse()
        assert r.status==200
        first=r.readline()
        assert first.startswith(b"data: ")
        read.append(first)
        call(s.control,clock,s.owner,"POST",{"id":"begin","expected":1,"op":"advance","ms":120})
        try:
            while part:=r.readline():read.append(part)
        except TimeoutError:pass
        else:raise AssertionError("tool call did not stall")
        r.close()
    finally:conn.close()
    calls=[json.loads(line[6:])["choices"][0]["delta"]["tool_calls"][0] for line in read if b'"tool_calls"' in line]
    assert len(calls)==2 and all(c["function"]["arguments"]=="" for c in calls)
    time.sleep(.1)
    for _ in range(40):
        records=call(s.control,"/control/v1/requests",s.owner)["records"]
        if records[-1]["delivery"]=="canceled":break
        time.sleep(.03)
    assert records[-1]["delivery"]=="canceled",(records[-1]["delivery"],records[-1].get("frames"))
    call(s.control,clock,s.owner,"POST",{"id":"continue","expected":2,"op":"resume"})
    activate(s)
    result={"model":"demo-b","messages":[{"role":"tool","tool_call_id":c["id"],"content":"fake"} for c in calls]}
    ask(s,400,body=result)


def peers():
    missing=subprocess.run([exe,"fault-peer","dns"],capture_output=True,timeout=4)
    assert missing.returncode==2 and b"harness_capability_required" in missing.stderr
    for kind in ["dns","tls","reset","invalid_encoding","truncated"]:
        with subprocess.Popen([exe,"fault-peer",kind,"--capability","isolated-loopback"],stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
            try:
                info=json.loads(p.stdout.readline())
                assert info["once"] and info["host"]=="127.0.0.1"
                addr=(info["host"],info["port"])
                if kind=="dns":
                    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as udp:
                        udp.bind(("127.0.0.1",0))
                        assert udp.getsockname()[1]
                        udp.settimeout(3)
                        query=bytes.fromhex("abcd01000001000000000000046d6f636b07696e76616c69640000010001")
                        udp.sendto(query,addr)
                        response=udp.recv(512)
                        assert response[:2]==query[:2] and response[2]&128 and response[3]&15==3
                elif kind=="tls":
                    ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
                    with socket.create_connection(addr,timeout=3) as raw:
                        try:ctx.wrap_socket(raw,server_hostname="mock.invalid")
                        except ssl.SSLError as e:assert "HANDSHAKE_FAILURE" in e.reason
                        else:raise AssertionError("unexpected TLS success")
                else:
                    conn=http.client.HTTPConnection(*addr,timeout=3)
                    try:
                        conn.request("GET","/fixture")
                        data=conn.getresponse().read().decode("utf8")
                        raise AssertionError("unexpected success "+data[:3])
                    except ConnectionResetError:assert kind=="reset"
                    except UnicodeDecodeError:assert kind=="invalid_encoding"
                    except http.client.IncompleteRead as e:assert kind=="truncated" and e.partial==b'{"partial":'
                    finally:conn.close()
                out,err=p.communicate(timeout=4)
                assert p.returncode==0 and not out and not err
            finally:
                if p.poll() is None:p.kill()


def retention():
    with tempfile.TemporaryDirectory() as work:
        broken=Path(work)/'forbidden.json'
        broken.write_text(json.dumps({"schema":"antigem.faults/v1","revision":1,"rules":[{"id":"test","priority":1,"kind":"invalid_encoding"}]}))
        stop=subprocess.run([exe,"serve","--credentials",str(Path(work)/"file.txt"),"--faults",str(broken)],timeout=4,capture_output=True)
        assert stop.returncode==2 and b"harness_capability_required" in stop.stderr and not stop.stdout
        assert len(list(Path(work).iterdir()))==1
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        activate(s,"throttle",attempt=2,first=2,every=2,limit=70)
        for i in range(1,141):
            ask(s,429 if i%2==0 else 200,extra={"x-mock-attempt":"2"})
        for i in range(120):
            ask(s,200)
        assert len(status(s)["history"])==70
        activate(s,"invalid_input")
        for i in range(130):ask(s,400,body={"secret_marker":"SYNTHETIC_PRIVATE_TEXT"})
        records=status(s)["history"]
        assert len(records)==128 and "SYNTHETIC_PRIVATE_TEXT" not in str(records)
        assert records[0]["decision"]["ordinal"]==3
        activate(s)
        ask(s)
        s.shutdown()


if __name__=="__main__":
    peers()
    retention()
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve()),"--faults",str(Path("examples/faults.yaml").resolve())) as s:
        api(s)
        s.shutdown()
    with Server(exe) as s:
        commit_loss(s)
        s.shutdown()
    with Server(exe,"--scenario",str(Path("examples/tools.yaml").resolve())) as s:
        slow_tools(s)
        s.shutdown()
    print("M19: provider errors, cooldown, seeded failures, raw peers, stream interruption, lost acknowledgment and canceled tools passed")
