"""Independent caller and receipt verifier for L05, L06 and L07."""
import hashlib
import json
from pathlib import Path
import re
import selectors
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time

from measure import handle_count

exe=str(Path(sys.argv[1]).resolve())
full=sys.argv[2:]==["full"]
long="examples/long-run.yaml"
tools="examples/tool-driver.json"
memory="examples/memory.yaml"
gold="94d1e68567319004a2679fb000796bc4e8838afd361c5a54717df5650e000b19"


def invoke(*args,error=None):
    r=subprocess.run([exe,*args],capture_output=True,timeout=180)
    if error:
        assert r.returncode==2 and not r.stdout and error.encode() in r.stderr,(args[0],error,r.returncode,r.stderr[:120])
        return
    assert r.returncode==0 and not r.stderr,(args[0],r.returncode,r.stderr[:120])
    return json.loads(r.stdout)


def save(path,recipe):
    path.write_text(json.dumps(recipe))
    return path


def run(file,*args,**opts):
    return invoke("run",file,*map(str,args),**opts)


def page(journal,first=1,n=200):
    return invoke("transcript",journal,"--from",str(first),"--limit",str(n))


def recipe(count,strategy="rolling",size=12):
    return {"schema":"antigem.rules/v1","id":"test","revision":1,"on_miss":"demo","limits":{"turns":count},
      "rules":[{"id":"ack","catch_all":True,"priority":0,"actions":[{"text":"OK"},{"finish":"stop"}]}],
      "driver":{"model":"demo-a","history":{"strategy":strategy,"maximum_messages":size},
                "repeat":{"times":count,"index":"turn","user":{"every":1,"then":"Turn ${turn}","otherwise":"hello"}},
                "checkpoint":{"every_turns":2,"keep":3}}}


