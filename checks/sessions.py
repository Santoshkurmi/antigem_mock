"""Synthetic observer, interruption, branch and persistence checks."""
from pathlib import Path
from urllib.parse import urlsplit
import http.client
import concurrent.futures
import json
import os
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time

from server import Server, bearer, call

ctl="/control/v1/sessions"
route="/openai/v1/chat/completions"
exe=str(Path(sys.argv[1]).resolve())
lost=str(Path("examples/lost-confirmation.yaml").resolve())


def all_runs(s):
    return call(s.control,ctl,s.owner)["sessions"]


def get(s,label,actor="main",key=1):
    return next(r for r in all_runs(s) if r["run"]==label and r["actor"]==actor and r["key_id"]==key and not r["checkpoint"])


def manage(s,item,cmd,status=200,**extra):
    return call(s.control,ctl,s.owner,"POST",{"id":item["id"],"expected":item["version"],"action":cmd,**extra},status)


def chat(s,label,text="test",key=None,extra=None,status=200):
    headers=(key or s.test)|{"x-mock-run":label}|(extra or {})
    return call(s.data,route,headers,"POST",{"model":"demo-b","messages":[{"role":"user","content":text}]},status)


def synthetic(s,granted):
    label="allowed" if granted else "denied"
    scope=s.test|{"x-mock-run":label}
    tools=[{"type":"function","function":{"name":v,"parameters":{"type":"object"}}} for v in ["read_file","replace_text"]]
    body={"model":"demo-b","messages":[{"role":"user","content":"fix status"}],"tools":tools}
    notes={"src/status.txt":"pending\n"}
    writes=0
    read=call(s.data,route,scope,"POST",body)["choices"][0]["message"]["tool_calls"][0]
    assert read["function"]["name"]=="read_file"
    path=json.loads(read["function"]["arguments"])["path"]
    assert path=="src/status.txt"
    body["messages"].append({"role":"tool","tool_call_id":read["id"],"content":notes[path]})
    bad=dict(body,messages=body["messages"][:-1]+[dict(body["messages"][-1],tool_call_id="old")])
    call(s.data,route,scope,"POST",bad,400)
    assert get(s,label)["state"]=="reading"
    proposal=call(s.data,route,scope,"POST",body)["choices"][0]["message"]["tool_calls"][0]
    change=json.loads(proposal["function"]["arguments"])
    assert change=={"path":path,"old":"pending\n","new":"ready\n"}
    assert get(s,label)["state"]=="checking"
    if granted:
        assert notes[path]==change["old"]
        notes[path]=change["new"]
        writes+=1
    report={"model":"demo-b","messages":[{"role":"tool","tool_call_id":proposal["id"],
            "content":"ok" if granted else "denied","is_error":not granted}],"stream":granted}
    if not granted:
        call(s.data,route,scope,"POST",report)
        assert get(s,label)["state"]=="refused" and writes==0 and notes[path]=="pending\n"
        return
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=5)
    conn.request("POST",route,json.dumps(report),scope|{"Content-Type":"application/json"})
    try:conn.getresponse().read()
    except http.client.IncompleteRead as e:
        partial=e.partial
        assert b"Change saved" in partial
    else:raise AssertionError("lost confirmation was not interrupted")
    finally:conn.close()
    assert get(s,label)["state"]=="interrupted"
    call(s.data,route,scope,"POST",report,409)
    completed=chat(s,label,"Verify the saved change")
    assert not completed["choices"][0]["message"].get("tool_calls")
    check=get(s,label)
    assert check["awaiting_verification"] and "effect_verified" not in check["history"]
    assert notes=={"src/status.txt":"ready\n"} and writes==1
    done=manage(s,check,"verify",assert_state="interrupted")
    assert done["state"]=="done" and "effect_verified" in done["history"]
    manage(s,check,"verify",409)
    return (read,proposal,partial,completed,done,notes,writes)


def fixture(wait=100,ttl=120):
    return {"schema":"antigem.rules/v1","id":"states","revision":1,"on_miss":"fail",
            "session":{"initial":"new","states":{"new":{"wait_ms":wait,"expect":["begin"]},
                       "started":{"set":{"n":1},"expect":["again"]}},"metadata_key":"session_id",
                       "history":10,"ttl_seconds":ttl,"max_turns":4},
            "rules":[{"id":"begin","priority":9,"state":"new","actions":[{"text":"original"},{"finish":"stop"}],
                      "transition":{"at":"response_finished","to":"started"}},
                     {"id":"again","priority":7,"state":"started","when":{"field":"vars.n","eq":1},
                      "actions":[{"text":"continue"},{"finish":"stop"}]}]}


def pending(s,label):
    for i in range(100):
        if any(r["run"]==label and r["pending"] for r in all_runs(s)):return
        time.sleep(.01)
    raise AssertionError("missing pending reservation")


