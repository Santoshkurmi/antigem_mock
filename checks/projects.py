"""Exercise real local clients on two in-memory projects with identical paths."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from server import Server,call,bearer

exe=str(Path(sys.argv[1]).resolve())
fixture=Path("examples/project.json")
script=Path("examples/project-steps.json")
spec=json.loads(fixture.read_text())
steps=json.loads(script.read_text())["steps"]
control="/control/v1/projects"
data="/tools/v1/project"
path="src/price.ts"


def admin(s,action,status=200,**fields):
    return call(s.control,control,s.owner,"POST",dict(action=action,**fields),status)


def owner(s,key,op,status=200,**fields):
    return admin(s,"apply",status,key=key,request=dict(op=op,**fields))


def send(s,headers,op,status=200,**fields):
    return call(s.data,data,headers,"POST",dict(op=op,**fields),status)


def cli(*args,success=True):
    p=subprocess.run([exe,"project",*args],capture_output=True,timeout=6)
    assert (p.returncode==0)==success,(p.returncode,p.stderr[:72])
    if success:return json.loads(p.stdout)


def create(name,text):
    return {"kind":"create","path":name,"content":{"kind":"text","text":text}}


def verify(s,tmp):
    call(s.control,control,s.test,expected=401)
    viewer=bearer(call(s.control,"/control/v1/viewers",s.owner,"POST",{"action":"create","seconds":60},201)["viewer"])
    call(s.control,control,viewer,expected=403)
    assert admin(s,"example")==spec
    first={"key_id":s.keys["id"],"run":"test"}
    second=s.issue(ttl_seconds=300,scopes=["tools"])
    second_key=first|{"key_id":second["id"]}
    tags={"x-mock-run":"test","x-mock-actor":"developer"}
    a,b=s.test|tags,bearer(second["test"])|tags
    for key in [first,second_key]:
        assert admin(s,"open",key=key,fixture=spec)["revision"]==1
    assert len(call(s.control,control,s.owner)["projects"])==2
    assert send(s,a,"view")==cli("inspect",fixture)
    send(s,a|{"x-mock-run":"other"},"view",404)
    send(s,bearer(s.issue(ttl_seconds=30,scopes=["generate"])["test"])|tags,"view",403)
    send(s,s.test,"view",400)
    send(s,a,"export",403)
    send(s,a|{"x-mock-actor":"reader"},"edit",403,id="x",expected=1,change=create("x","x"))
    send(s,a,"edit",403,id="x",expected=1,change={"kind":"restore","name":"initial"})
    send(s,a,"read",400,path="../file")
    send(s,a,"command",404,name="unlisted")
    first_list=send(s,a,"list",limit=1)
    assert len(first_list["items"])==1 and first_list["next"]==1 and first_list["partial"]
    assert not send(s,a,"list",offset=1)["partial"]
    assert send(s,a,"read",path="badge.bin",offset=2,limit=2)["octets"]==[165,4]
    original=send(s,a,"read",path=path)
    assert send(s,a,"search",query="a - b")["items"][0]["path"]==path
    report=cli("run",fixture,script)
    for n,op in enumerate(steps):
        actual=send(s,a,**op)
        if op["op"]=="edit":
            assert actual["actor"]=="developer" and actual["after"]==report["events"][n]["after"]
        else:assert actual==report["events"][n]
    assert report["events"][1]["output"]["exit"]==1
    for r in [report["events"][4],report["events"][7]]:
        assert r["simulated"] and r["synthetic"] and not r["process_started"] and r["output"]["exit"]==0
    diff=owner(s,first,"export")
    assert diff==report["diff"]==cli("run",fixture,script,"--diff")
    assert diff["checksum"]=="7bb55eb98989719a6badda44c0847af2c8faa3f91ac089014a2dade870191340"
    assert admin(s,"verify",fixture=spec,diff=diff)["verified"]
    dst=tmp/"diff.json"
    dst.write_text(json.dumps(diff))
    assert cli("verify",fixture,dst)["work"]==diff["work"]
    corrupt=deepcopy(diff)
    corrupt["changes"][0]["staged"]["content"]["text"]="different"
    dst.write_text(json.dumps(corrupt))
    cli("verify",fixture,dst,success=False)
    admin(s,"verify",400,fixture=spec,diff=corrupt)
    assert send(s,b,"read",path=path)==original
    # Rollback does not rewind monotonic revisions or erase operation receipts.
    assert owner(s,first,"edit",id="reset",expected=4,change={"kind":"restore","name":"before"})["revision"]==5
    assert send(s,a,"read",path=path)["text"]==original["text"]
    assert not send(s,a,"status")["changes"]
    assert send(s,a,**steps[3])["revision"]==3
    assert send(s,a,"view")["revision"]==5
    assert send(s,b,"view")["revision"]==1

    def race(index):
        change=steps[3]["change"]|{"text":"a + b" if index else "a * b"}
        who=a|{"x-mock-actor":"assistant" if index else "developer"}
        try:return send(s,who,"edit",id=f"race{index}",expected=5,change=change)
        except AssertionError as e:
            assert e.args[0][1]==409
            return None
    with ThreadPoolExecutor(max_workers=2) as pool:
        result=list(pool.map(race,[0,1]))
    assert sum(r is not None for r in result)==1 and send(s,a,"view")["revision"]==6
    send(s,a,"edit",409,id="stale",expected=6,change=steps[3]["change"])
    current=send(s,a,"read",path=path)
    change={"kind":"permissions","path":path,"before":current["digest"],"mode":{"available":False}}
    send(s,a,"edit",403,id="chmod",expected=6,change=change)
    owner(s,first,"edit",id="chmod",expected=6,change=change)
    send(s,a,"read",503,path=path)
    assert send(s,a,"list",path="src")["skipped"]==1
    owner(s,first,"edit",id="fix",expected=7,change={"kind":"restore","name":"before"})
    effect=dict(id="lost",expected=8,change=create("src/receipt.txt","only once"),lose_reply=True)
    send(s,a,"edit",504,**effect)
    receipt=send(s,a,"receipt",id="lost")
    assert receipt==send(s,a,"edit",**effect) and receipt["revision"]==9
    send(s,a,"edit",409,**(effect|{"expected":9}))
    send(s,b,"receipt",404,id="lost")
    send(s,a|{"x-mock-actor":"assistant"},"receipt",404,id="lost")
    assert send(s,a,"view")["revision"]==9
    admin(s,"discard",409,key=first,expected=8)
    admin(s,"discard",key=first,expected=9)
    send(s,a,"view",404)
    admin(s,"open",409,key=first,fixture=spec)
    assert send(s,b,"read",path=path)==original and send(s,b,"view")["receipts"]==0
    admin(s,"discard",key=second_key,expected=1)
    assert not call(s.control,control,s.owner)["projects"]


def trace_check(s):
    # Negative control for the file syscall observer in offline.sh.
    try:os.stat(Path(s.temp.name)/"observer-control-m29")
    except FileNotFoundError:pass
    key={"key_id":s.keys["id"],"run":"probe"}
    admin(s,"open",key=key,fixture=spec)
    marker="src/virtual-marker-m29.txt"
    headers=s.test|{"x-mock-run":"probe","x-mock-actor":"developer"}
    send(s,headers,"edit",id="one",expected=1,change=create(marker,"In memory"))
    assert send(s,headers,"read",path=marker)["text"]=="In memory"
    send(s,headers,"search",query="In memory")
    send(s,headers,"command",name="build")
    assert owner(s,key,"export")["changes"][0]["path"]==marker
    admin(s,"discard",key=key,expected=2)


with Server(exe) as server,tempfile.TemporaryDirectory() as td:
    if sys.argv[2:]==["--paths"]:
        trace_check(server)
    else:
        verify(server,Path(td))
        print("M29: two tenants, staged test, lost receipt, concurrent writes, runtime permission changes, restore and independently verified diff passed")
    server.shutdown()
