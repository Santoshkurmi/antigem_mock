"""Race real manual-queue clients and compare approved and delivered records."""
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from server import Server,call,bearer
from faults import connect,hello,chat_path
from tools import tool

exe=str(Path(sys.argv[1]).resolve())
control="/control/v1/manual"


class Desk:
    def __init__(self,server):
        self.server=server
        self.id=0
        self.operator="left"
        self.token=""
        self.version=1

    def current(self):
        return call(self.server.control,control,self.server.owner)

    def post(self,body,status=200):
        return call(self.server.control,control,self.server.owner,"POST",body,status)

    def mode(self,mode="manual",wait=4500,lease=2500,**kwargs):
        return self.post({"action":"configure","expected":self.current()["revision"],
                       "settings":{"mode":mode,"wait_ms":wait,"lease_ms":lease,**kwargs}})

    def latest(self,where=lambda jobs:jobs):
        end=time.monotonic()+2
        while time.monotonic()<end:
            now=self.current()
            if where(now["queue"]):return now
            time.sleep(.01)
        raise AssertionError("manual queue timeout")

    def wait_for(self):
        job=self.latest()["queue"][-1]
        self.id=job["id"]
        self.version=job["version"]
        self.token=""
        return job

    def actor(self,act,status=200,**kw):
        out=self.post(dict(action=act,id=self.id,token=self.token,expected=self.version,operator=self.operator,**kw),status)
        if status==200:
            self.version=out["job"]["version"]
            self.token=out.get("token","")
        return out

    def claim(self):
        self.wait_for()
        return self.actor("claim")["context"]

    def ended(self,outcome):
        items=[e for e in self.latest(lambda q:all(j["id"]!=self.id for j in q))["history"] if e["id"]==self.id]
        assert len(items)==1 and items[0]["disposition"]==outcome,(outcome,items)
        assert not self.token or self.token not in json.dumps(self.current())
        self.actor("hold",404)
        return items[0]


def receive(c,status=200):
    try:
        r=c.getresponse()
        assert r.status==status,(status,r.status)
        return r.read()
    finally:c.close()


def race(d,s):
    job=d.wait_for()
    def attempt(label):
        c=http.client.HTTPConnection("127.0.0.1",int(s.control.rsplit(":",1)[1]),timeout=3)
        try:
            c.request("POST",control,json.dumps(dict(action="claim",id=job["id"],expected=job["version"],operator=label)),s.owner|{"Content-Type":"application/json"})
            response=c.getresponse()
            return label,response.status,json.loads(response.read())
        finally:c.close()
    with ThreadPoolExecutor(max_workers=2) as pool:
        outcomes=list(pool.map(attempt,["left","right"]))
    assert sorted(r[1] for r in outcomes)==[200,409]
    label,_,result=next(row for row in outcomes if row[1]==200)
    assert "Hello" not in json.dumps(d.current())
    assert "local client" not in json.dumps(result["context"]) and result["context"]["text"] is None
    d.token=result["token"]
    d.version=result["job"]["version"]
    d.operator="left" if label=="right" else "right"
    d.actor("play",409)
    d.operator=label
    previous=d.token
    d.actor("hold")
    d.post(dict(action="play",id=d.id,expected=d.version,token=previous,operator=label),409)
    d.actor("release")
    d.actor("claim")


def delivery(s,d):
    d.mode()
    c=connect(s,body=hello|{"stream":True})
    race(d,s)
    d.actor("preview",400,draft={"parts":["mock-owner-DO_NOT_ECHO"]})
    preview=d.actor("preview",draft={"parts":["first","old"],"native":{"synthetic_rank":7},"usage":[7,4],"record":True})
    assert preview["editable"]
    data=preview["preview"]
    calls=sum("old" in item for item in data)
    assert calls==1
    d.actor("step")
    r=c.getresponse()
    assert r.status==200
    first=r.read(len(data[0].encode()))
    assert first==data[0].encode()
    d.actor("patch",400,index=0,text="rewritten")
    d.actor("pause")
    index=next(i for i,t in enumerate(data) if "old" in t)
    edited=d.actor("patch",index=index,text="after 🌲")["preview"]
    d.actor("play")
    wire=first+r.read()
    c.close()
    assert wire=="".join(edited).encode() and b"old" not in wire and b'"synthetic_rank":7' in wire
    end=d.ended("completed")
    assert end["sent"]==len(edited)
    saved=d.post({"action":"recording","id":d.id})
    assert saved["rule"] is None and "Hello" not in json.dumps(saved)
    with tempfile.TemporaryDirectory() as work:
        file=Path(work)/"record.json"
        target=Path(work)/"archive"
        file.write_text(json.dumps(saved["timeline"]))
        subprocess.run([exe,"timeline",file,"--save",target],check=True,capture_output=True,timeout=5)
        assert subprocess.check_output([exe,"trace",target,"--bytes"],timeout=5)==wire
    d.post({"action":"forget","id":d.id})
    d.post({"action":"recording","id":d.id},404)
    c=connect(s)
    d.claim()
    plain=d.actor("preview",draft={"json":{"ok":True},"record":True})["preview"]
    d.actor("play")
    actual=receive(c)
    assert actual==plain[0].encode() and json.loads(actual)["choices"][0]["message"]["content"]=='{"ok":true}'
    d.ended("completed")
    rules=d.post({"action":"recording","id":d.id})["rule"]
    assert rules["rules"][0]["when"]=={"field":"model","eq":"demo-a"}


