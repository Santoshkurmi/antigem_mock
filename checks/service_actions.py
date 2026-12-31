"""S10 and independent loopback peers. No real command runs in this test."""
from copy import deepcopy
import hashlib
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from threading import Event,Thread
import time
from server import Server,call
from services import project,manage
from service_data import start_project
from service_client import wait
from service_collections import start,wait as complete

exe=str(Path(sys.argv[1]).resolve())
ctl="/control/v1/service-actions"
api="/services/v1/inventory/_actions/"
image=json.loads(Path("examples/service-actions.json").read_bytes())["actions"][0]
payload={"image":"sample.png"}
output={"width":240,"height":160}


def scope(s,**opts):
    return dict(dict(service="inventory",tenant="default",actor="default",run="main",key_id=s.keys["id"]),**opts)


def op(s,action,code=200,**fields):
    if action not in ("status","result","disable"):
        fields.setdefault("expected",1)
    return call(s.control,ctl,s.owner,"POST",dict(action="action_"+action,**fields),code)


def req(name="thumbnail",id="first",mode="fixture",data=payload,**opts):
    return dict(id=id,name=name,mode=mode,input=data,**opts)


def wire(s,r,status=200,headers=None):
    value=dict(r)
    return call(s.data,api+value.pop("name"),{**s.test,**(headers or {})},"POST",value,status)


def review(s,r,via="operator",code=200,**opts):
    return op(s,"review",code,request=r,scope=scope(s,**opts),via=via)


def decide(s,plan,code=200,approve=True):
    return op(s,"decide",code,receipt=plan["receipt"],reviewed=plan["review"],approve=approve)


def grant(s,r,via="operator",**opts):
    pending=review(s,r,via,**opts)
    assert pending["approval_required"]
    decide(s,pending)
    return pending


def begin(s,r,code=200):
    return op(s,"invoke",code,request=r,scope=scope(s))


def result(s,started):
    return wait(lambda:op(s,"result",receipt=started["receipt"]),lambda v:v["state"] not in ("pending","waiting"))


def private(path,document):
    path.write_text(json.dumps(document))
    path.chmod(0o600)
    return path


def fixture(s):
    first=wire(s,req())
    assert first["result"]==output and first["effect"]=="none"
    assert call(s.data,"/services/v1/inventory/resize",{**s.test,"Idempotency-Key":"small"},"POST",payload)==output
    call(s.data,"/services/v1/inventory/resize",s.test,"POST",payload,400)
    assert wire(s,req())==first
    assert wire(s,req(data={"image":"changed.png"}),409)["error"]["code"]=="action_stale"
    replay=req(id="copy",mode="replay",source=first["receipt"])
    assert wire(s,replay)["result"]==output
    wire(s,dict(replay,id="changed",input={"image":"changed.png"}),409)
    wire(s,dict(replay,id="forked"),409,{"X-Mock-Run":"elsewhere"})
    wire(s,dict(replay,id="bad",source="0"*64),409)
    wire(s,req(id="hybrid",mode="hybrid"),400)
    assert wire(s,req(id="simulate",mode="hybrid",branch="fixture"))["result"]==output
    wire(s,req(id="escalate",mode="hybrid",branch="live"),403)
    wire(s,req(id="private",data={"image":"PRIVATE_MARKER"}),403)
    assert call(s.data,api+"thumbnail/first",s.test)["receipt"]==first["receipt"]
    other=s.issue(scopes=["service"],label="other",ttl_seconds=60)
    call(s.data,api+"thumbnail/first",{"Authorization":"Bearer "+other["test"]},expected=409)
    call(s.control,ctl,s.test,"POST",dict(action="action_status"),401)
    # A collection makes the same request over the normal data route.
    body=req(id="from_case")
    body.pop("name")
    step=dict(id="thumbnail",status=200,request=dict(method="POST",url="/_actions/thumbnail",body=dict(kind="json",value=body)),
              checks=[dict(select=dict(source="json",field="result.width"),equals=240)])
    c=dict(schema="antigem.collection/v1",id="images",service="inventory",environments=dict(local={}),start="thumbnail",steps=[step])
    assert complete(s,start(s,c))["passed"]
    broken=deepcopy(c)
    broken["steps"][0]["checks"][0]["equals"]=241
    assert not complete(s,start(s,broken))["passed"]
    return replay


