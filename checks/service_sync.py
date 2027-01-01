"""S12 against disposable bare Git and a separate GitHub API fixture."""
from concurrent.futures import ThreadPoolExecutor
from copy import deepcopy
import http.client
import json
from pathlib import Path
import subprocess
import tempfile
from urllib.parse import urlsplit
from services import Server,exe,cli,inspect,project
from service_journeys import activate
from service_git import git,stage,run,endpoint
from github_fixture import GitHub,NAME


def sync(s,kind,code=200,**args):
    target=urlsplit(s.control)
    conn=http.client.HTTPConnection(target.hostname,target.port,timeout=40)
    try:
        body=dict(command="owner",operation=dict(action="sync_"+kind,**args))
        conn.request("POST",endpoint,body=json.dumps(body),headers={**s.owner,"Content-Type":"application/json"})
        res=conn.getresponse()
        reply=json.loads(res.read())
        assert res.status==code,(kind,res.status,code,reply.get("error"))
        return reply
    finally:
        conn.close()


def choose(s,branch="main"):
    return sync(s,"select",repository=NAME,branch=branch)


def fetch(s,relation):
    q=sync(s,"fetch")["observed"]
    assert q["relation"]==relation,(relation,q["relation"])
    return q


def plan(s,mode,relation):
    view=fetch(s,relation)
    return sync(s,"prepare",direction=mode,fetch=view["fetch"])["pending"]


def apply(s,p,code=200):
    return sync(s,"apply",code,review=p["review"])


def init(s):
    return git(s,"init",root=git(s,"status")["root"])


def open_local(folder,fixture,slug):
    local=folder/slug
    local.mkdir()
    slots=folder/(slug+"-slots")
    slots.mkdir()
    subprocess.check_output([exe,"services",str(slots),"init","shop"])
    server=Server(exe,"--services","--service-git",str(local),"--github-broker",str(fixture.profile(slug)),
                  "--ready",str(slots/"ready"),"--service-storage","seeded","--service-root",str(slots))
    return server,local,slots


def design(version):
    model=deepcopy(project)
    shop=json.loads(Path("examples/service-flow.json").read_text())["services"][0]
    model["services"].append(shop)
    shop["database"]["collections"]["products"]["schema"]["properties"]["price"]["maximum"]=7000+version
    shop["workflows"]["functions"]["channel"]["nodes"]["channel"]["default"]="shop"+str(version)
    return model


def update_case(slots,version):
    def op(action,**params):
        request=dict(action="project_"+action,**params)
        return json.loads(subprocess.check_output([exe,"services",str(slots),"exec","-"],input=json.dumps(request).encode()))
    key="p"+str(version)
    changes=[dict(op="put",kind="collections",value=dict(id="stock",service="inventory",method="GET",
                 path="/items/"+key+"?region=north",account="default")),
             dict(op="put",kind="tests",value=dict(id="available",request="stock",status=200,
                 json=dict(item=key,available=True)))]
    args=dict(slot="shop",changes=changes,expected=1)
    draft=op("draft",**args)
    assert draft["validation"]["passed"]
    op("save",**args,reviewed=draft["review"])


def save(s,slots,version):
    rev=activate(s,design(version))
    if version:
        update_case(slots,version)
    q=git(s,"plan",options=dict(expected=rev,seeds=True,slot="shop"))
    assert any(c["path"]=="docs/schema.json" for c in q["paths"])
    return git(s,"commit",review=stage(s,q,message="Review inventory and shop "+str(version))["review"])


