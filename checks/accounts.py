"""Black-box ledger and synthetic issuer. All test identities are ephemeral."""
import concurrent.futures
import http.client
import json
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlsplit,urlencode
from server import Server,call,bearer
from faults import connect,lost,activate,hello,chat_path

exe=str(Path(sys.argv[1]).resolve())
scenario=str(Path("examples/preview.yaml").resolve())
account=json.loads(Path("examples/account.json").read_text())
ledger="/control/v1/ledger"
issuer="/control/v1/oauth"
clock="/control/v1/clock"
device_grant="urn:ietf:params:oauth:grant-type:device_code"


def view(s):
    info=call(s.control,ledger,s.owner)
    assert info["virtual"] and not info["storage_failed"]
    return info["ledger"]


def change(s,action,code=200,**data):
    return call(s.control,ledger,s.owner,"POST",dict(expected=view(s)["revision"],action=action,**data),code)


def control(s,op,**args):
    current=call(s.control,clock,s.owner)["revision"]
    return call(s.control,clock,s.owner,"POST",dict(id=f"c{current}",expected=current,op=op,**args))


def advance(s,ms):
    return control(s,"advance",ms=ms)


def options(limits=None,**other):
    return {"usage":{"kind":"fixed","input":2,"output":2},"prices":{"openai/demo-a":{"input":1,"output":1}},
        "limits":{"window_ms":1000,**(limits or {})},**other}


def attach(s,name,key=1,policy=None):
    change(s,"account",name=name,key_id=key,policy=policy or options())


def post(s,auth=None,code=200,body=None):
    return call(s.data,chat_path,auth or s.test,"POST",body or hello,code)


def settled(s):
    for _ in range(100):
        current=view(s)
        if not current["pending"]:return current["transactions"][-1]
        time.sleep(.01)
    raise AssertionError("unsettled reservation")


def cache(s):
    control(s,"pause")
    call(s.control,ledger,s.test,expected=401)
    call(s.control,ledger,s.owner,"POST",account)
    call(s.control,ledger,s.owner,"POST",account,409)
    second=s.issue(label="other",ttl_seconds=60)
    attach(s,"other",second["id"],account["policy"])
    key=bearer(second["test"])
    assert post(s)["usage"]["completion_tokens"]==4
    first=settled(s)
    assert first["fixture_usage"]==[3,4] and first["input"]==12 and first["output"]==3
    assert (first["reserved"],first["cost"],first["released"],first["write"])==(71,51,20,12)
    post(s,body=hello|{"messages":hello["messages"]+[{"role":"user","content":"another"}]})
    assert settled(s)["cost"]==27 and settled(s)["read"]==12
    post(s,body=hello|{"messages":[{"role":"user","content":"Hella"}]})
    assert settled(s)["write"]==12
    post(s,body=hello|{"model":"demo-b"})
    assert settled(s)["write"]==12
    post(s,key)
    assert settled(s)["write"]==12
    post(s,key)
    assert settled(s)["read"]==12
    post(s)
    assert settled(s)["read"]==12
    change(s,"invalidate",account="qa")
    post(s,key)
    assert settled(s)["read"]==12
    post(s)
    assert settled(s)["write"]==12
    advance(s,4999)
    post(s)
    assert settled(s)["read"]==12
    advance(s,1)
    post(s)
    assert settled(s)["write"]==12
    activate(s,"throttle")
    post(s,code=429)
    bill=settled(s)
    assert bill["charge"]=="input" and bill["output"]==0 and bill["cost"]==12
    activate(s)
    post(s,s.test|{"x-mock-attempt":"2"})
    assert settled(s)["work"]=="retry"
    before=view(s)["accounts"]["other"]
    change(s,"reset",account="qa")
    now=view(s)
    assert now["accounts"]["other"]==before and now["accounts"]["qa"]["spent"]==0
    assert all(row["account"]=="other" for row in now["transactions"])
    assert "Hello" not in json.dumps(now) and s.keys["test"] not in json.dumps(now)
    post(s,key)
    assert settled(s)["write"]==12
    shared=s.issue(ttl_seconds=50)
    change(s,"attach",account="other",key_id=shared["id"])
    post(s,bearer(shared["test"]))
    assert settled(s)["write"]==12
    post(s,key)
    assert settled(s)["read"]==12
    third=s.issue(ttl_seconds=50)
    attach(s,"unpriced",third["id"],options(prices={}))
    assert post(s,bearer(third["test"]),409)["error"]["code"]=="unpriced_model"
    assert view(s)["accounts"]["unpriced"]["requests"]==0


