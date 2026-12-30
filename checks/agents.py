"""Protocol peers built on stdlib HTTP and stdio. No shared server codec."""
from pathlib import Path
from urllib.parse import urlsplit
from server import Server, call, bearer
import http.client
import json
import subprocess
import selectors
import sys

exe = str(Path(sys.argv[1]).resolve())
ctl = "/control/v1/agents"
card = "/.well-known/agent-card.json"
managed = "/managed/v1/sessions"
peers = ["a2a", "ag_ui", "managed"]
fixed = "export const sum = (a,b) => a+b;\n"


def rpc(i, method, **params):
    return dict(jsonrpc="2.0", id=i, method=method, params=params)


def message(i, text="repair", **refs):
    return {"message":dict(kind="message",messageId=i,role="user",parts=[dict(kind="text",text=text)],**refs)}


def stream(s, path, data=None, cursor=0, stop=None):
    u = urlsplit(s.data)
    assert u.hostname == "127.0.0.1"
    conn = http.client.HTTPConnection(u.hostname, u.port, timeout=5)
    headers = s.test | {"Accept":"text/event-stream","Content-Type":"application/json","Last-Event-ID":str(cursor)}
    try:
        conn.request("POST" if data else "GET",path,json.dumps(data) if data else None, headers)
        r = conn.getresponse()
        assert r.status == 200 and r.getheader("Content-Type") == "text/event-stream"
        assert r.getheader("Cache-Control") == "no-store"
        rows = []
        while line := r.readline():
            assert line == f"id: {cursor+len(rows)+1}\n".encode()
            payload = r.readline()
            assert payload.startswith(b"data: ") and r.readline() == b"\n"
            rows.append(json.loads(payload[6:]))
            if len(rows) == stop:
                break
        return rows
    finally:
        conn.close()