def exercise(root,f):
    server,local,slots=open_local(root,f,"writer")
    with server as a:
        init(a)
        first=save(a,slots,0)
        status=sync(a,"status")
        assert not status["selected"] and not f.reads
        assert all(k not in json.dumps(status) for k in f.keys)
        sync(a,"select",403,repository="another/shop",branch="main")
        sync(a,"select",403,repository=NAME,branch="master")
        assert not f.reads
        choose(a)
        f.auth=False
        sync(a,"fetch",403)
        f.auth=True
        f.wrong=True
        sync(a,"fetch",403)
        f.wrong=False
        new=plan(a,"create","missing")
        assert new["private"] and not f.repo.exists()
        sync(a,"cancel",review=new["review"])
        apply(a,new,409)
        assert not f.repo.exists()
        create=plan(a,"create","missing")
        assert create["review"]!=new["review"]
        assert apply(a,create)["confirmed"] and f.posts==[dict(name="shop",private=True)]
        pending=plan(a,"push","new_branch")
        sync(a,"select",409,repository=NAME,branch="parallel")
        assert pending["checks"]["suite"]["passed"] and pending["checks"]["suite"]["cases"]
        f.fault="before"
        assert apply(a,pending,503)["error"]["code"]=="github_unconfirmed"
        assert not f.head() and run(local,"rev-parse","HEAD")==first["commit"]
        apply(a,pending,409)
        retry=plan(a,"push","new_branch")
        f.fault="after"
        ack=apply(a,retry)
        assert ack["recovered"] and ack["tip"]==first["commit"]==f.head()
        assert apply(a,retry)==ack and f.pushes==1
        f.stale=True
        sync(a,"fetch",409)
        f.stale=False
        assert fetch(a,"equal")["remote"]==f.head()
        peer,other,alt=open_local(root,f,"reviewer")
        observer,clean,blank=open_local(root,f,"reader")
        with peer as b,observer as c:
            for s in [b,c]:
                init(s)
                choose(s)
                cloned=plan(s,"clone","empty_local")
                assert cloned["checks"]["suite"]["cases"][0]["passed"]
                assert apply(s,cloned)["local"]==first["commit"]
                assert inspect(s)["revision"]==0
            before=(clean/"docs/schema.json").read_bytes()
            left=save(a,slots,1)
            right=save(b,alt,3)
            assert left["base"]==right["base"]==first["commit"]
            assert left["commit"]!=right["commit"]
            f.protected=True
            blocked=fetch(a,"ahead")
            assert blocked["protected"]
            sync(a,"prepare",403,direction="push",fetch=blocked["fetch"])
            f.protected=False
            risk=plan(a,"push","ahead")
            f.private=False
            apply(a,risk,409)
            assert f.head()==first["commit"]
            f.private=True
            p1=plan(a,"push","ahead")
            p2=plan(b,"push","ahead")
            def compete(pair):
                s,p=pair
                target=urlsplit(s.control)
                conn=http.client.HTTPConnection(target.hostname,target.port,timeout=30)
                body=dict(command="owner",operation=dict(action="sync_apply",review=p["review"]))
                conn.request("POST",endpoint,body=json.dumps(body),headers={**s.owner,"Content-Type":"application/json"})
                res=conn.getresponse()
                payload=json.loads(res.read())
                conn.close()
                return res.status,payload
            with ThreadPoolExecutor(max_workers=2) as pool:
                replies=list(pool.map(compete,[(a,p1),(b,p2)]))
            assert sorted(code for code,_ in replies)==[200,409],replies
            assert f.pushes==2
            if replies[0][0]==200:
                loser,failed,base,winner=b,p2,right,left
            else:
                loser,failed,base,winner=a,p1,left,right
            assert f.head()==winner["commit"]
            assert git(loser,"status")["head"]==base["commit"]
            apply(loser,failed,409)
            conflict=fetch(loser,"diverged")
            ids={o["id"] for o in conflict["objects"] if o["conflict"]}
            assert {"schema/shop/products","workflow/shop/channel","design/collections/stock.json"}<=ids,ids
            for mode in ("pull","push"):
                assert sync(loser,"prepare",409,fetch=conflict["fetch"],direction=mode)["error"]["code"]=="github_diverged"
            assert len({sync(loser,"file",fetch=conflict["fetch"],side=side,path="design/collections/stock.json")["sha256"]
                        for side in ("base","local","remote")})==3
            choose(loser,"parallel")
            separate=plan(loser,"push","new_branch")
            assert separate["review"]!=failed["review"] and separate["branch"]=="parallel"
            assert apply(loser,separate)["confirmed"]
            assert f.head("parallel")==base["commit"] and f.head()==winner["commit"]
            check=fetch(c,"behind")
            delta=next(v for v in check["paths"] if v["path"]=="docs/schema.json")
            assert delta["local"]!=delta["remote"]
            incoming=sync(c,"prepare",direction="pull",fetch=check["fetch"])["pending"]
            assert (clean/"docs/schema.json").read_bytes()==before
            assert apply(c,incoming)["local"]==winner["commit"]
            assert (clean/"docs/schema.json").read_bytes()!=before and not run(clean,"status","--short")
            assert inspect(c)["revision"]==0
            # A superficially correct commit trailer cannot grant unrelated paths.
            (clean/"unrelated.txt").write_text("private synthetic row")
            run(clean,"add","unrelated.txt")
            run(clean,"-c","user.name=AntiGem local operator","-c","user.email=operator@localhost.invalid",
                "commit","-q","-m","Extra path","-m","AntiGem-Review: "+"a"*64)
            foreign=fetch(c,"ahead")
            sync(c,"prepare",403,fetch=foreign["fetch"],direction="push")
            present=run(clean,"rev-parse","HEAD")
            assert f.head()==winner["commit"] and present!=winner["commit"]
            assert sync(c,"disconnect")["revoked"]
            sync(c,"fetch",403)
            assert git(c,"status")["head"]==present
            details=cli(alt/"ready","POST",endpoint,json.dumps(dict(command="owner",operation=dict(action="sync_status"))))
            assert details==sync(b,"status")
            assert sync(b,"disconnect")["revoked"]
        assert sync(a,"disconnect")["revoked"]
        assert not f.keys
        assert run(local,"status","--short")==""
    # Independently clone from the bare remote. No working-tree grant travels.
    copy=root/"verify"
    run(root,"clone","--quiet","--no-local","-b","main",str(f.repo),str(copy))
    suite=json.loads(subprocess.check_output([exe,"services",str(copy),"validate","design"]))
    assert suite["passed"] and len(suite["cases"])==1
    with Server(exe,"--services","--service-git",str(copy),"--service-root",str(copy),
                "--service-project","design","--service-storage","seeded") as s:
        sync(s,"status",403)
        q=git(s,"plan",options=dict(expected=1,seeds=True,slot="design"))
        assert not q["paths"] and q["digest"]==winner["digest"]
        assert run(copy,"status","--short")==""
    print("M62: S12 bare Git, API fixture, private create, auth, protected ref, interruption, lost ack, three-way conflicts, branch resolution, second clone, suite and exact docs passed")


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as d,GitHub(Path(d)) as fixture:
        exercise(Path(d),fixture)