def budget(s):
    control(s,"pause")
    change(s,"group",name="family",limits={"window_ms":1000,"budget":4,"refill":{"every_ms":50,"credits":2}})
    child=s.issue(ttl_seconds=60,label="child")
    rule=options(group="family")
    attach(s,"parent",1,rule)
    attach(s,"child",child["id"],rule)
    auth=bearer(child["test"])|{"x-mock-work":"child"}
    barrier=threading.Barrier(2)
    def race(key):
        barrier.wait(2)
        conn=connect(s,extra=key)
        try:
            r=conn.getresponse()
            data=json.loads(r.read())
            if r.status==429:assert data["error"]["code"]=="budget_limit"
            return r.status
        finally:conn.close()
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        assert sorted(pool.map(race,[s.test,auth]))==[200,429]
    current=view(s)
    assert current["groups"]["family"]["spent"]==4
    assert sum(v["requests"] for v in current["accounts"].values())==1
    advance(s,99)
    post(s,auth,429)
    advance(s,1)
    post(s,auth)
    assert settled(s)["work"]=="child"
    advance(s,100)
    job=change(s,"reserve",account="parent",model="openai/demo-a",estimate=0,work="background")["reservation"]
    post(s,auth,429)
    change(s,"reset",409,account="parent")
    change(s,"settle",id=job,outcome="canceled",body_bytes=0)
    assert settled(s)["released"]==4
    post(s,auth)
    change(s,"settle",400,id=job,outcome="success",body_bytes=0)
    advance(s,100)
    hold=change(s,"reserve",account="child",model="openai/demo-a",estimate=0,work="child")["reservation"]
    change(s,"settle",id=hold,outcome="success",body_bytes=20)
    assert view(s)["groups"]["family"]["spent"]==16
    assert view(s)["groups"]["family"]["held"]==0


def pressure(s):
    control(s,"pause")
    attach(s,"one",policy=options({"requests":1,"tokens":4}))
    post(s)
    assert post(s,code=429)["error"]["code"]=="request_limit"
    advance(s,999)
    post(s,code=429)
    advance(s,1)
    post(s)
    two=s.issue(ttl_seconds=60)
    attach(s,"tokens",two["id"],options({"tokens":7}))
    post(s,bearer(two["test"]))
    assert post(s,bearer(two["test"]),429)["error"]["code"]=="token_limit"
    third=s.issue(ttl_seconds=60)
    attach(s,"estimate",third["id"],options(usage={"kind":"wire_v1","reserve_output":512}))
    conn=connect(s,extra=bearer(third["test"]))
    try:
        raw=conn.getresponse().read()
    finally:conn.close()
    tx=settled(s)
    assert tx["output"]==(len(raw)+3)//4 and tx["released"]==512-tx["output"]
    assert tx["body_bytes"]==len(raw)
    small=s.issue(ttl_seconds=60)
    attach(s,"tiny",small["id"],options(usage={"kind":"wire_v1","reserve_output":1}))
    c=connect(s,extra=bearer(small["test"]))
    try:
        try:c.getresponse().read()
        except (http.client.RemoteDisconnected,http.client.IncompleteRead,ConnectionResetError):pass
        else:raise AssertionError("estimate limit did not stop output")
    finally:c.close()
    assert settled(s)["outcome"]=="output_limit"


def form(s,route,fields,code=200):
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=4)
    try:
        conn.request("POST","/oauth/"+route,urlencode(fields),{"Content-Type":"application/x-www-form-urlencoded"})
        r=conn.getresponse()
        assert r.status==code,(route,r.status)
        assert r.getheader("cache-control")=="no-store"
        return json.loads(r.read())
    finally:conn.close()


def register(s,flow,**opts):
    return call(s.control,issuer,s.owner,"POST",dict(action="register",identity="tester",provider="openai",
        flow=flow,scopes=["generate","models"],ttl_seconds=30,**opts),201)


def oauth(s):
    control(s,"pause")
    well="/.well-known/oauth-authorization-server"
    call(s.data,well,expected=404)
    call(s.control,issuer,s.test,expected=401)
    cred=register(s,"client_credentials")
    assert call(s.data,well)["issuer"]==s.data
    data={k:v for k,v in cred.items() if k!="scope"}|{"grant_type":"client_credentials"}
    form(s,"token",dict(data,scope="debug"),400)
    form(s,"token",dict(data,client_secret="bad"),400)
    form(s,"token",dict(data,redirect_uri="https://example.invalid"),400)
    r=form(s,"token",dict(data,scope="models"))
    assert r["scope"]=="models" and "refresh_token" not in r
    key=bearer(r["access_token"])
    call(s.data,"/openai/v1/models",key)
    post(s,key,403)
    call(s.control,ledger,key,expected=401)
    assert cred["client_secret"] not in json.dumps(call(s.control,issuer,s.owner))
    form(s,"revoke",dict(data,token=r["access_token"]))
    call(s.data,"/openai/v1/models",key,expected=401)
    device=register(s,"device_code")
    assert device["client_secret"] is None
    client={"client_id":device["client_id"]}
    code=form(s,"device",client)
    token=client|{"grant_type":device_grant,"device_code":code["device_code"]}
    assert form(s,"token",token,400)["error"]=="authorization_pending"
    assert form(s,"token",token,400)["error"]=="slow_down"
    yes={"action":"approve","user_code":code["user_code"]}
    call(s.control,issuer,s.owner,"POST",yes)
    call(s.control,issuer,s.owner,"POST",yes,409)
    advance(s,6000)
    new=form(s,"token",token)
    assert new["token_type"]=="Bearer" and new["refresh_token"]
    post(s,bearer(new["access_token"]))
    form(s,"token",token,400)
    first=client|{"grant_type":"refresh_token","refresh_token":new["refresh_token"],"scope":"generate"}
    replacement=form(s,"token",first)
    post(s,bearer(new["access_token"]),401)
    post(s,bearer(replacement["access_token"]))
    assert form(s,"token",first,400)["error"]=="invalid_grant"
    post(s,bearer(replacement["access_token"]),401)
    pending=form(s,"device",client)
    call(s.control,issuer,s.owner,"POST",dict(action="deny",user_code=pending["user_code"]))
    assert form(s,"token",token|{"device_code":pending["device_code"]},400)["error"]=="access_denied"
    pending=form(s,"device",client)
    advance(s,300000)
    assert form(s,"token",token|{"device_code":pending["device_code"]},400)["error"]=="expired_token"
    call(s.control,issuer,s.owner,"POST",dict(action="remove",**client))


