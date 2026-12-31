"""Exercise portable collections against independent real service instances."""
from copy import deepcopy
from base64 import b64encode
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from accounts import control, advance
from server import Server, call
from services import inspect, manage

exe=str(Path(sys.argv[1]).resolve())
api="/control/v1/service-client"
shop=json.loads(Path("examples/service-collection-shop.json").read_text())
checkout=json.loads(Path("examples/service-collection.json").read_text())
inventory=json.loads(Path("examples/service-collection-inventory.json").read_text())
order=["login","create","list","checkout","cleanup","logout"]


def client(s,action,code=200,**args):
    return call(s.control,api,s.owner,"POST",dict(action="client_collection_"+action,**args),code)


def wait(s,job,until=lambda v:v["state"] not in ("running","stopping")):
    for _ in range(450):
        row=client(s,"status",id=job["id"])
        if until(row):
            return row
        time.sleep(.01)
    raise AssertionError("collection did not reach the expected state")


def bind(s):
    return client(s,"bind",service="shop",subject="ada",expected=inspect(s)["revision"],
                  alias="buyer",ttl_seconds=120)["handle"]


def start(s,c,handle=None,env="local",**opts):
    batch=dict(expected=inspect(s)["revision"],collection=c,environment=env,**opts)
    if handle is not None:
        batch["handle"]=handle
    return client(s,"run",batch=batch)


def summary(s,run="main"):
    return manage(s,"data_status",service="shop",tenant="north",run=run)


def proof(s,run):
    request=dict(service="shop",run=run,subject="ada",tenant="north",actor="collection",
                 method="GET",path="/api/orders")
    return manage(s,"data_call",expected=inspect(s)["revision"],request=request)["body"]


def validate(s):
    assert client(s,"template",name="shop")["collection"]==checkout
    check=dict(environment="local",collection=checkout)
    assert client(s,"validate",**check)["sources"]==[dict(product="environment",sku="collection")]
    check["csv"]='product,sku\r\n"red, large",R1\r\n"blue ""trim""",B1'
    assert client(s,"validate",**check)["sources"]==[dict(product="iteration",sku="iteration")]*2
    for csv in ["x,x\n1,2","a,b\nmissing",'a\n"unclosed',"buyer\nother","password\nhello"]:
        client(s,"validate",400,collection=checkout,environment="local",csv=csv)
    client(s,"validate",400,collection=checkout,environment="local",rows=[dict(tag="stale")])
    client(s,"validate",400,collection=checkout,environment="lost")
    for key,bad in [("next","create"),("depends",["list"])]:
        draft=deepcopy(checkout)
        draft["steps"][1][key]=bad
        client(s,"validate",400,collection=draft,environment="local")
    for change in [{"auth":{"kind":"basic","username":"buyer","password":"sensitive"}},
                   {"url":"https://invalid.invalid/"},{"cookies":[["x","private-value"]]},
                   {"headers":[["X-Mock-Run","main"]]},{"key_id":1},
                   {"body":{"kind":"json","value":{"payment":{"secret":"private-value"}}}}]:
        draft=deepcopy(checkout)
        draft["steps"][1]["request"].update(change)
        client(s,"export",400,collection=draft)
    for hidden in [dict(kind="raw",media="application/json",value='{"password":"value"}'),
                   dict(kind="binary",media="application/octet-stream",base64=b64encode(b"PRIVATE_MARKER").decode()),
                   dict(kind="multipart",parts=[dict(name="password",value="opaque")])]:
        blocked=deepcopy(checkout)
        blocked["steps"][1]["request"]["body"]=hidden
        client(s,"export",400,collection=blocked)
    for name in ("Authorization","Cookie","X-Mock-Service-Key"):
        draft=deepcopy(checkout)
        draft["steps"][1]["request"]["headers"]=[[name,"private-value"]]
        client(s,"validate",400,collection=draft,environment="local")
    lost=deepcopy(inventory)
    lost["steps"][0]["request"]["path"]["id"]="{{unset}}"
    client(s,"validate",400,collection=lost,environment="local")
    assert client(s,"list")["jobs"]==[]


