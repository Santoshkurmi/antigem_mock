"""Independent suite oracle and two clean unpacked shard processes."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlsplit
from xml.etree import ElementTree
import hashlib
import http.client
import signal
import itertools
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from server import Server,call,bearer

exe=Path(sys.argv[1]).resolve()
mode=sys.argv[2] if len(sys.argv)>2 else "--all-features"
suite=Path("examples/suite.json").resolve()
pack=Path("examples/conversation.pack.json").resolve()
spec=json.loads(suite.read_text())
recording=json.loads(pack.read_text())
ctl="/control/v1/runner"


def invoke(*args,code=0,raw=False,program=exe,folder=None):
    result=subprocess.run([program,"test",*args],capture_output=True,timeout=12,cwd=folder,
                          env={"HOME":str(folder),"TMPDIR":str(folder)} if folder else None)
    assert result.returncode==code,(args[0],result.returncode,result.stderr[:120])
    if code==2:
        assert not result.stdout
        return result.stderr
    assert not result.stderr
    assert b"Check my sample order" not in result.stdout and b"mock-owner-" not in result.stdout
    return result.stdout if raw else json.loads(result.stdout)


def case_id(case):
    raw=json.dumps([137,case],sort_keys=True,separators=(",",":"))
    return "case-"+hashlib.sha256(raw.encode()).hexdigest()[:16]


def pairs(rows):
    return {p for case in rows for p in itertools.combinations(sorted(case.items()),2)}


def check(tmp):
    def save(name,d):
        path=tmp/name
        path.write_text(json.dumps(d))
        return path
    plan=invoke("dry-run",suite,pack)
    assert plan["executed"]==0 and plan["excluded"]==40 and plan["eligible_pairs"]==52
    axes=["provider","temperature_milli","account","version","fault"]
    matrix=[dict(zip(axes,values,strict=True)) for values in itertools.product(
        spec["providers"],spec["temperatures_milli"],spec["accounts"],spec["versions"],spec["faults"])
        if (values[0],values[3]) in [("openai","v1"),("anthropic","2026-10-21"),("gemini","v1beta"),("gemini","v1")]]
    assert pairs(matrix)==pairs([item["case"] for item in plan["cases"]])
    assert [c["case"] for c in plan["cases"] if c["mandatory"]]==spec["mandatory"]
    report=invoke("run",suite,pack)
    assert len(report["cases"])==8 and report["total"]==8
    assert [r["id"] for r in report["cases"]]==[case_id(c["case"]) for c in plan["cases"]]
    assert all(r["status"]=="passed" and r["attempts"]==(["retryable","ok"] if r["case"]["fault"]=="retry_once" else ["ok"]) for r in report["cases"])
    assert invoke("validate",suite,pack)["suite"]==report["suite"]
    original=save("original",report)
    assert invoke("coverage",suite,pack,original)["covered_pairs"]==52
    assert invoke("export",original,"spans")["counts"]=={"cases":8,"failed":0,"attempts":12}
    assert b"8/8" in invoke("export",original,"text",raw=True)
    partial=invoke("run",suite,pack,"--until","2",code=3)
    broken=save("partial",partial)
    assert partial["interrupted"] and len(partial["cases"])==2
    xml=ElementTree.fromstring(invoke("export",broken,"junit",raw=True))
    assert xml.get("errors")=="1" and xml.find(".//error") is not None
    assert invoke("run",suite,pack,"--resume",broken)==report
    assert invoke("compare",broken,original,code=1)["match"] is False
    assert invoke("compare",original,original)["match"]
    partial["cases"][0]["trace"]="0"*64
    assert b"report_mismatch" in invoke("run",suite,pack,"--resume",save("tamper",partial),code=2)
    def shard(i):
        directory=tmp/f"ci-{i}"
        directory.mkdir(mode=0o700)
        for path in [exe,suite,pack]:
            shutil.copy2(path,directory/path.name)
        return invoke("run",suite.name,pack.name,"--shard",f"{i}/2",program=directory/exe.name,folder=directory)
    with ThreadPoolExecutor(2) as pool:
        left,right=pool.map(shard,[0,1])
    assert left["cases"]==report["cases"][::2] and right["cases"]==report["cases"][1::2]
    assert not set(c["id"] for c in left["cases"]) & set(c["id"] for c in right["cases"])
    for i in range(2):
        shutil.rmtree(tmp/f"ci-{i}")
    badcase=dict(provider="openai",version="v1",temperature_milli=700,account="south",fault="wrong_reply")
    fixture=spec|dict(title='Shop <img src=x onerror="alert(1)"> & UI',mandatory=[badcase],providers=["openai"],
        temperatures_milli=[700],accounts=["south"],versions=["v1"],faults=["none","wrong_reply","slow"])
    failure=save("failure",fixture)
    result=invoke("run",failure,pack,code=1)
    failed=[r["id"] for r in result["cases"] if r["status"]!="passed"]
    assert sorted(failed)==sorted([case_id(badcase),case_id(badcase|{"fault":"slow"})])
    assert invoke("replay",failure,pack,case_id(badcase),code=1)["failed_turns"]==["turn_1"]
    reduced=invoke("minimize",failure,pack,case_id(badcase))
    small=invoke("run",save("small",reduced),pack,code=1)
    assert small["total"]==1 and small["cases"]==[result["cases"][0]]
    xml=invoke("run",failure,pack,"--format","junit",raw=True,code=1)
    root=ElementTree.fromstring(xml)
    assert root.get("name")==fixture["title"] and root.get("failures")=="2"
    assert not root.findall(".//img") and b"<img" not in xml
    assert b"suite_budget" in invoke("validate",save("budget",spec|{"max_attempts":11}),pack,code=2)
    assert b"required_case_excluded" in invoke("validate",save("excluded",spec|{"mandatory":[badcase|{"version":"v1beta"}]}),pack,code=2)
    assert invoke("reset")=={"reset":True}
    exhausted=invoke("run",save("exhausted",spec|{"retries":0}),pack,code=1)
    assert sum(r["status"]=="exhausted" for r in exhausted["cases"])==4
    if mode=="--all-features":
        management(report,result,fixture)
        standalone(tmp)
        # Wait for the CLI to register SIGINT, independently of machine speed.
        larger=spec|dict(temperatures_milli=list(range(10)),accounts=[f"slot{i}" for i in range(5)],
                         faults=["none","retry_once","wrong_reply","slow"],mandatory=[],max_cases=128,max_attempts=256)
        job=save("larger",larger)
        with subprocess.Popen([exe,"test","run",job,pack],stdout=subprocess.PIPE,stderr=subprocess.PIPE) as proc:
            end=time.monotonic()+5
            while proc.poll() is None and time.monotonic()<end:
                try:
                    flags=(Path("/proc")/str(proc.pid)/"status").read_text().split("SigCgt:")[1].split()[0]
                except (IndexError,FileNotFoundError):
                    continue
                if int(flags,16)&2:
                    proc.send_signal(signal.SIGINT)
                    break
            out,err=proc.communicate(timeout=20)
            assert proc.returncode==3 and json.loads(out)["interrupted"] and not err,(proc.returncode,err[:60])
    print("M44:",mode,"pair coverage, two unpacked shards, recovery, XML, timeout, retries and exact failures",failed,"digest",report["checksum"])


def request(url,token):
    turn=recording["turns"][0]
    res=call(url,"/openai/v1/chat/completions",bearer(token),"POST",
             {"model":turn["model"],"messages":[{"role":"user","content":turn["prompt"]}]})
    assert res["choices"][0]["message"]["content"]=="".join(turn["parts"])


def management(report,result,fixture):
    with Server(str(exe)) as s:
        call(s.control,ctl,s.test,expected=401)
        def send(action,expected=0,plan=spec,status=200,**kw):
            return call(s.control,ctl,s.owner,"POST",dict(suite=plan,pack=recording,expected=expected,
                        command=dict(action=action,**kw)),status)
        assert send("validate")["selected"]==8 and send("dry_run")["eligible_pairs"]==52
        partial=send("run",until=3)
        assert send("run",expected=1,resume=partial)==report
        send("run",status=409)
        assert call(s.control,ctl,s.owner)["report"]==report
        assert send("coverage",report=report)["attempts"]==12
        assert send("compare",left=report,right=report)["match"]
        assert send("run",expected=2,plan=fixture)==result
        cid=result["cases"][0]["id"]
        assert send("replay",plan=fixture,id=cid)["failed_turns"]==["turn_1"]
        assert send("minimize",plan=fixture,id=cid)["faults"]==["wrong_reply"]
        assert "failures=\"2\"" in send("export",report=result,format="junit")["content"]
        child=send("open",expected=3)
        request(child["data"],child["test"])
        call(child["data"],"/health")
        reset=send("reset",expected=4)
        assert not reset["serving"] and reset["report"] is None
        endpoint=urlsplit(child["data"])
        for _ in range(50):
            with socket.socket() as sock:
                if sock.connect_ex((endpoint.hostname,endpoint.port))!=0:break
            time.sleep(.01)
        else: raise AssertionError("ephemeral listener leaked")
        # Lose a report reply without re-running the matrix.
        target=urlsplit(s.control)
        assert target.hostname=="127.0.0.1"
        c=http.client.HTTPConnection(target.hostname,target.port,timeout=6)
        c.request("POST",ctl,json.dumps(dict(command={"action":"run"},suite=spec,pack=recording,expected=5)),
                  s.owner|{"Content-Type":"application/json"})
        lost=c.getresponse()
        assert lost.status==200
        lost.close()
        c.close()
        send("run",expected=5,status=409)
        recovered=call(s.control,ctl,s.owner)
        assert recovered["report"]==report and recovered["revision"]==6


def standalone(tmp):
    with subprocess.Popen([exe,"test","serve",pack],stdout=subprocess.PIPE,stderr=subprocess.PIPE,cwd=tmp) as p:
        try:
            info=json.loads(p.stdout.readline())
            file=Path(info["credentials"])
            keys=json.loads(file.read_text())
            request(info["data"],keys["test"])
            call(info["control"],"/control/v1/shutdown",bearer(keys["owner"]),"POST",{},202)
            assert p.wait(timeout=6)==0 and not file.exists()
        finally:
            if p.poll() is None:p.kill()


with tempfile.TemporaryDirectory() as folder:
    check(Path(folder))
