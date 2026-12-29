"""A separate synthetic coordinator. No dispatch can invoke a local program."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
from urllib.parse import urlsplit
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from server import Server, call, bearer
from chat import chat_path
from tools import tool

exe=str(Path(sys.argv[1]).resolve())
owner="/control/v1/toolbox"
peer="/tools/v1/dispatch"
fixture=json.loads(Path("examples/toolbox.json").read_text())
tags={"x-mock-run":"task","x-mock-actor":"writer"}


def control(s,action,status=200,**attrs):
    return call(s.control,owner,s.owner,"POST",dict(action=action,**attrs),status)


def cmd(s,action,status=200,headers=None,**attrs):
    return call(s.data,peer,headers if headers is not None else s.test|tags,"POST",dict(action=action,**attrs),status)


def tick(s,op="advance",**opts):
    path="/control/v1/clock"
    n=call(s.control,path,s.owner)["revision"]
    return call(s.control,path,s.owner,"POST",dict(id=f"move{n}",expected=n,op=op,**opts))


def propose(s,offer,ident,name,args,status=200,headers=None,**extra):
    item=dict(offer=offer,turn=1,revision=1,call_id=ident,tool=name,arguments=args,**extra)
    return cmd(s,"propose",status,headers,request=item)


def decide(s,job,allow=True,status=200):
    return control(s,"decide",status,target=job["target"],binding=job["binding"],allow=allow)


def native(s):
    # Offer a schema from the local registry to the provider. Its complete
    # calls become proposals and execution is a separate, explicit step.
    offer=cmd(s,"discover")
    note=next(v for v in offer["tools"] if v["name"]=="read_note")
    assert note["arguments"]==tool["function"]["parameters"]
    body={"model":"demo-b","messages":[{"role":"user","content":"Notes"}],"tools":[tool]}
    headers=s.test|tags|{"x-mock-tool-offer":str(offer["offer"])}
    call(s.data,chat_path,headers|{"x-mock-actor":"other"},"POST",body,400)
    call(s.data,chat_path,headers,"POST",body|{"messages":[{"role":"user","content":"Bad"}]},400)
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=5)
    truncated=body|{"messages":[{"role":"user","content":"Truncate"}],"stream":True}
    conn.request("POST",chat_path,json.dumps(truncated),headers|{"Content-Type":"application/json"})
    try:conn.getresponse().read()
    except http.client.IncompleteRead as e:assert b"tool_calls" in e.partial
    else:raise AssertionError("truncation not detected")
    finally:conn.close()
    assert not call(s.control,owner,s.owner)["calls"]
    res=call(s.data,chat_path,headers,"POST",body)
    calls=res["choices"][0]["message"]["tool_calls"]
    assert len(calls)==2
    messages=[]
    for i,c in enumerate(calls):
        assert json.loads(c["function"]["arguments"])=={"id":12+i}
        trace=cmd(s,"poll",call_id=c["id"])
        assert trace["provider_request"]>0 and trace["stage"]=="granted"
        v=cmd(s,"invoke",call_id=c["id"])
        receipt=v["receipt"]
        assert receipt["synthetic"] and receipt["ok"]
        assert receipt["content"]=={"text":("First" if i==0 else "Second")+" note"}
        assert receipt["digest"]==hashlib.sha256(json.dumps(receipt["content"],separators=(",",":")).encode()).hexdigest()
        messages.append({"role":"tool","name":"read_note","tool_call_id":c["id"],"content":json.dumps(receipt["content"])})
    answer={"model":"demo-b","messages":messages}
    wrong=deepcopy(answer)
    wrong["messages"][1]["content"]=wrong["messages"][0]["content"]
    call(s.data,chat_path,s.test|tags,"POST",wrong,409)
    assert not cmd(s,"poll",call_id=calls[0]["id"])["returned"]
    call(s.data,chat_path,s.test|tags|{"x-mock-actor":"other"},"POST",answer,403)
    assert call(s.data,chat_path,s.test|tags,"POST",answer)["choices"][0]["message"]["content"]=="Both receipts arrived."
    for c in calls:
        trace=cmd(s,"poll",call_id=c["id"])
        assert trace["returned"]==trace["receipt"]["digest"] and trace["events"][-1]["stage"]=="returned"
    call(s.data,chat_path,s.test|tags,"POST",answer,409)


def check(s):
    call(s.control,owner,s.test,expected=401)
    call(s.data,peer,s.owner,"POST",{},401)
    viewer=bearer(call(s.control,"/control/v1/viewers",s.owner,"POST",{"action":"create","seconds":60},201)["viewer"])
    call(s.control,owner,viewer,expected=403)
    cmd(s,"discover",400,s.test)
    cmd(s,"discover",404)
    assert control(s,"example")==fixture
    broken=deepcopy(fixture)
    broken["tools"][0]["handler"]["command"]="forbidden"
    control(s,"install",400,inventory=broken,expected=0)
    control(s,"install",inventory=fixture,expected=0)
    assert control(s,"source")["revision"]==1
    control(s,"install",409,inventory=fixture,expected=0)
    limited=bearer(s.issue(ttl_seconds=60,scopes=["generate"])["test"])|tags
    cmd(s,"discover",403,limited)
    call(s.data,chat_path,limited|{"x-mock-tool-offer":"1"},"POST",{},403)
    native(s)
    for mode,expected in [("notes","Both receipts arrived."),("hosted","hosted_progress")]:
        demo=subprocess.run([sys.executable,"-B","examples/tool_client.py",mode],input=json.dumps(s.info|{"credentials":str(s.path)})+"\n",text=True,capture_output=True,timeout=9)
        assert demo.returncode==0 and expected in demo.stdout and "mock-test-" not in demo.stdout
    tick(s,"pause")
    offer=cmd(s,"discover")["offer"]
    other=bearer(s.issue(ttl_seconds=60,scopes=["tools"])["test"])|tags
    call(s.data,chat_path,other,"POST",{},403)
    mine=cmd(s,"discover",headers=other)["offer"]
    propose(s,mine,"reuse","search",{"query":"x"},409)
    propose(s,offer,"bad","search",{"query":"SECRET_SENTINEL"},400)
    propose(s,offer,"bad","search",{"query":1},400)
    propose(s,offer,"bad","search",{"query":"x","extra":1},400)
    short=cmd(s,"discover",ttl_ms=5)["offer"]
    tick(s,ms=5)
    propose(s,short,"late","http_get",{"resource":"orders"},409)
    hidden=s.test|tags|{"x-mock-actor":"reader"}
    seen=cmd(s,"discover",headers=hidden)
    assert "file_issue" not in {t["name"]for t in seen["tools"]}
    propose(s,seen["offer"],"denied","issue",{"title":"x"},403,hidden)
    lookup=propose(s,offer,"http","http_get",{"resource":"orders"})
    assert "arguments" not in lookup
    with ThreadPoolExecutor(max_workers=4)as pool:
        receipts=list(pool.map(lambda _:cmd(s,"invoke",call_id="http")["receipt"],range(4)))
    r=receipts[0]
    assert all(result==r for result in receipts)
    assert r["content"]=={"body":"ready","status":200}
    assert r==cmd(s,"invoke",call_id="http")["receipt"]
    cmd(s,"return",409,call_id="http",content=r["content"],result_id="fake")
    cmd(s,"poll",404,other,call_id="http")
    cmd(s,"poll",404,hidden,call_id="http")
    delivered=dict(call_id="http",content=r["content"],result_id=r["result_id"])
    assert cmd(s,"return",**delivered)==cmd(s,"return",**delivered)
    propose(s,offer,"http","http_get",{"resource":"events"},409)
    propose(s,offer,"fast","find",{"query":"local"})
    cmd(s,"invoke",call_id="fast")
    tick(s,ms=50)
    partial=cmd(s,"poll",call_id="fast")
    assert partial["events"][-1]["stage"]=="hosted_progress" and not partial["receipt"]
    cmd(s,"cancel",call_id="fast")
    tick(s,ms=500)
    assert cmd(s,"poll",call_id="fast")["stage"]=="canceled"
    propose(s,offer,"timeout","search",{"query":"slow"},timeout_ms=10)
    cmd(s,"invoke",call_id="timeout")
    tick(s,ms=10)
    assert cmd(s,"poll",call_id="timeout")["stage"]=="timed_out"
    for i in [1,2]:
        j=propose(s,offer,f"issue{i}","issue",{"title":"Fix the fixture"})
        assert j["stage"]=="approval"
        cmd(s,"decide",400,target=j["target"],binding=j["binding"],allow=True)
        cmd(s,"invoke",403,call_id=f"issue{i}")
        control(s,"decide",403,target=j["target"],binding="changed",allow=True)
        decide(s,j)
        assert decide(s,j)["stage"]=="granted"
        decide(s,j,False,409)
        v=cmd(s,"invoke",call_id=f"issue{i}")
        assert v["attempt"]==i and v["verified"]==(i==2) and v["receipt"]["ok"]==(i==2)
    j=propose(s,offer,"client","client_edit",{"note":"sample"})
    decide(s,j)
    cmd(s,"invoke",call_id="client")
    reported=cmd(s,"return",call_id="client",content={"ok":True})
    assert not reported["verified"] and not reported["receipt"] and reported["observation"]=="unknown"
    cmd(s,"return",409,call_id="client",content={"ok":False})
    delegated(s)
    shortlived=s.issue(ttl_seconds=30,scopes=["tools"])
    session=bearer(shortlived["test"])|tags
    offered=cmd(s,"discover",headers=session)
    j=propose(s,offered["offer"],"revoke","search",{"query":"local"},headers=session)
    cmd(s,"invoke",headers=session,call_id="revoke")
    call(s.control,f"/control/v1/keys/{shortlived['id']}",s.owner,"DELETE")
    tick(s,ms=500)
    canceled=control(s,"inspect",target=j["target"])
    assert canceled["stage"]=="revoked" and canceled["receipt"] is None
    cmd(s,"poll",401,session,call_id="revoke")
    ambiguous=propose(s,offer,"stock","inventory",{"sku":"B1"})
    decide(s,ambiguous)
    cmd(s,"invoke",504,call_id="stock")
    assert cmd(s,"poll",call_id="stock")["stage"]=="unknown"
    control(s,"disable",expected=1,name="reserve_stock")
    assert not cmd(s,"invoke",call_id="stock")["receipt"]
    proof=control(s,"reconcile",target=ambiguous["target"],binding=ambiguous["binding"])
    assert proof["receipt"]["content"]=={"reserved":"B1"} and proof["attempt"]==1
    assert cmd(s,"invoke",call_id="stock")["receipt"]==proof["receipt"]
    propose(s,cmd(s,"discover")["offer"],"off","inventory",{"sku":"B1"},403)
    assert "SECRET_SENTINEL" not in json.dumps(call(s.control,owner,s.owner))
    s.shutdown()

def delegated(s):
    # Real coordinator passes a denied calendar decision into a two-actor
    # summarized history, restores a checkpoint and rejects a duplicate write.
    child=s.test|tags|{"x-mock-actor":"assistant"}
    offer=cmd(s,"discover",headers=child)
    job=propose(s,offer["offer"],"meeting","calendar",{"title":"Review"},headers=child)
    denied=decide(s,job,False)
    assert denied["stage"]=="denied"
    cmd(s,"invoke",403,child,call_id="meeting")
    cmd(s,"poll",404,call_id="meeting")
    step=cmd(s,"poll",headers=child,call_id="meeting")
    assert step["attempt"] is None and step["receipt"] is None
    rules=[dict(id="ok",catch_all=True,priority=0,actions=[{"text":"ok"},{"finish":"stop"}])]
    doc={"schema":"antigem.rules/v1","id":"delegated","revision":1,"on_miss":"demo","limits":{"turns":16},
         "rules":rules,"driver":{"model":"demo-a","actors":["writer","assistant"],
         "history":{"strategy":"summary","maximum_messages":5,"refresh_every":2},
         "repeat":{"times":16,"index":"turn","user":{"every":1,"then":"Update ${turn}","otherwise":"Continue"}},
         "checkpoint":{"every_turns":4,"keep":3},"steps":[]}}
    steps=doc["driver"]["steps"]
    for start,probe,value,hidden in [(1,15,"assigned","denied"),(2,16,step["stage"],"assigned")]:
        steps.extend([{"at":start,"fact":{"key":"job","value":value,"expected_revision":0}},
                      {"at":probe,"user":"Status","probe":"job","expect_included":True,"expect_reply":value}])
        rules.append({"id":value,"priority":4,"when":{"all":[{"field":"last_user.text","eq":"Status"},
            {"field":"messages[*].text","select":"any","contains":f"[fact:job={value}]"},
            {"not":{"field":"messages[*].text","select":"any","contains":f"[fact:job={hidden}]"}}]},
            "actions":[{"text":value},{"finish":"stop"}]})
    steps.sort(key=lambda v:v["at"])
    with tempfile.TemporaryDirectory()as temp:
        src=Path(temp)/"task.json"
        db=Path(temp)/"view.db"
        src.write_text(json.dumps(doc))
        def run(*args):
            return json.loads(subprocess.check_output([exe,"run",src,*args],timeout=12))
        direct=run()
        run("--journal",db,"--until","8")
        restored=run("--resume","8","--journal",db)
        assert restored["digest"]==direct["digest"] and restored["counts"]["probes"]==2
        assert restored["counts"]["tool_effects"]==0
    assert decide(s,job,False)==denied
    decide(s,job,True,409)


if __name__=="__main__":
    with Server(exe,"--scenario",str(Path("examples/tools.yaml").resolve())) as s:
        check(s)
    print("M28: real provider loop, scoped tools, approval, synthetic progress, receipt correlation, L06–L07 delegation and denial passed")