def tools(s,d):
    body={"model":"demo-b","messages":[{"role":"user","content":"operation"}],"tools":[tool]}
    c=connect(s,body=body)
    info=d.claim()
    assert info["tools"]==[{"fields":{"id":"integer"},"name":"read_note"}]
    for proposal in [{"name":"unknown","arguments":{}},{"name":"read_note","arguments":{"id":"bad"}}]:
        d.actor("preview",400,draft={"calls":[proposal]})
    args={"calls":[{"name":"read_note","arguments":{"id":7}}]}
    preview=d.actor("preview",draft=args)["preview"]
    proposal=json.loads(preview[0])["choices"][0]["message"]["tool_calls"][0]
    feedback={"model":"demo-b","messages":[{"role":"tool","tool_call_id":proposal["id"],"content":"ok"}]}
    d.mode("automatic")
    call(s.data,chat_path,s.test,"POST",feedback,400)
    d.actor("play")
    assert receive(c)==preview[0].encode()
    d.ended("completed")
    call(s.data,chat_path,s.test,"POST",feedback)
    call(s.data,chat_path,s.test,"POST",feedback,409)
    d.mode()


def native(s,d):
    for path,body,headers in [
        ("/openai/v1/responses",{"model":"demo-a","input":"Hello","store":True,"stream":True},{}),
        ("/anthropic/v1/messages",dict(hello,max_tokens=128,stream=True),{"anthropic-version":"2026-10-21"}),
        ("/gemini/v1beta/models/demo-a:streamGenerateContent?alt=sse",{"contents":[{"parts":[{"text":"Hello"}]}]}, {})]:
        c=connect(s,body,path,headers)
        d.claim()
        preview=d.actor("preview",draft={"thinking":"Sample check","parts":["answer"],"usage":[3,4]})["preview"]
        assert any("Sample check" in x for x in preview)
        if path.endswith("responses"):
            parent=next(json.loads(line[6:])["response"]["id"] for frame in preview for line in frame.splitlines()
                  if line.startswith("data: ") and "response.created" in line)
            call(s.data,path+"/"+parent,s.test,expected=404)
        d.actor("play")
        assert receive(c)=="".join(preview).encode()
        d.ended("completed")
        if path.endswith("responses"):assert call(s.data,path+"/"+parent,s.test)["id"]==parent
    # No reply after the caller has refused a proposal.
    c=connect(s,body=hello|{"stream":True})
    d.claim()
    d.actor("preview",draft={"parts":["open","closed"],"pace_ms":1500})
    d.actor("play")
    r=c.getresponse()
    assert r.readline()
    d.actor("pause")
    d.actor("end")
    try:r.read()
    except http.client.IncompleteRead:pass
    else:raise AssertionError("ended stream not interrupted")
    c.close()
    d.ended("operator_ended")
    c=connect(s)
    d.claim()
    d.actor("preview",draft={"error_status":429})
    d.actor("play")
    assert json.loads(receive(c,429))["error"]["code"]=="manual_error"
    d.ended("rejected")