def manual(s):
    profile=dict(image,id="review",adapter=dict(kind="manual"),timeout_ms=4000)
    op(s,"define",profile=profile)
    op(s,"define",409,profile=profile)
    op(s,"define",403,profile=dict(image,id="escape",adapter=dict(kind="http",port=8000,path="/fake")))
    answer=wire(s,req("review","manual","manual"),202)
    op(s,"answer",400,receipt=answer["receipt"],value=dict(width=1))
    op(s,"answer",receipt=answer["receipt"],value=dict(output,internal=5))
    assert result(s,answer)["result"]==output
    op(s,"answer",409,receipt=answer["receipt"],value=output)
    stop=begin(s,req("review","stop","manual"))
    op(s,"cancel",receipt=stop["receipt"])
    assert result(s,stop)["state"]=="cancelled"


class Peer(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_POST(self):
        value=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.server.seen.append((self.path,value,self.headers))
        code=200
        reply=dict(output,omitted="only-in-worker")
        session=None
        if self.path=="/loss":
            self.server.got.set()
            self.server.done.wait(5)
        elif self.path=="/mcp":
            method=value["method"]
            assert value["jsonrpc"]=="2.0"
            if method=="initialize":
                session="isolated-session"
                reply=dict(jsonrpc="2.0",id=1,result=dict(protocolVersion="2025-11-25",capabilities=dict(tools={}),
                     serverInfo=dict(name="thumbnail",version="1")))
            else:
                assert self.headers["Mcp-Session-Id"]=="isolated-session" and self.headers["Mcp-Protocol-Version"]=="2025-11-25"
                if method=="notifications/initialized":
                    code=202
                    reply=None
                else:
                    assert method=="tools/call" and value["params"]==dict(name="dimensions",arguments=payload)
                    reply=dict(jsonrpc="2.0",id=2,result=dict(content=[],structuredContent=reply))
        elif self.path=="/hop":
            code=307
        else:
            assert value==payload and len(self.headers["Idempotency-Key"])==64
        raw=json.dumps(reply).encode() if reply else b""
        self.send_response(code)
        if session:
            self.send_header("Mcp-Session-Id",session)
        if code==307:
            self.send_header("Location","/other")
        self.send_header("Content-Type","application/json")
        self.send_header("Content-Length",str(len(raw)))
        self.end_headers()
        try:
            self.wfile.write(raw)
        except (ConnectionResetError,BrokenPipeError):
            pass


def adapters(s,peer,file):
    assert not peer.seen
    # Reissuing a delegate under the same name cannot inherit its approval.
    def permission(command,code=200,**args):
        return call(s.control,"/control/v1/service-operators",s.owner,"POST",dict(command=command,name="agent",**args),code)
    def issue(revision):
        return permission("grant",expected=revision,ttl_seconds=20,calls=12,scopes=["draft","state"],review=False)["grants"][0]["generation"]
    generation=issue(0)
    args=dict(expected=1,scope=scope(s),request=req("address","delegated","live"))
    proposed=permission("invoke",generation=generation,operation=dict(action="action_review",via="operator",**args))
    decide(s,proposed)
    revision=permission("revoke",expected=generation)["revision"]
    second=issue(revision)
    permission("invoke",403,generation=second,operation=dict(action="action_invoke",**args))
    assert not op(s,"status")["approvals"] and not peer.seen
    r=req("address","read1","record")
    wire(s,r,403)
    first=grant(s,r,"service")
    decide(s,first,409)
    wire(s,dict(r,input=dict(image="changed.png")),403)
    wire(s,r,403,{"X-Mock-Actor":"another"})
    begin(s,r,403)
    assert not peer.seen
    answer=wire(s,r)
    assert answer["result"]==output and "omitted" not in str(answer)
    assert wire(s,r)==answer and len(peer.seen)==1
    assert wire(s,req("address","again","replay",source=answer["receipt"]))["result"]==output
    assert len(peer.seen)==1
    bad=req("redirect","unsafe","live")
    grant(s,bad)
    assert result(s,begin(s,bad))["state"]=="failed"
    assert [path for path,_,_ in peer.seen]==["/read","/hop"]
    mcp=req("tools","tool1","live")
    grant(s,mcp)
    assert result(s,begin(s,mcp))["result"]==output
    assert len(peer.seen)==5
    filecall=req("dimensions","data","live")
    grant(s,filecall)
    assert result(s,begin(s,filecall))["result"]==output
    changed=dict(filecall,id="changedfile")
    grant(s,changed)
    private(file,dict(width=200,height=180))
    assert result(s,begin(s,changed))["error"]=="action_denied"
    private(file,output)
    file.rename(file.with_suffix(".other"))
    file.symlink_to(file.with_suffix(".other"))
    linked=dict(filecall,id="symlink")
    grant(s,linked)
    assert result(s,begin(s,linked))["error"]=="action_denied"
    revoked=req("address","revoked","live")
    proposal=grant(s,revoked)
    op(s,"revoke",receipt=proposal["receipt"])
    begin(s,revoked,403)
    late=req("expires","late","live")
    proposal=review(s,late)
    time.sleep(.11)
    decide(s,proposal,409)
    begin(s,late,403)
    assert len(peer.seen)==5
    assert not any("authorization" in h or "cookie" in h for _,_,h in peer.seen)
    return answer


def run(root,peer):
    file=private(root/"dimensions.json",output)
    local=lambda name,path,**opts:dict(image,id=name,adapter=dict(kind="http",port=peer.server_port,path=path),**opts)
    config=dict(schema="antigem.actions/v1",actions=[
        dict(image,post_path="resize"),local("address","/read",retain=True),local("expires","/read",ttl_ms=60),local("redirect","/hop"),
        local("uncertain","/loss",effect="write",timeout_ms=5000),
        dict(image,id="tools",adapter=dict(kind="mcp",port=peer.server_port,path="/mcp",tool="dimensions")),
        dict(image,id="dimensions",adapter=dict(kind="file",path=str(file),sha256=hashlib.sha256(file.read_bytes()).hexdigest()))
    ])
    policy=private(root/"actions.json",config)
    launch=start_project(root,source=project)+["--service-actions",str(policy)]
    policy.chmod(0o644)
    refused=subprocess.run([exe,"serve",*launch],capture_output=True,timeout=5)
    assert refused.returncode and b"action_denied" in refused.stderr
    policy.chmod(0o600)
    with Server(exe,*launch) as s:
        assert len(op(s,"status")["profiles"])==7
        fixture(s)
        manual(s)
        recorded=adapters(s,peer,file)
        loss=req("uncertain","loss","live")
        proposal=grant(s,loss)
        started=begin(s,loss)
        assert started["state"]=="pending" and peer.got.wait(4)
        assert len(peer.seen)==6
        s.proc.kill()
        s.proc.wait(timeout=4)
        peer.done.set()
    with Server(exe,*launch) as s:
        assert op(s,"status")["approvals"]==[]
        assert result(s,started)["state"]=="unknown"
        assert begin(s,loss)["state"]=="unknown"
        decide(s,proposal,409)
        assert op(s,"reconcile",receipt=started["receipt"],outcome="confirmed")["state"]=="reconciled"
        op(s,"reconcile",409,receipt=started["receipt"],outcome="rejected")
        assert begin(s,loss)["observed"]=="confirmed"
        op(s,"disable")
        assert wire(s,req("address","afterRestart","replay",source=recorded["receipt"]))["result"]==output
        review(s,req("address","againLive","live"),code=403)
        assert len(peer.seen)==6
    db,=list((Path.home()/".antigem_mock").glob("services-actions-*.sqlite3"))
    with sqlite3.connect(f"file:{db}?mode=ro",uri=True) as connection:
        assert connection.execute("select count(*) from receipts").fetchone()[0]>=10
    assert not any(v in db.read_bytes() for v in (b"only-in-worker",b"sample.png",b"isolated-session",b"mock-test-",b"PRIVATE_MARKER"))


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as temp,ThreadingHTTPServer(("127.0.0.1",0),Peer) as peer:
        peer.seen=[]
        peer.got=Event()
        peer.done=Event()
        Thread(target=peer.serve_forever,daemon=True).start()
        try:
            run(Path(temp),peer)
        finally:
            peer.done.set()
            peer.shutdown()
    print("M55C: image fixture, manual result, collection, file pin, exact local HTTP and MCP grants, replay, unknown completion and restart passed")