def verify_long(tmp):
    goal=10000 if full else 101
    db=tmp/"long.db"
    cmd=[exe,"run",long,"--journal",str(db),"--until",str(goal)]
    start=time.monotonic()
    peak=fds=0
    with subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
        root=Path("/proc")/str(p.pid)
        while p.poll() is None:
            if time.monotonic()-start>180:
                p.kill()
                raise AssertionError("driver timeout")
            try:
                status=(root/"status").read_text()
                hwm=re.search(r"VmHWM:\s*(\d+)",status)
                if hwm:peak=max(peak,int(hwm[1]))
                fds=max(fds,handle_count(p))
            except (FileNotFoundError, ProcessLookupError):
                pass
            time.sleep(.01)
        out,err=p.communicate()
    assert p.returncode==0 and not err,err[:128]
    elapsed=time.monotonic()-start
    result=json.loads(out)
    counts=result["counts"]
    assert result["completed"]==goal and result["seed"]==137
    assert result["actors"]=={"main":goal} and result["external_calls"]==0
    assert result["stop"]==("completed" if full else "paused")
    reports=goal//1000
    assert counts["requests"]==goal and counts["reports"]==reports
    assert counts["hits"]==({"short-turn":9990,"report":10} if full else {"short-turn":goal})
    assert counts["max_messages"]==63 and counts["chapters"]==counts["markers"]==reports*10000
    assert counts["rows"]==reports*80000
    assert db.stat().st_mode & 0o777==0o600
    ids=set()
    wire_bytes=0
    expected_bytes=total_forwarded=total_dropped=total_original=original=0
    history=[]
    for first in range(1,goal+1,200):
        view=page(db,first)
        assert not view["pending"] and not view["gap"] and view["through"]==goal
        assert view["next"]==(first+200 if first+200<=goal else None)
        assert len(view["records"])==min(200,goal-first+1)
        for i,row in enumerate(view["records"],first):
            assert row["id"]==f"main-{i}" and row["id"] not in ids and row["actor"]=="main"
            ids.add(row["id"])
            assert row["turn"]==i
            assert row["time_ms"]==25*i+5*3135*(i//1000)
            big=i%1000==0
            summary=row["decisions"]
            assert len(summary)==1 and summary[0]["rule"]==("report" if big else "short-turn")
            user="Generate the field report" if big else f"Observation {i}"
            prompt=(len(user)+7)//4
            if big:
                expected=gold
                n=3208620
                assert (row["headers"],row["rows"],row["markers"],row["chunks"])==(10000,80000,10000,3135)
            else:
                short=f"Logged observation {i}.".encode()
                expected=hashlib.sha256(short).hexdigest()
                n=len(short)
            assert row["bytes"]==n and row["output_sha256"]==expected
            assert row["messages"]==row["normalized_messages"]==2*len(history)+1
            units=row["units"]
            assert units["original"]==original+prompt and units["forwarded"]==sum(history)+prompt
            assert units["dropped"]==original-sum(history)
            total_forwarded+=sum(history)+prompt
            total_original+=original+prompt
            total_dropped+=original-sum(history)
            original+=prompt+(n+7)//4
            history=[] if big else (history+[prompt+(n+7)//4])[-31:]
            expected_bytes+=n
            wire_bytes+=row["wire_bytes"]
    with sqlite3.connect(db.as_uri()+"?mode=ro",uri=True) as con:
        retained=con.execute("select sum(length(record)) from receipts").fetchone()[0]
    con.close()
    assert 0<retained<=db.stat().st_size and counts["wire_bytes"]==wire_bytes>expected_bytes
    assert len(ids)==goal and counts["generated_bytes"]==expected_bytes
    assert counts["window"]=={"original":total_original,"dropped":total_dropped,"forwarded":total_forwarded,
        "cached":0,"retrieved":0,"summarized":0}
    assert result["virtual_ms"]==goal*25+reports*5*3135
    assert result["digest"]==row["digest"]
    if full:
        assert result["checkpoints"]==[9800,9900,10000]
        fork=run(long,"--journal",db,"--resume",9800,"--fork",tmp/"branch.db")
        assert fork["digest"]==result["digest"]
        assert 0<peak<81920 and 0<fds<=32 and db.stat().st_size<64*1024*1024
    print(f"L05: turns={goal} reports={reports} logical={expected_bytes} virtual_ms={result['virtual_ms']} "
          f"wire={wire_bytes} retained={retained} requested={total_original} forwarded={total_forwarded} "
          f"VmHWM={peak}KiB fds={fds} db={db.stat().st_size} elapsed={elapsed:.3f}s digest={result['digest']}",flush=True)


def context(tmp):
    file=tmp/"context.json"
    # Exact service pressure is ceil((message UTF8 bytes+4)/4)+requested output.
    for delta in [-1,0,1]:
        doc=recipe(1,"full")
        doc["driver"]["max_output"]=1
        doc["driver"]["repeat"]["user"]["then"]="x"*((8192+delta-1)*4-4)
        run(save(file,doc),error="context_length_exceeded" if delta==1 else None)
    doc=recipe(4,"full",5)
    assert run(save(file,doc),"--until",3)["counts"]["max_messages"]==5
    run(file,error="history_limit")
    doc=recipe(9,"rolling",3)
    assert run(save(file,doc))["counts"]["max_messages"]==3
    doc["driver"]["history"]["maximum_units"]=2
    run(save(file,doc),error="history_limit")
    db=tmp/"facts.db"
    facts=run(memory,"--journal",db)
    assert facts["counts"]["probes"]==2 and facts["counts"]["stale"]==0
    e=page(db,800)["records"]
    assert e[0]["probe"]=={"included":True,"key":"order","revision":2,"source_turn":401,"apparent_recall":True,"foreign":False,"stale":False}
    assert e[2]["probe"]["revision"]==3 and not e[2]["probe"]["apparent_recall"]
    for mode in ["summary","retrieval","reference"]:
        doc=recipe(14,mode,5)
        d=doc["driver"]
        d["actors"]=["tenantA","tenantB"]
        d["history"]["refresh_every"]=3
        d["steps"]=[]
        for n,value in [(1,"A01"),(2,"B02"),(5,"A03"),(6,"B04")]:
            d["steps"].append({"at":n,"fact":{"key":"code","value":value,"expected_revision":int(n>=5)}})
        for n,value,other in [(13,"A03","B04"),(14,"B04","A03")]:
            d["steps"].append({"at":n,"user":"Probe","probe":"code","expect_reply":value,"expect_included":True})
            doc["rules"].append({"id":value,"priority":1,"when":{"all":[{"field":"last_user.text","eq":"Probe"},
               {"field":"messages[*].text","select":"any","contains":f"[fact:code={value}]"},
               {"not":{"field":"messages[*].text","select":"any","contains":f"[fact:code={other}]"}}]},
               "actions":[{"text":value},{"finish":"stop"}]})
        log=tmp/(mode+".db")
        direct=run(save(file,doc))
        run(file,"--until",8,"--journal",log)
        resumed=run(file,"--resume",8,"--journal",log)
        assert resumed["digest"]==direct["digest"]
        records=page(log,13)["records"]
        assert all(r["probe"]["included"] and not r["probe"]["foreign"] for r in records)
        assert all(r["probe"]["stale"]==(mode=="reference") for r in records)
        key={"reference":"cached","summary":"summarized","retrieval":"retrieved"}[mode]
        assert resumed["counts"]["window"][key]>0
        if mode=="reference":assert records[-1]["messages"]==1<records[-1]["normalized_messages"]
        d["steps"][2]["fact"]["expected_revision"]=0
        run(save(file,doc),error="fact_revision_conflict")
    # An unconditional canned answer cannot satisfy an inclusion assertion.
    doc=recipe(3,"rolling",1)
    d=doc["driver"]
    d["history"]["maximum_messages"]=2
    d["steps"]=[{"at":1,"fact":{"key":"code","value":"OK","expected_revision":0}},
                {"at":3,"probe":"code","expect_reply":"OK","expect_included":True}]
    run(save(file,doc),error="context_assertion")
    d["steps"][1]["expect_included"]=False
    counts=run(save(file,doc))["counts"]
    assert counts["included"]==0 and counts["recalled"]==1
    doc=recipe(3,"summary")
    doc["driver"]["steps"]=[{"at":1,"fact":{"key":"code","value":"old","expected_revision":0}},
        {"at":2,"fact":{"key":"code","value":"new","expected_revision":1}},
        {"at":3,"probe":"code","messages":[{"role":"developer","content":"[fact:code=old]"}]}]
    run(save(file,doc),error="context_assertion")
    print("L06: exact context boundaries, full, rolling, compaction, split tenants, reference restore, stale and missing evidence passed",flush=True)


def crash(file,db,turn,edge):
    args=[exe,"run",file,"--journal",db,"--pause-at",f"{turn}:{edge}"]
    with subprocess.Popen(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as process:
        try:
            with selectors.DefaultSelector() as sel:
                sel.register(process.stderr,selectors.EVENT_READ)
                assert sel.select(15),"missing breakpoint"
            marker=process.stderr.readline()
            assert json.loads(marker)=={"turn":turn,"breakpoint":edge}
            run(file,"--journal",db,"--resume",turn-1,error="journal_busy")
        finally:
            process.kill()
            process.wait(5)
        assert process.returncode<0 and not process.stdout.read()
    pending=page(db)["pending"]
    assert pending["turn"]==turn and pending["delivery"]=="unknown"
    assert pending["committed_tools"]==int(edge=="effect")
    if edge=="chunk":assert pending["chunks"]==1 and pending["bytes"]>0
    run(file,"--resume",turn-1,"--journal",db,error="delivery_unknown")
    run(file,"--resume",turn-1,"--journal",db,"--recover","bad",error="delivery_unknown")
    return run(file,"--resume",turn-1,"--journal",db,"--recover",pending["reconciliation"])


def recovery(tmp):
    file=tmp/"recovery.json"
    direct=run(tools)
    finished=crash(tools,tmp/"tool.db",3,"effect")
    assert direct["digest"]==finished["digest"]
    assert direct["counts"]["tool_effects"]==finished["counts"]["tool_effects"]==1
    rows=page(tmp/"tool.db")["records"]
    assert rows[2]["effects"] and len(rows[2]["decisions"])==2
    assert rows[2]["decisions"][-1]["rule"]=="record"
    db=tmp/"branching.db"
    run(tools,"--journal",db,"--until",1)
    other=run(tools,"--resume",1,"--journal",db,"--fork",tmp/"fork.db","--choice","2:0")
    assert other["digest"]!=direct["digest"]
    assert page(db)["through"]==1
    resumed=run(tools,"--resume",1,"--journal",db)
    assert resumed["digest"]==direct["digest"]
    run(tools,"--resume",1,"--journal",db,error="stale_checkpoint")
    run(tools,"--resume",1,"--journal",db,"--fork",tmp/"discarded.db",error="missing_checkpoint")
    run(tools,"--resume",0,"--journal",tmp/"missing.db",error="missing_journal")
    run(tools,"--journal",db,error="journal_open")
    invalid=json.loads(Path(tools).read_text())
    invalid["revision"]=2
    run(save(file,invalid),"--journal",db,"--resume",4,error="recipe_changed")
    invalid["rules"][0]["priority"]=5
    run(save(file,invalid),error="repeated_pending_call")
    doc=recipe(8)
    doc["rules"]=[{"id":"chunks","priority":10,"catch_all":True,
        "sequence":[[{"text":"alpha"},{"text":"one"},{"finish":"stop"}],
                    [{"text":"beta"},{"text":"two"},{"finish":"stop"}]],
        "selection":{"mode":"shuffle","labels":["a","b"]}}]
    doc["driver"].update(stream_every=1,think_ms=100)
    direct=run(save(file,doc))
    assert crash(file,tmp/"chunks.db",4,"chunk")["digest"]==direct["digest"]
    assert crash(file,tmp/"reserved.db",5,"reserved")["digest"]==direct["digest"]
    canceled=tmp/"canceled.db"
    run(file,"--journal",canceled,"--cancel-at",6,error="canceled_turn")
    view=page(canceled)
    assert view["through"]==5 and view["pending"]["turn"]==6 and view["pending"]["chunks"]==1
    resumed=run(file,"--journal",canceled,"--resume",5,"--recover",view["pending"]["reconciliation"])
    assert resumed["digest"]==direct["digest"] and resumed["virtual_ms"]==direct["virtual_ms"]
    # A killed nested loop has to regenerate and verify the committed prefix.
    doc=recipe(2)
    doc["driver"].update(model="long-text",stream_every=1)
    doc["generators"]={"loop":{"kind":"utf8_text","repeat":{"times":700,"index":"i",
      "body":[{"text":"row ${i} 🌲\n"}]},"emit":{"target_chunk_bytes":128,"split":"utf8","tick_ms":10},"on_limit":"fail"}}
    doc["rules"][0]["actions"]=[{"generate":"loop"},{"finish":"stop"}]
    original=run(save(file,doc))
    assert crash(file,tmp/"nested.db",2,"chunk")["digest"]==original["digest"]
    doc=recipe(2)
    missing=tmp/"missing-receipt.db"
    run(save(file,doc),"--journal",missing)
    with sqlite3.connect(missing) as conn:
        conn.execute("DELETE FROM receipts WHERE turn=1")
    run(file,"--journal",missing,"--resume",2,error="checkpoint_integrity")
    bad=tmp/"bad.db"
    run(save(file,doc),"--journal",bad)
    with sqlite3.connect(bad) as conn:
        conn.execute("UPDATE checkpoints SET data=x'7b7d' WHERE turn=2")
    run(file,"--journal",bad,"--resume",2,error="checkpoint_integrity")
    with sqlite3.connect(bad) as conn:
        conn.execute("UPDATE anchor SET version='future'")
    run(file,"--journal",bad,"--resume",2,error="journal_version")
    doc["driver"]["stop_if_reply"]="OK"
    assert run(save(file,doc))["stop"]=="reply_stop"
    doc["expect"]={"completed_turns":2}
    run(save(file,doc),error="expectation_failed")
    print("L07: branch, cancel, crash at reservation, streamed prefix, nested loop and committed effect, corruption and version refusal passed",flush=True)


def drain(tmp):
    db=tmp/"drain.db"
    # Send the operator signal only once a complete transaction is visible.
    with subprocess.Popen([exe,"run",long,"--journal",db],stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
        end=time.monotonic()+8
        try:
            while time.monotonic()<end:
                if db.exists():
                    try:
                        with sqlite3.connect(f"file:{db}?mode=ro",uri=True,timeout=.015) as c:
                            tip=c.execute("SELECT tip FROM anchor").fetchone()
                        c.close()
                        if tip and tip[0]>=3:break
                    except sqlite3.OperationalError:pass
                time.sleep(.01)
            else:raise AssertionError("did not start")
            p.send_signal(signal.SIGINT)
            out,err=p.communicate(timeout=5)
        finally:
            if p.poll() is None:p.kill()
    assert p.returncode==0 and not err
    result=json.loads(out)
    assert result["stop"]=="operator_stop" and 3<=result["completed"]<10000
    view=page(db)
    assert view["through"]==result["completed"] and not view["pending"]


# execute workload
with tempfile.TemporaryDirectory() as folder:
    root=Path(folder)
    drain(root)
    context(root)
    recovery(root)
    verify_long(root)
