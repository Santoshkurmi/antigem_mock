"""Frozen service workload. Only process-owned, independently isolated peers."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import http.client
import json
import os
from pathlib import Path
import resource
import selectors
import sqlite3
import statistics
import subprocess
import sys
import tempfile
from threading import Thread,Event
from time import monotonic,process_time,sleep
from urllib.parse import urlsplit
from server import Server,bearer
from services import manage
from accounts import control,advance
from measure import environment,distribution,snapshot,peak,digest
from service_data import start_project,admin,info
from service_jobs import command,view
from service_client import wait
from service_collections import start,wait as complete
from service_sockets import Peer,send,action,row
from service_suites import source

EXE=str(Path(sys.argv[1]).resolve())
PASS=sys.argv[2]
MANIFEST=Path("checks/service-load.json")
PIN="3dd1432d0769ee86406b6689cdbed3058df1808fde0b7308aced7cd583346cac"
assert digest(MANIFEST)==PIN
CONFIG=json.loads(MANIFEST.read_bytes())
LIMIT=CONFIG["limits"]
W=CONFIG["workloads"]
SEED=CONFIG["seed"]
PRODUCTS="/services/v1/shop/api/products"
FILES="/services/v1/listings/"


def emit(**v):
    print(json.dumps(v,separators=(",",":"),sort_keys=True),flush=True)


def ms(start):
    return round((monotonic()-start)*1000,3)


def project():
    doc=source("service-jobs")
    seeds=doc["services"][0]["database"]["seeds"]
    seeds["north"]=seeds["default"]
    for name in ["service-uploads","service-sockets","services"]:
        doc["services"].extend(source(name)["services"])
    file=doc["services"][1]
    file["document"]["routes"].append(dict(id="raw",method="POST",path="/raw",auth="default",
        extract=dict(size="file.data.size",ref="file.data.id"),
        response=dict(status=201,framing="json",records=[dict(size={"$get":"size"},ref={"$get":"ref"})])))
    file["uploads"]["raw"]=dict(mode="raw",field="data",ttl_ms=30000)
    socket=doc["services"][2]["config"]
    socket.update(window=W["socket"]["window"],capacity=W["socket"]["capacity"])
    return doc


def wire(s,path,method="GET",status=200,data=None,run="load",key=None,headers=None,slow=False):
    target=urlsplit(s.data)
    assert target.hostname=="127.0.0.1"
    conn=http.client.HTTPConnection(target.hostname,target.port,timeout=6)
    head={**(key or s.test),"X-Mock-Run":run,"X-Mock-Measure":"1",**(headers or {})}
    if isinstance(data,dict):
        head["Content-Type"]="application/json"
        data=json.dumps(data)
    if isinstance(data,bytes):
        head["Content-Type"]="application/octet-stream"
    try:
        start=monotonic()
        conn.request(method,path,body=data,headers=head)
        r=conn.getresponse()
        first=ms(start)
        if slow:
            sleep(CONFIG["slow_reader_ms"]/1000)
        raw=r.read()
        elapsed=ms(start)
        assert r.status==status,(method,path.split("/")[-1],r.status,status,raw[:70])
        dispatch=int(r.getheader("x-service-dispatch-us"))
        assert dispatch*0.001<=first+0.2
        value=raw if r.getheader("Content-Disposition") else json.loads(raw)
        return value,elapsed,dispatch/1000
    finally:
        conn.close()


def crud(s,key,tenant,cycles):
    elapsed=[]
    app=[]
    started=monotonic()
    for n in range(cycles):
        i=f"row{n}"
        item=dict(id=i,name=tenant,sku=f"fixture{n}",stock=1,price=SEED+n)
        for method,path,status,body in [
          ("POST",PRODUCTS,201,item),("GET",PRODUCTS+"/"+i,200,None),
          ("PATCH",PRODUCTS+"/"+i,200,dict(price=n+1)),
          ("DELETE",PRODUCTS+"/"+i,200,None),("GET",PRODUCTS+"/"+i,404,None)]:
            data,client,server=wire(s,path,method,status,body,key=key)
            elapsed.append(client)
            app.append(server)
            if method in ("GET","PATCH","POST") and status!=404:
                assert data["name"]==tenant and data["price"]==(n+1 if method=="PATCH" else SEED+n)
    return dict(tenant=tenant,elapsed=elapsed,app=app,wall_ms=ms(started))


def files(s):
    p=W["files"]
    data=bytes((n+SEED)%256 for n in range(256))*(p["bytes"]//256)
    assert len(data)==p["bytes"]
    handles=[]
    times=[]
    for i in range(p["count"]):
        entry,elapsed,_=wire(s,FILES+"raw","POST",201,data,headers={"X-Mock-Operation":f"upload{i}"})
        assert entry["size"]==len(data)
        handles.append(entry["ref"])
        times.append(elapsed)
    rejected,_,_=wire(s,FILES+"raw","POST",413,b"x"*p["overflow_bytes"],headers={"X-Mock-Operation":"overflow"})
    for i,handle in enumerate(handles):
        data_out,elapsed,_=wire(s,FILES+"_files/"+handle,slow=i==0)
        times.append(elapsed)
        assert data==data_out
    assert manage(s,"purge_uploads",expected=1,key_id=1,run="load",service="listings")["purged"]==len(handles)
    assert manage(s,"attachments")["bytes"]==0
    return dict(refusal=rejected["error"]["code"],bytes=len(data)*len(handles)*2,calls=len(handles)*2,latency_ms=distribution(times))


def fanout(s):
    p=W["socket"]
    peers=[Peer(s) for _ in range(p["peers"])]
    times=[]
    try:
        for _ in range(p["messages"]):
            start=monotonic()
            packet=send(s,"notice")
            assert packet["recipients"]==len(peers)
            for peer in peers:
                v=peer.event("notice")
                assert v["id"]==packet["id"]
                peer.ack(v["sequence"])
            times.append(ms(start))
        blocked=peers[0]
        for _ in range(p["window"]):
            send(s,"hold",session=blocked.id)
        wait(lambda:row(s,blocked),lambda v:not v["queued"])
        for _ in range(p["capacity"]):
            last=send(s,"queued",session=blocked.id)
        rejection=send(s,"overflow",429,session=blocked.id)
        assert rejection["error"]["code"]=="socket_queue_full"
        depth=len(row(s,blocked)["queued"])
        assert depth==p["capacity"]
        started=monotonic()
        action(s,"cancel",session=blocked.id,id=last["id"])
        assert len(row(s,blocked)["queued"])==depth-1
        for _ in range(p["window"]):
            blocked.event("hold")
        blocked.ack(p["messages"]+p["window"])
        for _ in range(p["capacity"]-1):
            blocked.ack(blocked.event("queued")["sequence"])
        cancel=ms(started)
        assert cancel<LIMIT["cancel_ms"]
        action(s,"drain",service="updates")
        for peer in peers:
            peer.closed(1001)
        wait(lambda:manage(s,"socket_status"),lambda v:not v["sessions"])
        return dict(refusal=rejection["error"]["code"],delivered=p["peers"]*p["messages"],queue_peak=depth,cancel_ms=cancel,latency_ms=distribution(times))
    finally:
        for peer in peers:
            peer.close()


def collection(s):
    spec=W["collection"]
    steps=[]
    for n in range(spec["steps"]):
        row=dict(id=f"step{n}",status=200,request=dict(method="GET",url="/items/{{sku}}?region=north"),
                 checks=[dict(select=dict(source="json",field="available"),equals=True)])
        if n:
            steps[-1]["next"]=row["id"]
        steps.append(row)
    plan=dict(schema="antigem.collection/v1",id="read",service="inventory",start="step0",environments={"local":{}},steps=steps)
    started=monotonic()
    outcome=complete(s,start(s,plan,rows=[dict(sku=f"p{i}") for i in range(spec["rows"])]))
    wanted=spec["rows"]*spec["steps"]
    assert len(outcome["results"])==wanted and outcome["passed"],outcome["state"]
    return dict(steps=wanted,wall_ms=ms(started))


def schedule(s):
    p=W["jobs"]
    run="queue"
    start_time=monotonic()
    for i in range(p["count"]):
        command(s,"enqueue",run,id=f"job{i}",kind="invoice" if i%2 else "thumbnail",
            timing=dict(delay_ms=p["delay_ms"],duration_ms=p["work_ms"]))
    depth=len(view(s,run)["jobs"])
    assert depth==p["count"] and depth<=LIMIT["queue_limit"]
    cancel=monotonic()
    for i in range(p["cancellations"]):
        command(s,"cancel",run,id=f"job{i}")
    assert ms(cancel)<=LIMIT["cancel_ms"]
    advance(s,p["delay_ms"])
    assert sum(j["state"]=="running" for j in view(s,run)["jobs"])==p["count"]-p["cancellations"]
    advance(s,p["work_ms"])
    jobs=view(s,run)["jobs"]
    assert sum(j["state"]=="cancelled" for j in jobs)==p["cancellations"]
    assert sum(j["state"]=="complete" for j in jobs)==p["count"]-p["cancellations"]
    wall=ms(start_time)
    start_time=monotonic()
    command(s,"drain",run)
    assert view(s,run)["drained"]
    admin(s,"reset",run)
    assert not view(s,run)["jobs"]
    drain=ms(start_time)
    assert drain<=LIMIT["drain_ms"]
    return dict(completed=p["count"]-p["cancellations"],cancelled=p["cancellations"],queue_peak=depth,drain_ms=drain,wall_ms=wall)


def state(resource_dir):
    db,=list(resource_dir.glob("services-*.sqlite3"))
    with sqlite3.connect(f"file:{db}?mode=ro",uri=True) as c:
        pages=c.execute("pragma page_count").fetchone()[0]
        free=c.execute("pragma freelist_count").fetchone()[0]
        rows=c.execute("select count(*) from datasets").fetchone()[0]
        assert c.execute("pragma quick_check").fetchone()==("ok",)
    return dict(db_bytes=db.stat().st_size,pages=pages,live_pages=pages-free,datasets=rows)


def io_counter(s):
    lines=Path(f"/proc/{s.proc.pid}/io").read_text().splitlines()
    return int(next(t.split()[1] for t in lines if t.startswith("write_bytes:")))


def wave(s,ready,root,keys):
    mcp=["node","checks/mcp-client/service-load.mjs",EXE,str(ready)]
    dbroot=Path.home()/".antigem_mock"
    idle=snapshot(s.proc,root)
    samples=[idle]
    done=Event()
    def sample():
        while not done.wait(CONFIG["sample_ms"]/1000):
            samples.append(snapshot(s.proc,root))
    watch=Thread(target=sample)
    watch.start()
    written=io_counter(s)
    cpu=process_time()
    clients=resource.getrusage(resource.RUSAGE_CHILDREN)
    initial=monotonic()
    try:
        with subprocess.Popen(mcp,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True) as helper:
            try:
                with selectors.DefaultSelector() as events:
                    events.register(helper.stdout,selectors.EVENT_READ)
                    assert events.select(8) and helper.stdout.readline()=="ready\n"
                with ThreadPoolExecutor(2) as pool:
                    helper.stdin.write("start\n")
                    helper.stdin.flush()
                    started=monotonic()
                    lanes=[pool.submit(crud,s,keys[t],t,W["crud"]["cycles"]) for t in keys]
                    results=[v.result(timeout=20) for v in lanes]
                    crud_time=ms(started)
                text=helper.communicate(timeout=12)[0]
                assert helper.returncode==0
                edits=json.loads(text)
            finally:
                if helper.poll() is None:
                    helper.kill()
        assert edits["measured"]==W["suite"]["lanes"]*W["suite"]["waves"]*3
        child=resource.getrusage(resource.RUSAGE_CHILDREN)
        edit_cpu=child.ru_utime+child.ru_stime-clients.ru_utime-clients.ru_stime
        for t in keys:
            assert info(s,"load",t)["counts"]["products"]==3
            admin(s,"reset","load",t)
        requests=[v for r in results for v in r["elapsed"]]
        observed=[v for r in results for v in r["app"]]
        fairness=max(v["wall_ms"] for v in results)/min(v["wall_ms"] for v in results)
        expected=len(keys)*W["crud"]["cycles"]*W["crud"]["operations"]
        assert len(requests)==len(observed)==expected
        assert fairness<=LIMIT["max_fairness_ratio"]
        crud_rps=expected*1000/crud_time
        assert crud_rps>=LIMIT["min_crud_rps"]
        assert distribution(requests)["p99"]<=LIMIT["crud_p99_ms"]
        transferred=files(s)
        delivery=fanout(s)
        batch=collection(s)
        jobs=schedule(s)
        elapsed=ms(initial)
        assert elapsed<=LIMIT["wave_ms"]
        assert not manage(s,"flow_status")["pending"] and not manage(s,"socket_status")["sessions"]
        assert not any(v["state"]=="running" for v in call_jobs(s))
        client_cpu=process_time()-cpu
        sleep(CONFIG["cooldown_ms"]/1000)
    finally:
        done.set()
        watch.join()
    assert len(samples)>1
    settled=snapshot(s.proc,root)
    high=peak(samples+[settled])
    assert high["peak_kib"]<=LIMIT["max_rss_kib"]
    assert high["disk_bytes"]<=LIMIT["max_disk_bytes"]
    assert high["handles"]<=LIMIT["max_handles"]
    assert settled["handles"]<=idle["handles"]+LIMIT["settled_extra_handles"]
    return dict(elapsed_ms=elapsed,crud=dict(wanted=expected,received=len(requests),rps=round(crud_rps,3),
        per_tenant={v["tenant"]:len(v["app"]) for v in results},fairness=round(fairness,3),
        client_ms=distribution(requests),dispatch_ms=distribution(observed)),
        files=transferred,socket=delivery,collection=batch,jobs=jobs,
        suite_requests=edits["measured"],editors=dict(latency_ms=distribution(edits["elapsed"]),commits=edits["commits"],conflicts=edits["conflicts"]),
        samples=len(samples),peak=high,settled=settled,storage=state(dbroot),physical_write_bytes=io_counter(s)-written,
        server_cpu_s=round(settled["cpu_s"]-idle["cpu_s"],4),driver_cpu_s=round(client_cpu,4),editor_cpu_s=round(edit_cpu,4),
        rejected_overflow=sum(bool(v["refusal"]) for v in (delivery,transferred)),unexpected_errors=expected-len(requests))


def call_jobs(s):
    from service_collections import client
    return client(s,"list")["jobs"]


def key(i):
    return f"persist{i}"


def durable(s,i):
    return wire(s,PRODUCTS,"POST",201,dict(id=key(i),price=SEED,stock=1,sku=key(i),name="Recovered"),
                run="recovery",headers={"Idempotency-Key":key(i)})[0]


def missing(s,schedule):
    known=wire(s,PRODUCTS+"?limit=40",run="recovery")[0]
    seen={v["id"] for v in known["data"]}
    return [i for i in schedule if key(i) not in seen]


def recovery(args,wanted):
    with Server(EXE,*args) as s:
        lost=missing(s,wanted)
        assert lost==[W["recovery"]["omit"]] and len(lost)==1
        # Minimize to exactly the omitted stimulus. Each retained stimulus must fail alone.
        assert all(missing(s,[i])==[i] for i in lost)
        assert info(s,"recovery")["receipts"]==len(wanted)-1
        for i in lost:
            assert durable(s,i)["id"]==key(i)
        for _ in range(W["recovery"]["copies"]):
            assert durable(s,0)["id"]==key(0)
        assert not missing(s,wanted) and info(s,"recovery")["receipts"]==len(wanted)
        admin(s,"reset","recovery")
        assert info(s,"recovery")["counts"]["products"]==3 and not view(s,"queue")["jobs"]
        return dict(requested=len(wanted),missing=lost,replay_only=lost,confirmed=len(wanted),duplicate_effects=0)


def qualification():
    clock=monotonic()
    target=environment(CONFIG["target"])
    target["filesystem"]=subprocess.check_output(["stat","-f","-c","%T",os.environ["TMPDIR"]],text=True).strip()
    assert target["filesystem"] not in ("tmpfs","ramfs")
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        os.environ["HOME"]=str(root/"home")
        Path.home().mkdir()
        repo=root/"projects"
        repo.mkdir()
        ready=root/"instance"
        args=start_project(repo,name="stress",source=project())
        start_project(repo,name="editing",source=source("services"))
        wanted=list(range(W["recovery"]["requests"]))
        with Server(EXE,*args,"--ready",str(ready),"--credentials",str(root/"session.json")) as s:
            control(s,"pause")
            keys={t:s.test if t=="default" else bearer(s.issue(label=t,scopes=["service"],ttl_seconds=600)["test"]) for t in W["crud"]["tenants"]}
            for n in range(CONFIG["warmup_reads"]):
                wire(s,PRODUCTS+"/p1",key=keys[list(keys)[n%len(keys)]])
            for n in range(CONFIG["warmup_waves"]):
                initial=wave(s,ready,root,keys)
                emit(warmup=n+1,run=PASS,wall_ms=initial["elapsed_ms"])
            samples=[]
            for n in range(CONFIG["waves"]):
                sample=wave(s,ready,root,keys)
                samples.append(sample)
                emit(wave=n+1,run=PASS,sample=sample)
            assert max(r["settled"]["rss_kib"] for r in samples)<=initial["settled"]["rss_kib"]+LIMIT["settled_growth_kib"]
            assert max(r["settled"]["handles"] for r in samples)<=initial["settled"]["handles"]+LIMIT["settled_extra_handles"]
            assert all(r["storage"]["datasets"]==initial["storage"]["datasets"] for r in samples)
            assert max(r["storage"]["pages"] for r in samples)<=initial["storage"]["pages"]+LIMIT["settled_db_extra_pages"]
            assert samples[-1]["storage"]["live_pages"]<=samples[0]["storage"]["live_pages"]
            for i in wanted:
                if i!=W["recovery"]["omit"]:
                    durable(s,i)
            s.proc.kill()
            s.proc.wait(5)
        proof=recovery(args,wanted)
        elapsed=ms(clock)
        assert elapsed<=LIMIT["pass_s"]*1000
        emit(run=PASS,elapsed_ms=elapsed,recovery=proof,manifest=PIN,exe=digest(EXE),target=target)


def verify(samples):
    assert len(samples)==CONFIG["waves"]
    for row in samples:
        assert row["unexpected_errors"]<=LIMIT["errors"]
        assert row["rejected_overflow"]==LIMIT["rejected_overflow"]
        assert row["crud"]["received"]/row["crud"]["wanted"]>=LIMIT["min_complete_ratio"]
        assert row["editors"]["conflicts"]==W["editing"]["rounds"]
        assert row["crud"]["rps"]>=LIMIT["min_crud_rps"]
        assert row["suite_requests"]==W["suite"]["lanes"]*W["suite"]["waves"]*3
        assert row["socket"]["delivered"]==W["socket"]["peers"]*W["socket"]["messages"]


def comparison(folder):
    data={}
    for label in CONFIG["passes"]:
        rows=[json.loads(t) for t in (folder/(label+".log")).read_text().splitlines() if t.startswith("{")]
        assert rows[-1]["manifest"]==PIN and rows[-1]["exe"]==digest(EXE)
        assert rows[-1]["recovery"]["duplicate_effects"]==LIMIT["false_success"]
        waves=[v["sample"] for v in rows if "wave" in v]
        verify(waves)
        for key in ["received","rps"]:
            invalid=[dict(row,crud=dict(row["crud"])) for row in waves]
            invalid[-1]["crud"][key]=0
            try:
                verify(invalid)
            except AssertionError:
                pass
            else:
                raise AssertionError("insufficient budget or missing work passed")
        data[label]=waves
    ratio=statistics.median(b["elapsed_ms"]/a["elapsed_ms"] for a,b in zip(data["baseline"],data["observed"],strict=True))
    assert ratio<=LIMIT["max_observer_ratio"]
    emit(checked=True,observer_ratio=round(ratio,3),median_rps={k:statistics.median(r["crud"]["rps"] for r in v) for k,v in data.items()},
         rejected=["missing","insufficient"],recovery=[W["recovery"]["omit"]])


if __name__=="__main__":
    if PASS=="compare":
        comparison(Path(sys.argv[3]))
    else:
        assert PASS in CONFIG["passes"]
        qualification()
