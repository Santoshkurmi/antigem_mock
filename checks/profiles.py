"""An independent, credential-scoped observer for the visual profile editor."""
from copy import deepcopy
from pathlib import Path
import sys
import json

from accounts import options,attach,view,control,advance,change,settled,start_stream
from server import Server,call,bearer
from faults import hello,chat_path

exe=str(Path(sys.argv[1]).resolve())
models="/openai/v1/models"
catalog="/control/v1/catalog"
profile="/control/v1/profiles/preview"


def verify(s):
    get=lambda path,who=None:call(s.control,path,who or s.owner)
    cmd=lambda path,body,code=200:call(s.control,path,s.owner,"POST",body,code)
    data=lambda key,body=hello,code=200:call(s.data,chat_path,key,"POST",body,code)
    control(s,"pause")
    locked=s.issue(label="pinned",pin_catalog=True,ttl_seconds=60)
    key=s.issue(label="qa",ttl_seconds=120,provider="openai",models=["demo-a"])
    auth=bearer(key["test"])
    attach(s,"team",key["id"],options({"budget":16,"requests":4}))
    original=get(catalog)
    edited=deepcopy(original["catalog"])
    new=dict(edited["models"][0],id="extra",aliases=[],output=512)
    edited["models"].append(new)
    before=get("/control/v1/requests")
    visible=lambda i,**options:cmd(profile,{"provider":"openai","model":"extra","prompt":"Hello","key_id":i,
            "catalog":edited,"expected":1,**options})
    check=visible(1)
    assert check["visible"]==3 and check["draft"] and check["decision"]["winner"]=="hello"
    assert visible(key["id"])["blocked"]=="model_not_found"
    assert visible(locked["id"])["pinned"] and visible(locked["id"])["visible"]==2
    assert visible(key["id"],provider="anthropic")["blocked"]=="scope_denied"
    for family in ["anthropic","gemini"]:
        result=visible(1,model="demo-a",provider=family)
        assert result["visible"]==2 and result["decision"]["winner"]=="hello"
    assert get("/control/v1/requests")==before and view(s)["seq"]==0
    call(s.control,profile,auth,"POST",{},401)
    cmd(profile,{"provider":"openai","model":"extra","prompt":"Hello","key_id":1,"expected":0},409)
    # Hold a request from revision 1 open across disable and rollback.
    conn,r=start_stream(s,auth)
    try:
        change(s,"update",409,account="team",policy=options())
        edited["models"][0]["lifecycle"]="retired"
        cmd(catalog+"/activate",{"expected":1,"catalog":edited})
        assert not call(s.data,models,auth)["data"]
        assert data(s.test,dict(hello,model="extra"))["model"]=="extra"
        cmd(catalog+"/rollback",{"expected":2})
        assert get(catalog)["revision"]==3
        assert len(call(s.data,models,auth)["data"])==1
        advance(s,500)
        assert b"local client!" in r.read()
    finally:conn.close()
    assert settled(s)["cost"]==4
    change(s,"update",account="team",policy=options({"budget":24,"requests":4}))
    wallet=view(s)["accounts"]["team"]
    assert (wallet["balance"],wallet["spent"],wallet["requests"])==(20,4,1)
    old=key["id"]
    current={"id":old,"options":{"ttl_seconds":60,"label":"qa","provider":"openai","models":["demo-a"],"scopes":["generate"]}}
    cmd("/control/v1/keys/rotate",dict(current,options={"ttl_seconds":0}),400)
    assert len(call(s.data,models,auth)["data"])==1
    reply=cmd("/control/v1/keys/rotate",current,201)
    cmd("/control/v1/keys/rotate",current,409)
    data(auth,code=401)
    fresh=bearer(reply["test"])
    call(s.data,models,fresh,expected=403)
    assert data(fresh)["choices"][0]["message"]["content"]=="Hello, local client! 🌲"
    assert view(s)["accounts"]["team"]["balance"]==16
    plain=json.dumps([get("/control/v1/keys"),get("/control/v1/requests"),view(s)])
    assert key["test"] not in plain and reply["test"] not in plain
    print("M22: dry and pinned identity previews, held stream through catalog rollback, rotation and retained charges passed")


with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
    verify(s)
    s.shutdown()