def start_stream(s,headers):
    conn=connect(s,body=hello|{"stream":True},extra=headers)
    r=conn.getresponse()
    assert r.status==200 and r.readline().startswith(b"data:")
    return conn,r


def expiry(s):
    control(s,"pause")
    change(s,"account",name="streamer",policy=options({"streams":1},on_cancel="input"))
    client=register(s,"client_credentials",account="streamer")
    payload=client|{"grant_type":"client_credentials"}
    key=bearer(form(s,"token",payload)["access_token"])
    c,r=start_stream(s,key)
    try:
        assert post(s,key,429,hello|{"stream":True})["error"]["code"]=="stream_limit"
        advance(s,30000)
        try:r.read()
        except http.client.IncompleteRead:pass
        else:raise AssertionError("expired stream survived")
    finally:c.close()
    assert settled(s)["outcome"]=="expired"
    assert view(s)["accounts"]["streamer"]["open_streams"]==0
    post(s,key,401)
    key=bearer(form(s,"token",payload)["access_token"])
    c,r=start_stream(s,key)
    r.close()
    c.close()
    tx=settled(s)
    assert tx["outcome"]=="canceled" and tx["cost"]==2 and tx["released"]==2
    activate(s,"post_success",operation="record")
    lost(s,extra=key|{"x-mock-operation":"record"})
    assert settled(s)["outcome"]=="lost_ack"
    assert view(s)["accounts"]["streamer"]["spent"]==8
    # Immediate revocation interrupts a paused stream without advancing its clock.
    c,r=start_stream(s,key)
    form(s,"revoke",payload|{"token":key["Authorization"].split(" ")[1]})
    try:
        try:r.read()
        except http.client.IncompleteRead:pass
        else:raise AssertionError("revoked stream survived")
    finally:c.close()
    assert settled(s)["outcome"]=="expired"
    assert view(s)["accounts"]["streamer"]["held"]==0


def restart(folder):
    path=folder/"ledger.db"
    with Server(exe,"--ledger",str(path),"--scenario",scenario) as s:
        control(s,"pause")
        attach(s,"locked",policy=options({"budget":4}))
        c,r=start_stream(s,s.test)
        pending=view(s)["pending"]["1"]
        assert not pending["unknown"] and pending["reserved"]==4
        invalid=subprocess.run([exe,"serve","--ledger",path],capture_output=True,timeout=4)
        assert invalid.returncode==2 and b"ledger_busy" in invalid.stderr
        s.proc.kill()
        s.proc.wait(timeout=4)
        r.close()
        c.close()
    assert path.stat().st_mode&0o777==0o600
    with Server(exe,"--ledger",str(path),"--scenario",scenario) as s:
        assert not call(s.control,ledger,s.owner)["bindings"]
        assert view(s)["pending"]["1"]["unknown"]
        change(s,"attach",account="locked",key_id=1)
        post(s,code=429)
        change(s,"reconcile",id=1,commit=False)
        assert settled(s)["released"]==4
        change(s,"reconcile",400,id=1,commit=True)
        post(s)
        assert view(s)["accounts"]["locked"]["spent"]==4
        s.shutdown()
    with Server(exe,"--ledger",str(path),"--scenario",scenario) as s:
        assert view(s)["accounts"]["locked"]["spent"]==4
        assert not view(s)["pending"]
        s.shutdown()
    assert b"mock-test-" not in path.read_bytes() and b"Hello" not in path.read_bytes()
    with sqlite3.connect(path) as db:db.execute("UPDATE journal SET version=2")
    failed=subprocess.run([exe,"serve","--ledger",path],capture_output=True,timeout=4)
    assert failed.returncode==2 and b"ledger_version" in failed.stderr


if __name__=="__main__":
    for test in [cache,budget,pressure,oauth,expiry]:
        with Server(exe,"--scenario",scenario) as s:
            test(s)
            s.shutdown()
    with tempfile.TemporaryDirectory() as tmp:restart(Path(tmp))
    print("M20: quota race, billing, scoped cache, child and job budgets, OAuth, expiry, cancellation and crash reconciliation passed")
