"""Local replay tests with synthetic material and an independent HTTP client."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import resource
import subprocess
import sys
import tempfile
import time

import sessions
from chat import frames
from server import Server, call

exe=str(Path(sys.argv[1]).resolve())
recipe=Path("examples/timeline.json").resolve()


def run(*args,code=0,**opts):
    res=subprocess.run([exe,*args],capture_output=True,timeout=6,**opts)
    assert res.returncode==code,(args[0],res.returncode,res.stderr[:100])
    if code==2:
        assert not res.stdout
        return res.stderr
    return res.stdout


def archived(tmp):
    plan=json.loads(recipe.read_text())
    first=tmp/"a.trace"
    log=run("timeline",recipe,"--save",first)
    assert first.stat().st_mode&0o777==0o600
    assert b"index the project" not in log and b"fixture result" not in log
    events=json.loads(log)["events"]
    assert [x["id"] for x in events]==["slow_start","fast_start","fast_result","expires",
        "late","slow_result","approve","observed","interrupted","retry","done"]
    assert [x["at_ms"] for x in events]==[0,0,20,60,60,60,60,60,60,65,70]
    expected=b'{"answer":"lint","call_id":"f1"}{"answer":"index","call_id":"f2"}saved\nverified once\n'
    for _ in range(2):
        assert run("trace",first)==log
        assert run("trace",first,"--bytes")==expected
        assert json.loads(run("trace",first,"--against",recipe))["match"]
    before=first.read_bytes()
    bad=tmp/"broken.trace"
    assert b"trace_create" in run("timeline",recipe,"--save",first,code=2)
    for data in (before[:-1],before.replace(b"sav",b"sAv",1),before.replace(b"trace/v1",b"trace/v9")):
        bad.write_bytes(data)
        error=run("trace",bad,"--bytes",code=2)
        assert (b"trace_version" if b"trace/v9" in data else b"corrupt_trace") in error
        assert bad.read_bytes()==data
    # Force an actual short file write before the final seal.
    def cap():resource.setrlimit(resource.RLIMIT_FSIZE,(512,512))
    torn=tmp/"torn.trace"
    res=subprocess.run([exe,"timeline",recipe,"--save",torn],preexec_fn=cap,capture_output=True,timeout=5)
    assert res.returncode!=0 and 0<torn.stat().st_size<=512
    assert b"corrupt_trace" in run("trace",torn,"--bytes",code=2)
    other=tmp/"changed.json"
    def change():
        other.write_text(json.dumps(plan))
    p=plan["events"]
    p[0]["input"]["text"]="SYNTHETIC_PRIVATE_MARKER"
    change()
    diff=run("trace",first,"--against",other,"--semantic",code=1)
    assert b"PRIVATE" not in diff and json.loads(diff)["first"]=={"event":"slow_start","field":"input","index":0}
    assert b"checkpoint_conflict" in run("timeline",other,"--fork",first,"--at","observed",code=2)
    p[0]["input"]["text"]="index the project"
    p[0],p[1]=p[1],p[0]
    change()
    second=tmp/"b.trace"
    run("timeline",other,"--save",second)
    assert json.loads(run("compare",first,second,code=1))["first"]["field"]=="order"
    assert json.loads(run("compare",first,second,"--semantic"))["match"]
    p[0],p[1]=p[1],p[0]
    plan["profile_revision"]=2
    change()
    assert json.loads(run("trace",first,"--against",other,code=1))["first"]["field"]=="configuration"
    plan["profile_revision"]=1
    p[-1]["bytes"]="alternate ending"
    change()
    branch=tmp/"branch.trace"
    run("timeline",other,"--fork",first,"--at","observed","--save",branch)
    assert run("trace",branch,"--bytes")==expected.replace(b"verified once\n",b"alternate ending")
    del plan["artifacts"]["report"]
    change()
    assert b"missing_artifact" in run("timeline",other,code=2)
    assert first.read_bytes()==before


def observed(tmp):
    with Server(exe,"--scenario",sessions.lost) as s:
        read,edit,partial,completed,done,world,writes=sessions.synthetic(s,True)
        s.shutdown()
    # Only the known synthetic, approved fields below enter a private archive.
    plan={"schema":"antigem.timeline/v1","id":"confirmation","profile":"chat",
        "scenario_revision":1,"profile_revision":1,"step_limit":6,"seed":42,
        "artifacts":{"status":{"revision":2,"data":world["src/status.txt"]}},
        "events":[{"id":"read","actor":"client","kind":"output","rule":"inspect","output":read},
          {"id":"edit","actor":"client","kind":"output","rule":"propose","output":edit},
          {"id":"approve","actor":"client","kind":"manual","intervention":"approved"},
          {"id":"changed","actor":"client","kind":"effect","state_revision":done["version"],
           "artifact":"status","input":{"reply_to":edit["id"]}},
          {"id":"broken","actor":"client","kind":"fault","fault":"disconnect","rule":"interrupt",
           "bytes":partial.decode()+"UNSENT","committed":len(partial)},
          {"id":"answer","actor":"client","kind":"output","rule":"resume","output":completed}]}
    path=tmp/"recorded.json"
    path.write_text(json.dumps(plan))
    file=tmp/"reviewed.trace"
    run("timeline",path,"--save",file)
    canonical=lambda v:json.dumps(v,sort_keys=True,separators=(",",":"),ensure_ascii=False).encode()
    expected=canonical(read)+canonical(edit)+partial+canonical(completed)
    assert run("trace",file,"--bytes")==run("trace",file,"--bytes")==expected
    assert writes==1 and world=={"src/status.txt":"ready\n"} and not (tmp/"src").exists()


def live(s,tmp):
    path="/control/v1/clock"
    status=lambda:call(s.control,path,s.owner)
    def op(cmd,expected=200,**opts):
        rev=status()["revision"]
        return call(s.control,path,s.owner,"POST",dict(id="ctrl_"+str(rev),expected=rev,op=cmd,**opts),expected)
    def wait(n):
        until=time.monotonic()+3
        while time.monotonic()<until:
            result=status()
            if result["waiting"]==n:return result
            time.sleep(.005)
        raise AssertionError("wait registration timeout")
    call(s.control,path,s.test,expected=401)
    assert status()["revision"]==0
    op("advance",409,ms=9)
    start=op("pause")
    replay={"id":"ctrl_0","expected":0,"op":"pause"}
    assert call(s.control,path,s.owner,"POST",replay)==start
    call(s.control,path,s.owner,"POST",dict(replay,op="resume"),409)
    call(s.control,path,s.owner,"POST",dict(replay,id="stale"),409)
    op("step",409)
    op("until",400,ms=2**60)
    rules=[]
    for label,ms in [("slow",4000),("fast",1300),("stream",1)]:
        actions=[{"text":label},{"finish":"stop"}]
        rule={"id":label,"priority":1,"when":{"field":"last_user.text","eq":label}}
        if label=="stream":
            rule.update(wire={"schedule":{"headers_ms":ms,"interval_ms":0,"first_text_ms":1500}},actions=actions)
        else:
            rule.update(sequence=[actions],selection={"mode":"fixed","labels":[label],"delay_ms":[ms,ms]})
        rules.append(rule)
    call(s.control,"/control/v1/scenario",s.owner,"POST",{"expected":0,"scenario":{
        "schema":"antigem.rules/v1","id":"race","revision":1,"on_miss":"fail","rules":rules}})
    def send(label):
        return call(s.data,sessions.route,s.test,"POST",{"model":"demo-a",
                    "messages":[{"role":"user","content":label}]})["choices"][0]["message"]["content"]
    with ThreadPoolExecutor(max_workers=3) as work:
        slow=work.submit(send,"slow")
        wait(1)
        fast=work.submit(send,"fast")
        pending=wait(2)
        assert pending["next_ms"]==start["now_ms"]+1300 and pending["last_ms"]==start["now_ms"]+4000
        op("advance",ms=1299)
        assert not fast.done() and not slow.done()
        op("step")
        assert fast.result(2)=="fast" and not slow.done()
        op("idle")
        assert slow.result(2)=="slow"
        stream=work.submit(frames,s,"stream",False)
        first=wait(1)
        op("until",ms=first["next_ms"])
        wait(1)
        assert not stream.done()
        op("advance",ms=2200)
        chunks,complete,_=stream.result(2)
        assert complete and b"stream" in b"".join(chunks)
    seen=call(s.control,"/control/v1/requests",s.owner)["records"]
    draw=next(v["decision"]["draw"] for v in seen if v["decision"]["winner"]=="fast")
    assert draw["delay_ms"]==1300 and draw["chosen"]=="fast"
    sample={"schema":"antigem.timeline/v1","id":"draw","profile":"chat","scenario_revision":1,
            "profile_revision":1,"step_limit":1,"seed":draw["seed"],
            "events":[{"id":"fast","actor":"main","kind":"completion","draw":draw,"rule":"fast",
                       "at_ms":draw["delay_ms"],"bytes":fast.result()}]}
    src=tmp/"fast.json"
    out=tmp/"fast.trace"
    src.write_text(json.dumps(sample))
    run("timeline",src,"--save",out)
    assert run("trace",out,"--bytes")==b"fast"
    assert not op("resume")["paused"]
    assert wait(0)["revision"]>0



def independent_schedules():
    rng=random.Random(2613)
    with tempfile.TemporaryDirectory() as directory:
        p=Path(directory)/"plan.json"
        for case in range(80):
            queue={}
            prev={}
            events=[]
            ids=[]
            kinds=["deadline","expiry","completion","timer","retry"]
            for i in range(42):
                who=f"w{rng.randint(1,8)}"
                kind=rng.choice(kinds)
                deps=rng.sample(ids,k=rng.randint(0,min(2,len(ids))))
                event={"id":f"e{i}","actor":who,"kind":kind,"depends":deps,
                    "at_ms":rng.randint(0,20),"after_ms":rng.randint(0,5)}
                queue[event["id"]]=(i,set(deps+[prev[who]] if who in prev else deps),event)
                prev[who]=event["id"]
                ids.append(event["id"])
                events.append(event)
            plan={"schema":"antigem.timeline/v1","id":"fuzz","profile":"chat",
                "profile_revision":1,"scenario_revision":1,"seed":case,"step_limit":42,"events":events}
            done={}
            while queue:
                due,_,_,idx=min((max(event["at_ms"],max((done[d] for d in deps),default=0)+event["after_ms"]),
                    {"expiry":0,"deadline":1}.get(event["kind"],2),i,eid) for eid,(i,deps,event) in queue.items() if deps<=done.keys())
                del queue[idx]
                done[idx]=due
            p.write_text(json.dumps(plan))
            actual=json.loads(subprocess.check_output([exe,"timeline",str(p)],timeout=3))
            assert list(done.items())==[(e["id"],e["at_ms"]) for e in actual["events"]]
    print("Independent oracle matched 80 schedules of 42 events, seed 2613.")


independent_schedules()
with tempfile.TemporaryDirectory() as directory:
    folder=Path(directory)
    archived(folder)
    observed(folder)
with Server(exe) as service:
    with tempfile.TemporaryDirectory() as tmp:
        live(service,Path(tmp))
    service.shutdown()
print("M18: two-client virtual clock, tied deadline, torn archive, causal comparison and lost confirmation replay passed")