def sessions(s):
    with concurrent.futures.ThreadPoolExecutor() as pool:
        first=pool.submit(chat,s,"race","PRIVATE_MARKER")
        pending(s,"race")
        assert chat(s,"race",status=409)["error"]["code"]=="turn_in_progress"
        assert first.result()["choices"][0]["message"]["content"]=="original"
    native="/openai/v1/responses"
    item=call(s.data,native,s.test|{"x-mock-run":"reference"},"POST",{"model":"demo-a","input":"hi","store":True})
    previous={"model":"demo-a","input":"follow","previous_response_id":item["id"]}
    call(s.data,native,s.test|{"x-mock-run":"other"},"POST",previous,409)
    assert call(s.data,native,s.test,"POST",previous)["output"][0]["content"][0]["text"]=="continue"
    call(s.data,native,s.test,"POST",previous,409)
    assert get(s,"reference")["turn"]==2
    root=get(s,"race")
    assert root["turn"]==root["version"]==1 and root["state"]=="started"
    manage(s,root,"assert",409,assert_state="new")
    manage(s,root,"assert",assert_state="started")
    checkpoint=manage(s,root,"checkpoint")
    branch=manage(s,checkpoint,"fork",target="split")
    assert branch["turn"]==1
    chat(s,"split",extra={"x-mock-version":"1","x-mock-operation":"once"})
    chat(s,"split",extra={"x-mock-version":"1"},status=409)
    chat(s,"split",extra={"x-mock-operation":"once"},status=409)
    assert get(s,"split")["turn"]==2 and get(s,"race")["turn"]==1
    chat(s,"race",extra={"x-mock-actor":"child"})
    assert get(s,"race","child")["turn"]==1
    key=s.issue(ttl_seconds=60)
    chat(s,"race",key=bearer(key["test"]))
    manage(s,root,"reset")
    assert get(s,"race",key=key["id"])["turn"]==1
    call(s.data,route,s.test,"POST",{"model":"demo-b","metadata":{"session_id":"meta"},
                                    "messages":[{"role":"user","content":"hi"}]})
    assert get(s,"meta")["turn"]==1
    new=fixture()
    new["revision"]=2
    new["rules"][1]["actions"][0]["text"]="updated"
    call(s.control,"/control/v1/scenario",s.owner,"POST",{"expected":1,"scenario":new})
    assert chat(s,"split")["choices"][0]["message"]["content"]=="continue"
    chat(s,"fresh")
    assert chat(s,"fresh")["choices"][0]["message"]["content"]=="updated"
    chat(s,"split")
    assert chat(s,"split",status=409)["error"]["code"]=="turn_limit"


def recovery(work):
    path=work/"flow.json"
    db=work/"ledger.sqlite"
    path.write_text(json.dumps(fixture(300)))
    with sqlite3.connect(db) as c:
        c.executescript("CREATE TABLE runs(id TEXT PRIMARY KEY,data BLOB NOT NULL); PRAGMA user_version=1;")
    db.chmod(0o600)
    launch=["--scenario",str(path),"--state",str(db)]
    with Server(exe,*launch) as s:
        backup=db.with_suffix(".v1-backup")
        assert backup.exists()
        with sqlite3.connect(backup) as c:assert c.execute("PRAGMA user_version").fetchone()==(1,)
        result=subprocess.run([exe,"serve",*launch],capture_output=True,timeout=5)
        assert result.returncode==2 and result.stderr==b"session_store_in_use\n"
        chat(s,"safe","PRIVATE_MARKER")
        with concurrent.futures.ThreadPoolExecutor() as pool:
            first=pool.submit(chat,s,"lost","PRIVATE_MARKER")
            pending(s,"lost")
            s.proc.kill();s.proc.wait()
            try:first.result()
            except (OSError,http.client.HTTPException):pass
            else:raise AssertionError("request escaped interruption")
    assert b"PRIVATE_MARKER" not in db.read_bytes()
    with Server(exe,*launch) as s:
        previous=all_runs(s)
        assert all(item["detached"] for item in previous)
        lost_run=next(r for r in previous if r["run"]=="lost")
        assert lost_run["indeterminate"] and not lost_run["pending"]
        chat(s,"lost",status=409)
        manage(s,lost_run,"attach",key_id=1)
        assert chat(s,"lost",status=409)["error"]["code"]=="indeterminate"
        safe=next(r for r in previous if r["run"]=="safe")
        manage(s,safe,"attach",key_id=1)
        assert chat(s,"safe")["choices"][0]["message"]["content"]=="continue"
        s.shutdown()
    with sqlite3.connect(db) as c:c.execute("PRAGMA user_version=99")
    before=db.read_bytes()
    result=subprocess.run([exe,"serve",*launch],capture_output=True,timeout=5)
    assert result.returncode==2 and result.stderr==b"newer_session_store\n" and db.read_bytes()==before


if __name__=="__main__":
    with Server(exe,"--scenario",lost) as s:
        synthetic(s,True)
        synthetic(s,False)
        s.shutdown()
    with tempfile.TemporaryDirectory() as temp:
        work=Path(temp)
        path=work/"test.json"
        path.write_text(json.dumps(fixture(450)))
        with Server(exe,"--scenario",str(path)) as s:
            sessions(s)
            s.shutdown()
        path.write_text(json.dumps(fixture(0,1)))
        with Server(exe,"--scenario",str(path)) as s:
            chat(s,"ephemeral")
            time.sleep(1.2)
            assert not all_runs(s)
            s.shutdown()
        recovery(work)
    print("M16: isolated keys, lost confirmation, race, stale turns, fork, expiry and restart passed")