def lifecycle(s,d):
    c=connect(s,body=hello|{"metadata":{"case":"unapproved-nonsecret"}})
    d.claim()
    assert d.actor("preview",400,draft={"parts":["test"]})["error"]["code"]=="synthetic_consent_required"
    d.actor("decline")
    receive(c,403)
    d.ended("declined")
    call(s.control,"/control/v1/captures",s.owner,"POST",{"action":"start","seconds":60})
    c=connect(s,extra={"x-mock-synthetic":"true"})
    context=d.claim()
    assert context["text"]=="Hello" and "local client" in json.dumps(context["suggestion"])
    assert context["suggestion"]["winner"]=="hello"
    d.actor("accept")
    assert json.loads(receive(c))["choices"][0]["message"]["content"].startswith("Hello")
    d.ended("suggestion")
    c=connect(s)
    d.claim()
    d.actor("decline")
    receive(c,403)
    d.ended("declined")
    d.mode(wait=500,lease=100)
    c=connect(s)
    d.claim()
    time.sleep(.16)
    d.actor("hold",409)
    job=d.wait_for()
    assert not job["operator"]
    d.actor("claim")
    receive(c,504)
    d.ended("timed_out")
    d.mode(wait=1600,lease=220)
    c=connect(s,body=hello|{"stream":True})
    d.claim()
    d.actor("preview",draft={"parts":["start","end"]})
    d.actor("step")
    r=c.getresponse()
    assert r.readline()
    try:r.read()
    except http.client.IncompleteRead:pass
    else:raise AssertionError("abandoned stream auto-completed")
    c.close()
    d.ended("lease_expired")
    d.mode(wait=4000,lease=1800)
    c=connect(s)
    d.claim()
    c.close()
    d.ended("client_canceled")
    c=connect(s,body=hello|{"stream":True})
    d.claim()
    d.actor("preview",draft={"parts":["first","last"],"interrupt_after":2})
    d.actor("play")
    response=c.getresponse()
    try:response.read()
    except http.client.IncompleteRead as e:assert b"first" in e.partial and b"last" not in e.partial
    else:raise AssertionError("missing explicit fault")
    c.close()
    d.ended("interrupted")
    d.mode("automatic")
    assert receive(connect(s))


def example(s,d):
    d.mode()
    ready=dict(s.info, credentials=str(s.path))
    with subprocess.Popen([sys.executable,"-B","examples/client.py","--manual","--synthetic"],
          stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True) as child:
        child.stdin.write(json.dumps(ready)+"\n")
        child.stdin.flush()
        d.claim()
        d.actor("preview",draft={"parts":["manually ","approved"]})
        d.actor("play")
        out,err=child.communicate(timeout=4)
        assert not err and child.returncode==0 and out.endswith("manually approved\n")
        d.ended("completed")


def hybrid(s,d):
    d.mode("hybrid")
    assert receive(connect(s))
    c=connect(s,body={"model":"demo-a","messages":[{"role":"user","content":"unmatched"}]})
    assert d.claim()["suggestion"] is None
    d.actor("preview",draft={"parts":["operator"]})
    d.actor("play")
    assert b"operator" in receive(c)
    d.ended("completed")


def capacity(s):
    d=Desk(s)
    d.mode(wait=45000,lease=5000)
    sockets=[connect(s,timeout=10) for _ in range(16)]
    d.latest(lambda q:len(q)==16)
    receive(connect(s),429)
    for n in range(16):
        item=d.current()["queue"][0]
        d.id=item["id"];d.version=item["version"];d.operator="bench"
        d.actor("claim")
        d.actor("decline")
        d.ended("declined")
    for sock in sockets:receive(sock,403)
    c=connect(s);d.claim()
    rules={"schema":"antigem.rules/v1","id":"changed","revision":2,"on_miss":"demo","rules":[{"id":"all","priority":1,"catch_all":True,"actions":[{"text":"other"},{"finish":"stop"}]}]}
    call(s.control,"/control/v1/scenario",s.owner,"POST",dict(expected=1,scenario=rules))
    d.actor("accept")
    receive(c,409)
    d.ended("stale_suggestion")
    assert len(d.current()["history"])==17 and not d.current()["queue"]


if __name__=="__main__":
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        capacity(s)
        s.shutdown()
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        d=Desk(s)
        call(s.control,control,s.test,expected=401)
        delivery(s,d)
        tools(s,d)
        native(s,d)
        lifecycle(s,d)
        example(s,d)
        s.shutdown()
    with Server(exe,"--scenario",str(Path("examples/hello.json").resolve())) as s:
        hybrid(s,Desk(s))
        s.shutdown()
    print("M23: leases, racing claims, chunk edit, malformed call, exact replay, interruption, client loss and hybrid routing passed")