def auth_cases(s,handle,env):
    # Pause application time separately from the wall-clock job budget.
    via="/shops/north/buyers/ada/orders"
    c=dict(schema=checkout["schema"],id="authentication",service="shop",binding="buyer",
           environments=checkout["environments"],start="login",steps=[])
    for name,scheme,method,path,status in [
        ("login","basic","POST","/_auth/login",200),("session","cookie","GET",via,200),
        ("expire","bearer","GET",via,401),("refresh","refresh","POST","/_auth/refresh",200),
        ("current","cookie","GET",via,200),("manager","bearer","GET",via.replace("ada","ben"),403),
        ("revoke","bearer","POST","/_auth/logout",200),("stale","bearer","GET",via,401)
    ]:
        if c["steps"]:
            c["steps"][-1]["next"]=name
        c["steps"].append(dict(id=name,auth=scheme,request=dict(method=method,url=path),status=status))
    # The logout clears the local token as well as revoking the application session.
    # The final reference must fail locally without sending a stale credential.
    job=start(s,c,handle,env,interrupt_after="expire")
    paused=wait(s,job)
    assert paused["state"]=="paused" and not paused["reconcile"]
    advance(s,5010)
    resumed=client(s,"resume",id=job["id"],checkpoint=paused["checkpoint"])
    actual=wait(s,resumed)
    assert [r.get("status") for r in actual["results"]]==[200,200,401,200,200,403,200,None],actual
    assert not actual["passed"] and actual["results"][-1]["error"]=="collection_value_missing"
    assert all(item["passed"] for item in actual["results"][:-1])


def workflow(s,env):
    h=bind(s)
    source=summary(s)
    fork=dict(run="main",expected=source["version"])
    fresh=wait(s,start(s,checkout,h,env,rows=[dict(product="A"),dict(product="B")],fork=fork))
    assert fresh["passed"] and fresh["completed"]==2 and len(set(fresh["runs"]))==2
    assert [r["step"] for r in fresh["results"]]==order*2
    assert all(r["cookies"]==(["app_session"] if r["step"]!="logout" else []) for r in fresh["results"])
    assert not any(x in str(fresh) for x in (h,"mock-test-","access_token","refresh_token"))
    for run in fresh["runs"]:
        assert summary(s,run)["receipts"]==0
    second=wait(s,start(s,checkout,h,env,csv="product\nA\nB\n",fork=fork))
    comparison=client(s,"compare",first=fresh["id"],second=second["id"])
    assert comparison["identical"] and comparison["same_inputs"]
    rerun=wait(s,client(s,"rerun",id=fresh["id"],select=[1,0]))
    assert rerun["passed"] and [r["iteration"] for r in rerun["results"]]==[0]*6+[1]*6
    alone=wait(s,client(s,"rerun",id=fresh["id"],select=[1]))
    assert {r["iteration"] for r in alone["results"]}=={1} and alone["passed"]
    wrong=deepcopy(checkout)
    wrong["steps"][4]["checks"][0]["equals"]=1121
    bad=wait(s,start(s,wrong,h,env,fork=fork))
    assert not bad["passed"] and bad["results"][3]["assertions"][0]["actual"]==1120
    assert [r["step"] for r in bad["results"]][-2:]==["cleanup","logout"]
    repaired=wait(s,start(s,checkout,h,env,fork=fork))
    assert repaired["passed"]
    assert client(s,"compare",first=bad["id"],second=repaired["id"])["first_difference"]==3
    assert summary(s)==source and proof(s,"main")["total"]==0
    # One case logs out while a second jar is paused with its own valid session.
    first=wait(s,start(s,checkout,h,env,interrupt_after="list"))
    other=wait(s,start(s,checkout,h,env))
    assert other["passed"] and other["runs"]!=first["runs"]
    assert wait(s,client(s,"resume",id=first["id"],checkpoint=first["checkpoint"]))["passed"]
    job=start(s,checkout,h,env,keep_runs=True,interrupt_after="checkout")
    paused=wait(s,job)
    assert paused["state"]=="reconcile" and paused["step"]=="checkout" and paused["reconcile"]
    run=paused["runs"][0]
    before=summary(s,run)
    assert before["receipts"]==2 and before["counts"]["orders"]==1
    client(s,"resume",409,id=job["id"],checkpoint="stale",reconcile=True)
    client(s,"resume",403,id=job["id"],checkpoint=paused["checkpoint"])
    resumed=client(s,"resume",id=job["id"],checkpoint=paused["checkpoint"],reconcile=True)
    done=wait(s,resumed)
    assert done["passed"] and done["results"][3]["recovered"]
    assert summary(s,run)["receipts"]==3 and summary(s,run)["events"]==3
    assert proof(s,run)["data"][0]["total_cents"]==1120
    assert proof(s,run)["total"]==1 and summary(s,run)["counts"]["products"]==3
    client(s,"resume",409,id=job["id"],checkpoint=paused["checkpoint"],reconcile=True)
    # A non-database action has no receipt. Recovery never replays it.
    missing=wait(s,start(s,checkout,h,env,interrupt_after="login"))
    client(s,"resume",400,id=missing["id"],checkpoint=missing["checkpoint"],reconcile=True)
    assert client(s,"cancel",id=missing["id"])["state"]=="abandoned"
    delayed=deepcopy(checkout)
    delayed["steps"][2]["wait_ms"]=300
    slow=start(s,delayed,h,env)
    wait(s,slow,lambda v:v["step"]=="list")
    client(s,"cancel",id=slow["id"])
    paused=wait(s,slow)
    assert paused["state"]=="paused"
    assert wait(s,client(s,"resume",id=slow["id"],checkpoint=paused["checkpoint"]))["passed"]
    auth_cases(s,h,env)
    client(s,"unbind",handle=h)
    client(s,"status",404,id=done["id"])
    client(s,"run",403,batch=dict(expected=inspect(s)["revision"],collection=checkout,environment=env,handle=h))
    return run


