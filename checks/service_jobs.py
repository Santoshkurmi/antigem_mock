"""Check synthetic application timers separately from one granted delivery."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from copy import deepcopy
import base64
import hashlib
import http.client
import json
import sqlite3
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import sys
import tempfile
from threading import Event,Thread
import time
from urllib.parse import urlsplit
from accounts import control,advance
from server import Server,call,bearer
from services import inspect,manage
from service_data import start_project,request,order,info,admin
from service_targets import config,write,approve,op as target
from service_client import wait

exe=str(Path(sys.argv[1]).resolve())
project=json.loads(Path("examples/service-jobs.json").read_text())
path="/control/v1/service-jobs"


def operation(s,action,run="main",status=200,**args):
    return call(s.control,path,s.owner,"POST",dict(action="job_"+action,scope=dict(service="shop",tenant="default",run=run),**args),status)


def view(s,run="main"):
    return operation(s,"status",run)


def job(s,id,run="main"):
    return next(v for v in view(s,run)["jobs"] if v["id"]==id)


def command(s,action,run="main",code=200,**opts):
    return operation(s,"command",run,code,expected=inspect(s)["revision"],version=view(s,run)["version"],task=dict(op=action,**opts))


def delivery(s,scope,id,grant):
    args=dict(expected=inspect(s)["revision"],version=view(s,scope)["version"],id=id,grant=grant)
    plan=operation(s,"delivery",scope,**args)
    assert plan["effect"]=="write" and plan["preview"]["body"]["id"]==id
    args["reviewed"]=plan["review"]
    sent=operation(s,"delivery",scope,**args)
    operation(s,"delivery",scope,409,**args)
    return sent


def checkout(s,run,key="checkout"):
    with ThreadPoolExecutor() as pool:
        purchase=pool.submit(request,s,"orders","POST",order,201,{"X-Mock-Run":run,"Idempotency-Key":key})
        wait(lambda:manage(s,"flow_status"),lambda v:any(item["run"]==run for item in v["pending"]))
        advance(s,25)
        assert purchase.result(timeout=4)[0]["total_cents"]==1120


def timed(s):
    invalid=dict(expected=1,version=0,task=dict(op="enqueue",kind="test",id="bad",depends=["missing"]))
    operation(s,"command",status=400,**invalid)
    operation(s,"command",status=400,expected=1,version=0,
              task=dict(op="enqueue",kind="test",id="bad",timing=dict(repetitions=10000)))
    command(s,"enqueue",kind="invoice",id="first",timing=dict(delay_ms=50,duration_ms=10,attempts=2,fail_first=1,backoff_ms=100))
    operation(s,"command",status=409,**invalid)
    command(s,"enqueue",kind="notify",id="second",depends=["first"])
    assert job(s,"first")["state"]==job(s,"second")["state"]=="pending"
    stream=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=4)
    stream.request("GET","/services/v1/shop/_jobs/first/events",headers=s.test)
    res=stream.getresponse()
    assert res.status==200 and res.getheader("Content-Type")=="text/event-stream"
    def read():
        assert res.readline().startswith(b"id: ")
        assert res.readline()==b"event: progress\n"
        value=json.loads(res.readline()[6:])
        assert res.readline()==b"\n"
        return value
    assert read()["job"]["state"]=="pending"
    for delay,expected in [(50,"running"),(10,"retry_wait"),(100,"running"),(10,"complete")]:
        advance(s,delay)
        latest=read()
        assert latest["job"]["state"]==expected
    assert not res.read()
    stream.close()
    assert job(s,"first")["attempts"]==2 and job(s,"second")["effects"]==1
    command(s,"compensate",id="second")
    assert job(s,"second")["effects"]==0
    command(s,"compensate",id="second",code=409)
    row=call(s.data,"/services/v1/shop/_jobs/first?after="+str(latest["cursor"]),s.test)
    assert row["records"]==[] and row["job"]["terminal"]
    command(s,"enqueue",kind="retry",id="mistake",timing=dict(attempts=1,fail_first=1))
    assert job(s,"mistake")["state"]=="dead_letter"
    command(s,"retry",id="mistake")
    assert job(s,"mistake")["state"]=="complete" and job(s,"mistake")["attempts"]==2
    command(s,"enqueue",kind="periodic",id="calendar",timing=dict(every_ms=100,repetitions=5,delay_ms=100))
    advance(s,301)
    initial=job(s,"calendar")
    assert initial["completed"]==1 and initial["skipped"]==2
    advance(s,99)
    assert job(s,"calendar")["completed"]==2
    advance(s,100)
    assert job(s,"calendar")["state"]=="complete" and job(s,"calendar")["effects"]==3
    command(s,"enqueue",kind="delayed",id="stop",timing=dict(duration_ms=1000))
    assert job(s,"stop")["state"]=="running"
    command(s,"cancel",id="stop")
    assert job(s,"stop")["state"]=="cancelled"
    command(s,"enqueue",kind="late",id="late",timing=dict(delay_ms=50,deadline_ms=100))
    advance(s,110)
    assert job(s,"late")["reason"]=="deadline_missed"


def incoming(s):
    account=s.issue(label="callback",scopes=["service"],ttl_seconds=90)
    key=bearer(account["test"])
    def receive(seq,status=200,key=key,**opts):
        body=dict(id="payment"+str(seq),sequence=seq,data=dict(order="o1",status="paid"))
        body.update(opts)
        return call(s.data,"/services/v1/shop/_callbacks/payment",key,"POST",body,status)
    receive(1,403,key=s.test)
    receive(1,422,data={"status":1})
    receive(18,413)
    assert receive(2)["applied"]==0
    assert receive(2)["duplicate"]
    assert receive(1)["released"]==[["payment1",1],["payment2",2]]
    receive(2,409,data=dict(order="o1",status="other"))
    receive(1,409,id="changed")
    assert view(s)["incoming"]["payment"]==dict(applied=2,pending=0)
    assert sum(v["kind"]=="inbound" for v in view(s)["jobs"])==2
    call(s.control,"/control/v1/keys/"+str(account["id"]),s.owner,"DELETE")
    receive(3,401)


def attach(s):
    raw=Path("fixtures/media/chart-16x12.png").read_bytes()
    address="/services/v1/shop/_jobs/attach/products/p1/photo"
    heads={**s.test,"X-Mock-Run":"photo","Content-Type":"image/png"}
    call(s.data,address,heads,"POST",b"broken",422)
    assert view(s,"photo")["jobs"]==[] and info(s,"photo")["assets"]==0
    queued=call(s.data,address,heads,"POST",raw,202)
    duplicate=call(s.data,address,heads,"POST",raw)
    assert queued["id"]==duplicate["id"] and duplicate["duplicate"]
    assert len(view(s,"photo")["jobs"])==1 and job(s,queued["id"],"photo")["state"]=="pending"
    assert info(s,"photo")["assets"]==1
    task=dict(op="attach",name="chart",table="products",row="p1",mime="image/png",
              sha256=hashlib.sha256(raw).hexdigest(),base64=base64.b64encode(raw).decode())
    proposal=dict(expected=1,request=dict(service="shop",tenant="default",run="uploads",version=info(s,"uploads")["version"],task=task))
    before=manage(s,"data_maintain",**proposal)
    assert not view(s,"uploads")["jobs"]
    manage(s,"data_maintain",reviewed=before["review"],**proposal)
    item=view(s,"uploads")["jobs"][0]
    assert item["kind"]=="thumbnail" and item["state"]=="pending"
    advance(s,80)
    assert job(s,item["id"],"uploads")["state"]=="running"
    advance(s,100)
    assert job(s,item["id"],"uploads")["state"]=="complete"


class Sink(BaseHTTPRequestHandler):
    def log_message(self,*_):
        pass
    def do_POST(self):
        body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert self.path=="/receive" and self.headers["Idempotency-Key"]==body["id"]
        self.server.seen.append(body)
        if self.server.mode=="delayed_ack":
            self.server.reached.set()
            assert self.server.release.wait(4)
        if self.server.mode=="hold":
            self.server.reached.set()
            self.connection.settimeout(7)
            try:
                self.connection.recv(1)
            except ConnectionError:
                pass
            self.server.ended.set()
            return
        decline=self.server.mode=="decline"
        response=json.dumps({"not_accepted" if decline else "ack":body["id"]}).encode()
        self.send_response(503 if decline else 200)
        self.send_header("Content-Type","application/json")
        self.send_header("Content-Length",str(len(response)))
        self.end_headers()
        self.wfile.write(response)


def queue(s,run,ttl=60000):
    command(s,"subscribe",run,id="billing",target="sink",event="order_created",ttl_ms=ttl)
    checkout(s,run)
    tasks=view(s,run)["jobs"]
    assert {v["kind"] for v in tasks}=={"invoice","callback"}
    hook=next(v for v in tasks if v["delivery"])
    assert hook["state"]=="ready" and hook["delivery"]["event"]=="order_created"
    return hook["id"]


def background(s):
    # An independent reader waits for the automatic tick, without using an API poll.
    command(s,"enqueue","background_probe",id="autonomous",kind="cron",timing=dict(delay_ms=50))
    advance(s,60)
    def read():
        for path in (Path.home()/".antigem_mock").glob("services-*.sqlite3"):
            sql=sqlite3.connect("file:"+str(path)+"?mode=ro",uri=True)
            try:
                row=sql.execute("SELECT payload FROM datasets WHERE run='background_probe' AND snapshot=''").fetchone()
                if row:
                    return json.loads(row[0])["scheduler"]["items"]["autonomous"]["state"]
            finally:
                sql.close()
    assert wait(read,lambda v:v=="complete")=="complete"


def hooks(root,sink):
    args=start_project(root,"jobs",project)
    policy=root/"profiles.json"
    write(policy,[config("sink",sink.server_port,paths=["/receive"],effect="write",methods=["POST"])])
    args+=["--client-targets",str(policy)]
    with Server(exe,*args) as s:
        control(s,"pause")
        timed(s);incoming(s);attach(s);background(s)
        changed=deepcopy(project)
        changed["services"][0]["scheduler"]["events"]["order_created"]["timing"]["backoff_ms"]=300
        proposed=manage(s,"preview",expected=1,project=changed)
        manage(s,"activate",409,project=changed,expected=1,reviewed=proposed["review"])
        assert inspect(s)["revision"]==1 and job(s,"first")["state"]=="complete"
        grant=approve(s,"sink")
        expired=queue(s,"expired",50)
        advance(s,30)
        assert job(s,expired,"expired")["reason"]=="subscription_expired"
        command(s,"retry","expired",409,id=expired)
        saved=queue(s,"success")
        assert not sink.seen
        original=operation(s,"replay","success",id=saved)
        assert original["payload"]["data"]["total_cents"]==1120
        assert not original["sent"]
        operation(s,"delivery","success",409,expected=1,version=view(s,"success")["version"],grant=999,id=saved)
        sink.mode="decline"
        delivery(s,"success",saved,grant)
        wait(lambda:job(s,saved,"success"),lambda j:j["state"]=="retry_wait")
        assert len(sink.seen)==1
        advance(s,1000)
        assert job(s,saved,"success")["state"]=="ready"
        assert len(sink.seen)==1
        sink.mode="ack"
        delivery(s,"success",saved,grant)
        done=wait(lambda:job(s,saved,"success"),lambda j:j["state"]=="complete")
        assert done["attempts"]==2 and done["effects"]==1
        assert sink.seen[0]==sink.seen[1]
        assert len(view(s,"success")["jobs"])==2
        request(s,"orders","POST",order,201,{"X-Mock-Run":"success","Idempotency-Key":"checkout"})
        assert len(view(s,"success")["jobs"])==2 and len(sink.seen)==2
        sink.mode="delayed_ack"
        late=queue(s,"lateack",100)
        delivery(s,"lateack",late,grant)
        assert sink.reached.wait(2)
        advance(s,101)
        sink.release.set()
        stalled=wait(lambda:job(s,late,"lateack"),lambda v:v["state"]=="quarantine")
        assert stalled["effects"]==0
        sink.reached.clear()
        sink.mode="hold"
        blocked=queue(s,"cancel")
        delivery(s,"cancel",blocked,grant)
        assert sink.reached.wait(3)
        command(s,"cancel","cancel",id=blocked)
        assert sink.ended.wait(2)
        assert job(s,blocked,"cancel")["state"]=="quarantine"
        sink.reached.clear();sink.ended.clear()
        gap=queue(s,"gap")
        admin(s,"snapshot",run="gap",snapshot="before")
        delivery(s,"gap",gap,grant)
        assert sink.reached.wait(2)
        assert job(s,gap,"gap")["state"]=="delivering"
        s.proc.kill()
        s.proc.wait(timeout=4)
        assert sink.ended.wait(2)
    with Server(exe,*args) as s:
        assert job(s,gap,"gap")["state"]=="quarantine"
        assert len(sink.seen)==5
        command(s,"retry","gap",409,id=gap)
        command(s,"reconcile","gap",id=gap,outcome="acknowledged")
        assert job(s,gap,"gap")["effects"]==1
        assert operation(s,"replay","gap",id=gap)["payload"]==sink.seen[-1]
        admin(s,"fork",run="gap",snapshot="before",target="copy")
        copy=view(s,"copy")
        assert copy["drained"] and job(s,gap,"copy")["state"]=="quarantine"
        command(s,"drain","gap")
        assert view(s,"gap")["drained"]
        command(s,"enqueue","gap",409,id="new",kind="sample")
        assert len(sink.seen)==5
        assert not target(s,"status")["tickets"]
        assert view(s)["incoming"]["payment"]["applied"]==2
        assert info(s,"gap")["counts"]["orders"]==1


if __name__=="__main__":
    with ThreadingHTTPServer(("127.0.0.1",0),Sink) as sink,tempfile.TemporaryDirectory() as root:
        sink.seen=[];sink.mode="ack";sink.release=Event();sink.reached=Event();sink.ended=Event()
        server=Thread(target=sink.serve_forever,daemon=True)
        server.start()
        try:
            hooks(Path(root),sink)
        finally:
            sink.shutdown();server.join()
    print("M55A: schedules, deadline, SSE, retry, upload, checkout, duplicate order, expiry, callback gap, cancellation and restored quarantine passed")