def wire(s):
    def owner():
        return call(s.control, ctl, s.owner)
    def configure(names,expected,status=200):
        return call(s.control,ctl,s.owner,"POST",dict(action="configure",enabled=names,expected=expected),status)
    def send(method,params,key=None):
        response = call(s.data,"/a2a",key or s.test,"POST",rpc(17,method,**params))
        assert response["id"] == 17 and response["jsonrpc"] == "2.0"
        return response
    call(s.data,card,s.test,expected=404)
    call(s.control,ctl,s.test,expected=401)
    configure(["acp"],0,400)
    configure(peers,0)
    configure([],0,409)
    other = bearer(s.issue(ttl_seconds=300,scopes=["agents"])["test"])
    call(s.data,card,bearer(s.issue(ttl_seconds=50,scopes=["generate"])["test"]),expected=403)
    desc = call(s.data,card,other)
    assert desc["url"] == s.data+"/a2a" and desc["protocolVersion"] == "0.3.0"
    assert desc["skills"][0]["id"] == "repair" and not desc["capabilities"]["pushNotifications"]
    assert send("tasks/pushNotificationConfig/set",{"url":"https://invalid.example"})["error"]["code"] == -32003
    assert send("unknown",{})["error"]["code"] == -32601
    nontext=message("data")
    nontext["message"]["parts"]=[{"kind":"data","data":{}}]
    assert send("message/send",nontext)["error"]["code"] == -32005
    assert send("message/send",message("bad","SECRET_SENTINEL"))["error"]["code"] == -32602
    assert not owner()["traces"]
    call(s.data,"/a2a",s.test | {"Content-Type":"application/json"},"POST",b'{"id":1,"id":2}',400)
    initial = rpc(1,"message/stream",**message("first"))
    partial = stream(s,"/a2a",initial,stop=2)
    task = partial[0]["result"]
    assert task["status"]["state"] == "submitted" and partial[1]["result"]["status"]["state"] == "working"
    assert not partial[1]["result"]["final"]
    tid = task["id"]
    refs = dict(contextId=task["contextId"],taskId=tid)
    key = dict(id=tid)
    ask = stream(s,"/a2a",rpc(2,"tasks/resubscribe",**key),cursor=2)
    assert len(ask)==1 and ask[0]["result"]["status"]["state"]=="input-required"
    assert ask[0]["result"]["final"] and "artifacts" not in send("tasks/get",key)["result"]
    assert send("tasks/get",key,other)["error"]["code"] == -32001
    assert send("message/send",message("first"))["result"]["id"] == tid
    assert send("message/send",message("first","approve",**refs))["error"]["code"] == -32010
    wrong = refs | {"contextId":"wrong"}
    assert send("message/send",message("second","approve",**wrong))["error"]["code"] == -32010
    ui = "/ag-ui/runs/"+tid
    events = stream(s,ui)
    assert [e["type"] for e in events]==["RUN_STARTED","STEP_STARTED","TOOL_CALL_START","TOOL_CALL_ARGS","TOOL_CALL_END","CUSTOM"]
    assert events[5]["value"] == task["metadata"]
    call(s.data,ui,other,expected=404)
    call(s.data,ui,s.test,"POST",{},404)
    call(s.data,ui,s.test|{"Last-Event-ID":"88"},expected=400)
    answer = message("second","approve",**refs)
    stream(s,"/a2a",rpc(3,"message/stream",**answer),stop=1)
    restored = stream(s,"/a2a",rpc(4,"tasks/resubscribe",**key),cursor=3)
    assert [v["result"]["kind"] for v in restored]==["artifact-update","status-update"]
    item = restored[0]["result"]["artifact"]
    assert item["parts"]==[{"kind":"text","text":fixed}]
    assert restored[-1]["result"]["status"]["state"] == "completed"
    assert send("message/send",answer)["result"]["artifacts"] == [item]
    assert send("tasks/cancel",key)["error"]["code"] == -32002
    tail = stream(s,ui,cursor=len(events))
    assert [x["type"] for x in tail]==["TOOL_CALL_RESULT","STEP_FINISHED","RUN_FINISHED"]
    assert tail[0]["toolCallId"] == item["artifactId"] and tail[-1]["runId"] == tid
    # Simulate push by copying events to an isolated in-process inbox.
    inbox = {(tid,index):row["result"] for index,row in enumerate(restored,4)}
    assert inbox[(tid,4)]["artifact"] == item
    c = send("message/send",message("stop"))["result"]["id"]
    assert send("tasks/cancel",{"id":c})["result"]["status"]["state"] == "canceled"
    assert stream(s,"/ag-ui/runs/"+c)[-1]["type"]=="RUN_ERROR"
    # Separate session, even when a client reuses an A2A message ID.
    def host(path,body,status=200):
        return call(s.data,managed+path,s.test,"POST",body,status)
    body = dict(request_id="first",agent="reviewer",input="repair")
    host("",body|{"agent":"remote"},404)
    m = host("",body)
    assert host("",body)==m and m["session_id"] != tid
    mid = "/"+m["session_id"]
    assert m["state"]=="input-required" and m["output"] is None
    assert send("tasks/get",{"id":m["session_id"]})["error"]["code"]==-32001
    call(s.data,managed+"/"+tid,s.test,expected=404)
    call(s.data,managed+mid,other,expected=404)
    approval = dict(request_id="decide",tool=m["links"]["tool"],decision="decline")
    host(mid+"/input",approval|{"tool":"other"},409)
    assert host(mid+"/input",approval)["state"]=="rejected"
    assert stream(s,managed+mid+"/events",cursor=3)[0]["state"]=="rejected"
    host(mid+"/interrupt",{},409)
    canceled=host("",body|{"request_id":"interrupt"})
    assert host("/"+canceled["session_id"]+"/interrupt",{})["state"]=="canceled"
    good=host("",body|{"request_id":"approved"})
    assert host("/"+good["session_id"]+"/input",dict(request_id="ok",tool=good["links"]["tool"],decision="approve"))["output"]==fixed
    trace = owner()["traces"]
    assert len(trace)==5 and "SECRET_SENTINEL" not in json.dumps(trace)
    assert configure(["ag_ui","managed"],1)["traces"]==trace
    call(s.data,card,s.test,expected=404)
    assert stream(s,ui)==events+tail
    configure(peers,2)
    assert owner()["traces"]==trace
    clock="/control/v1/clock"
    call(s.control,clock,s.owner,"POST",dict(op="pause",id="pause",expected=0))
    call(s.control,clock,s.owner,"POST",dict(op="advance",ms=60001,id="expire",expected=1))
    assert send("tasks/get",key)["error"]["code"]==-32001
    assert not call(s.control,ctl,s.owner,"POST",dict(action="purge_expired",expected=3))["traces"]
    try:
        assert restored[0]["result"]["kind"]=="status-update"
    except AssertionError:
        pass
    else:
        raise AssertionError("wrong event order accepted")