def activate(s,project):
    preview=manage(s,"preview",expected=0,project=project)
    return manage(s,"activate",expected=0,project=project,reviewed=preview["review"])


def events():
    project=json.loads(Path("examples/services.json").read_text())
    project["services"][0]["document"]["routes"].append(dict(id="events",method="GET",path="/events",auth="default",
         response=dict(status=200,framing="sse",event="inventory",records=[{"item":"p4"},{"item":"p7"}])))
    with Server(exe,"--services") as s:
        activate(s,project)
        c=deepcopy(inventory)
        c["setup"]=["stream"]
        c["steps"].insert(0,dict(id="stream",request=dict(method="GET",url="/events"),status=200,
                                  capture={"last":{"source":"event","index":1,"field":"item"}}))
        c["steps"][1]["request"]["path"]["id"]="{{last}}"
        good=wait(s,start(s,c))
        assert good["passed"] and good["results"][1]["observed"]["seen"]=="p7",good
        c["steps"][1].update(next="find",max_visits=2)
        loop=wait(s,start(s,c))
        assert len(loop["results"])==4 and not loop["passed"] and loop["results"][-1]["error"]=="collection_cycle"
        # The producer exists but its branch is skipped. The previous case cannot donate a capture.
        stale=deepcopy(inventory)
        stale["start"]="branch"
        stale["steps"].extend([
          dict(id="branch",status=200,request=dict(method="GET",url="/events"),next="find",
               branch=dict(when=dict(select=dict(source="variable",field="sku"),equals="p2"),next="capture")),
          dict(id="capture",status=200,request=dict(method="GET",url="/events"),next="find",
               capture={"here":dict(source="event",field="item")})])
        stale["steps"][0]["request"]["path"]["id"]="{{here}}"
        matched=wait(s,start(s,stale,rows=[dict(sku="p2"),dict(sku="p3")]))
        assert not matched["passed"] and matched["results"][2]["passed"]
        assert matched["results"][-1]["error"]=="unresolved_variable"