def acp():
    def agent(rows,status=0):
        raw=b"".join(json.dumps(x).encode()+b"\n" for x in rows)
        p=subprocess.run([exe,"acp","agent"],input=raw,capture_output=True,timeout=6)
        assert p.returncode==status and b"SECRET_SENTINEL" not in p.stdout+p.stderr
        return [json.loads(x) for x in p.stdout.splitlines()]
    sid="context-acp-1"
    init=rpc(1,"initialize",protocolVersion=1,clientCapabilities={})
    new=rpc(2,"session/new",cwd="/fixture",mcpServers=[])
    prompt=rpc(3,"session/prompt",sessionId=sid,prompt=[{"type":"text","text":"repair"}])
    load=rpc(4,"session/load",sessionId=sid,cwd="/fixture",mcpServers=[])
    rows=[init,new,prompt]
    start=agent(rows,2)
    assert start[0]["result"]["protocolVersion"]==1 and start[1]["result"]["sessionId"]==sid
    assert start[2]["params"]["update"]["sessionUpdate"]=="agent_message_chunk"
    proposal=start[3]["params"]["update"]
    assert proposal["content"]==[dict(type="diff",path="/fixture/sum.ts",oldText="broken",newText=fixed)]
    assert start[4]["method"]=="session/request_permission"
    ticket=start[4]["id"]
    def decide(choice):
        return dict(jsonrpc="2.0",id=ticket,result=dict(outcome=dict(outcome="selected",optionId=choice)))
    rejected=agent(rows+[decide("deny"),load])
    assert rejected[5]["params"]["update"]["status"]=="failed"
    assert rejected[6]["result"]["stopReason"]=="end_turn"
    assert rejected[-2]["params"]["update"]["status"]=="failed"
    cancel={"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":sid}}
    aborted=agent(rows+[cancel,decide("allow"),load])
    assert aborted[6]["result"]["stopReason"]=="cancelled"
    assert aborted[-2]["params"]["update"]["status"]=="failed"
    assert agent([init,init])[1]["error"]["message"]=="conflicting_identity"
    assert agent([init,rpc(2,"terminal/create")])[1]["error"]["code"]==-32601
    assert agent([init,load])[1]["error"]["message"]=="stale_task"
    assert agent([rpc(1,"initialize",protocolVersion=9)])[0]["error"]["code"]==-32602
    assert agent([init,new,prompt,decide("allow"),load])[-2]["params"]["update"]["status"]=="completed"

    # Reattach another client to the same agent without inheriting an
    # approval. No state survives the peer itself exiting.
    session=agent(rows+[load,decide("allow")])
    assert session[5]["params"]["update"]["toolCallId"]==ticket
    assert session[6]["id"]==4 and session[-1]["id"]==3
    assert agent([init,load])[-1]["error"]["message"]=="stale_task"
    for choice in ["allow","deny"]:
        with subprocess.Popen([exe,"acp","client","--"+choice],stdin=subprocess.PIPE,stdout=subprocess.PIPE) as p:
            def read():
                with selectors.DefaultSelector() as watch:
                    watch.register(p.stdout,selectors.EVENT_READ)
                    assert watch.select(6), "client timeout"
                return json.loads(p.stdout.readline())
            def emit(data):
                p.stdin.write(json.dumps(data).encode()+b"\n")
                p.stdin.flush()
            assert read()==init
            emit(dict(jsonrpc="2.0",id=1,result={"protocolVersion":1,"agentCapabilities":{}}))
            assert read()==new
            emit(dict(jsonrpc="2.0",id=2,result={"sessionId":"demo"}))
            assert read()["params"]["sessionId"]=="demo"
            def update(data):
                emit(dict(jsonrpc="2.0",method="session/update",params=dict(sessionId="demo",update=data)))
            update(dict(sessionUpdate="tool_call",kind="edit",toolCallId="file",content=[
                dict(type="diff",path="/fixture/sum.ts",oldText="broken",newText=fixed)]))
            emit(rpc(9,"session/request_permission",sessionId="demo",toolCall={"toolCallId":"file"},
                     options=[{"optionId":"allow","kind":"allow_once"},{"optionId":"deny","kind":"reject_once"}]))
            assert read()["result"]["outcome"]=={"outcome":"selected","optionId":choice}
            update(dict(sessionUpdate="tool_call_update",toolCallId="file",status="completed" if choice=="allow" else "failed"))
            emit(dict(jsonrpc="2.0",id=3,result={"stopReason":"end_turn"}))
            assert p.wait(timeout=5)==0
    bad=subprocess.run([exe,"acp","client","--allow"],input=b'{"jsonrpc":"2.0","method":"fs/write_text_file","id":9}\n',capture_output=True,timeout=5)
    assert bad.returncode==2 and b"unsupported_method" in bad.stderr


with Server(exe) as service:
    wire(service)
acp()
print("M33: A2A replay, independent ACP peers, AG-UI links, isolated managed sessions and adapter disable passed")