def lifecycle(root):
    # S01 uses the same collection subject before and after a real process restart.
    args=["--services","--service-root",str(root),"--service-project","buyers"]
    def scenario(steps):
        return dict(schema=checkout["schema"],id="lifecycle",service="shop",binding="buyer",
                    environments=checkout["environments"],auth="basic",start=steps[0]["id"],steps=steps)
    def item(name,method,status=200,body=None):
        path="/api/products"+("" if method=="POST" else "/p5")
        request=dict(method=method,url=path)
        if body is not None:
            request["body"]=body
        return dict(id=name,request=request,status=status)
    create=deepcopy(checkout["steps"][1]["request"]["body"])
    create["fields"].append(["description","first"])
    original={}
    with Server(exe,*args) as s:
        h=bind(s)
        for env in ("local","staging"):
            case=scenario([item("new","POST",201,create)])
            case["variables"]=checkout["variables"]
            job=wait(s,start(s,case,h,env,keep_runs=True))
            assert job["passed"]
            original[env]=job["runs"][0]
    with Server(exe,*args) as s:
        h=bind(s)
        for env,run in original.items():
            price=dict(kind="json",value={"price":420})
            full=dict(kind="json",value={"name":"Updated","price":460,"stock":5,"sku":"P-5"})
            steps=[item("fetch","GET"),item("change","PATCH",body=price),item("replace","PUT",body=full),item("remove","DELETE"),item("gone","GET",404)]
            for i in range(len(steps)-1):
                steps[i]["next"]=steps[i+1]["id"]
            steps[0]["checks"]=[dict(select=dict(source="json",field="name"),equals=checkout["environments"][env]["product"])]
            steps[1]["checks"]=[dict(select=dict(source="json",field="description"),equals="first")]
            steps[2]["checks"]=[dict(select=dict(source="json",field="price"),equals=460)]
            fork=dict(run=run,expected=summary(s,run)["version"])
            job=wait(s,start(s,scenario(steps),h,env,keep_runs=True,fork=fork,interrupt_after="replace"))
            assert job["state"]=="reconcile"
            request=dict(service="shop",run=job["runs"][0],subject="ada",tenant="north",actor="collection",
                         method="GET",path="/api/products/p5")
            value=manage(s,"data_call",expected=inspect(s)["revision"],request=request)["body"]
            assert value==dict(full["value"],id="p5")
            done=wait(s,client(s,"resume",id=job["id"],checkpoint=job["checkpoint"],reconcile=True))
            assert done["passed"] and summary(s,run)["counts"]["products"]==4
    for mode in ["memory","seeded"]:
        with Server(exe,*args,"--service-storage",mode) as s:
            for env in original:
                case=scenario([item("new","POST",201,create)])
                case["variables"]=checkout["variables"]
                run=wait(s,start(s,case,bind(s),env,keep_runs=True))["runs"][0]
                assert summary(s,run)["counts"]["products"]==4
                original[env]=run
        with Server(exe,*args,"--service-storage",mode) as s:
            assert all(summary(s,run)["counts"]["products"]==3 for run in original.values())


def main():
    with tempfile.TemporaryDirectory() as raw:
        root=Path(raw)
        ready=root/"ready.json"
        with Server(exe,"--services","--service-root",str(root),"--ready",str(ready)) as s:
            validate(s)
            active=activate(s,shop)
            assert active["revision"]==1
            control(s,"pause")
            for environment in ["local","staging"]:
                kept=workflow(s,environment)
            export=client(s,"export",collection=checkout)
            assert export["collection"]==checkout
            def files(action,**args):
                return call(s.control,"/control/v1/service-files",s.owner,"POST",dict(action="project_"+action,slot="buyers",**args))
            files("create",project=shop)
            change=dict(expected=1,changes=[dict(op="put",kind="collections",value=export["collection"])])
            draft=files("draft",**change)
            files("save",reviewed=draft["review"],**change)
            stored=(root/"buyers/collections/checkout.json").read_text()
            assert not any(x in stored for x in ("mock-test-","app_session","access_token","local-","step-","case-"))
            cli=json.loads(subprocess.check_output([exe,"api",str(ready),"POST",api,"-"],input=json.dumps(
                dict(action="client_collection_validate",collection=checkout,environment="local")).encode()))
            assert cli["digest"]==export["digest"]
            service_scope=bind(s)
        with Server(exe,"--services","--service-root",str(root),"--service-project","buyers") as s:
            read=call(s.control,"/control/v1/service-files",s.owner,"POST",dict(action="project_read",slot="buyers",kind="collections",id="checkout"))
            assert read["value"]==checkout and read["revision"]==2
            client(s,"run",403,batch=dict(collection=read["value"],expected=inspect(s)["revision"],environment="local",handle=service_scope))
            other=wait(s,start(s,read["value"],bind(s),"local"))
            assert other["passed"] and kept not in other["runs"]
        with Server(exe,"--services","--service-root",str(root)) as s:
            activate(s,shop)
            assert proof(s,kept)["total"]==1 and proof(s,"main")["total"]==0
        lifecycle(root)
    events()
    print("M54A: two environments, S01 CRUD across restart, S05 rotation, S11 wrong total, recovery, reruns, SSE and fresh file checkout passed")


if __name__=="__main__":
    main()
