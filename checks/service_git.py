"""Exercise a real Git repository without a remote, a nested checkout and a clean-room clone."""
from hashlib import sha256
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
from urllib.parse import urlsplit
from server import Server,call,raw
from services import cli,exe,inspect
from service_data import project,order,request,info,prefix
from service_journeys import activate

endpoint="/control/v1/service-operators"


def run(root,*args):
    env=dict(PATH="/usr/bin:/bin",HOME=os.environ["HOME"],GIT_CONFIG_NOSYSTEM="1",
             GIT_CONFIG_GLOBAL="/dev/null",GIT_ALLOW_PROTOCOL="file",LC_ALL="C")
    return subprocess.check_output(["/usr/bin/git","-C",str(root),*args],env=env,timeout=10).decode().strip()


def command(action,**args):
    return dict(command="owner",operation=dict(action="git_"+action,**args))


def git(s,action,code=200,**args):
    return call(s.control,endpoint,s.owner,"POST",command(action,**args),code)


def stage(s,q,paths=None,message="Review the shop"):
    return git(s,"stage",plan=q["plan"],paths=paths or [v["path"] for v in q["paths"]],message=message)["stage"]


def lose(s,review):
    peer=urlsplit(s.control)
    body=json.dumps(command("commit",review=review)).encode()
    with socket.create_connection((peer.hostname,peer.port),timeout=10) as sock:
        head=(f"POST {endpoint} HTTP/1.1\r\nHost: {peer.netloc}\r\nConnection: close\r\n"
              f"Authorization: {s.owner['Authorization']}\r\nContent-Type: application/json\r\n"
              f"Content-Length: {len(body)}\r\n\r\n").encode()
        sock.sendall(head+body)
        assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 200")
    return git(s,"commit",review=review)


def checkout(s):
    data=json.dumps(order).encode()
    with raw(s,(f"POST {prefix}orders HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
                f"Idempotency-Key: repeat\r\nContent-Type: application/json\r\n"
                f"Content-Length: {len(data)}\r\n\r\n")) as sock:
        sock.sendall(data)
        assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 201")
    key={"Idempotency-Key":"repeat"}
    assert request(s,"orders","POST",order,201,key)[0]==dict(order,id="o1",total_cents=1120)
    different=dict(order,items=[dict(id="p1",quantity=2),order["items"][1]])
    request(s,"orders","POST",different,409,key)
    assert info(s)["events"]==info(s)["receipts"]==info(s)["counts"]["orders"]==1
    for product in ("p1","p3"):
        assert request(s,"products/"+product)[0]["stock"]==0


def standalone(folder):
    root=folder/"repo"
    slots=folder/"private"
    ready=folder/"ready"
    root.mkdir()
    slots.mkdir()
    with Server(exe,"--services","--service-git",str(root),"--service-root",str(slots),
                "--service-storage","seeded","--ready",str(ready)) as s:
        assert activate(s,project)==1
        script_support=inspect(s)["websocket"]
        call(s.control,endpoint,s.test,"POST",command("status"),401)
        before=git(s,"status")
        assert not before["initialized"] and str(root) not in str(before)
        assert before==cli(ready,"POST",endpoint,json.dumps(command("status")))
        git(s,"init",403,root="elsewhere")
        assert not (root/".git").exists()
        assert git(s,"init",root=before["root"])["branch"]=="main"
        opts=dict(expected=1,seeds=True)
        git(s,"plan",409,options=dict(opts,expected=0))
        git(s,"plan",400,options=dict(opts,secret="sentinel"))
        q=git(s,"plan",options=opts)
        assert "shop.data.orders.create" in q["affected"] and q["objects"]
        path="design/services/shop.json"
        assert not (root/"design").exists()
        git(s,"file",403,plan=q["plan"],before=False,path="../outside")
        git(s,"stage",403,plan=q["plan"],paths=[".git/hooks/key"],message="extra")
        partial=stage(s,q,[path])
        assert not partial["complete"] and run(root,"status","--short")==""
        git(s,"commit",409,review=partial["review"])
        full=stage(s,q)
        changed=stage(s,q,message="Check message binding")
        assert changed["tree"]==full["tree"] and changed["review"]!=full["review"]
        git(s,"commit",409,review=full["review"])
        assert stage(s,q)==full
        hooks=root/".git/hooks"
        hooks.mkdir(exist_ok=True)
        script=hooks/"pre-commit"
        script.write_text("#!/bin/sh\ntouch should-not-run\nexit 1\n")
        script.chmod(0o700)
        assert git(s,"commit",403,review=full["review"])["error"]["code"]=="git_hook_present"
        assert not (root/"should-not-run").exists()
        script.unlink()
        (root/"design").symlink_to(slots,target_is_directory=True)
        git(s,"commit",403,review=full["review"])
        assert list(slots.iterdir())==[]
        (root/"design").unlink()
        doc=root/path
        doc.parent.mkdir(parents=True)
        doc.write_text("SECRET_SENTINEL")
        err=git(s,"commit",403,review=full["review"])
        assert "SENTINEL" not in str(err)
        doc.write_text("another user's work")
        git(s,"commit",409,review=full["review"])
        run(root,"add",path)
        doc.unlink()
        git(s,"commit",409,review=full["review"])
        assert run(root,"show",":"+path)=="another user's work"
        run(root,"rm","-q","--cached",path)
        lock=root/".git/index.lock"
        lock.write_text("foreign")
        git(s,"commit",409,review=full["review"])
        assert lock.read_text()=="foreign"
        lock.unlink()
        receipt=lose(s,full["review"])
        commit=receipt["commit"]
        assert run(root,"rev-list","--count","HEAD")=="1"
        assert run(root,"rev-parse","HEAD")==commit
        assert run(root,"rev-parse","HEAD^{tree}")==full["tree"]==receipt["tree"]
        assert "AntiGem-Review: "+full["review"] in run(root,"log","-1","--format=%B")
        assert git(s,"status")["history"]==[commit]
        assert run(root,"status","--porcelain")==""
        files=json.loads((root/"antigem-export.json").read_text())["files"]
        assert sorted([*files,"antigem-export.json"])==run(root,"ls-files").splitlines()
        for name,digest in files.items():
            assert sha256((root/name).read_bytes()).hexdigest()==digest
        assert not any("sqlite" in k or "credential" in k for k in files)
        products=json.loads(doc.read_text())["database"]["seeds"]["default"]["products"]
        assert all("cost" not in p for p in products)
        same=git(s,"plan",options=opts)
        assert not same["paths"] and same["digest"]==q["digest"]
        git(s,"cancel",plan=same["plan"])
        git(s,"branch",403,base=commit,branch="../bad")
        git(s,"branch",409,base="1"*40,branch="backup")
        assert git(s,"branch",base=commit,branch="backup")["branch"]=="backup"
        empty=git(s,"plan",options=dict(expected=1))
        assert empty["digest"]!=q["digest"] and empty["objects"][0]["changed_fields"]==["database"]
        for before in (True,False):
            view=git(s,"file",plan=empty["plan"],before=before,path=path)
            assert ("seeds" in json.loads(view["text"])["database"])==before
        saved=git(s,"commit",review=stage(s,empty)["review"])
        assert saved["base"]==commit and run(root,"rev-parse","main")==commit
        assert git(s,"restore",commit=commit,slot="recovered")["revision"]==1
        git(s,"restore",400,commit=commit,slot="recovered")
        assert (slots/"recovered/services/shop.json").is_file()
        git(s,"restore",403,commit="0"*40,slot="denied")
        assert run(root,"status","--short")==""
    clone=folder/"second"
    run(folder,"clone","-q","--no-local","-b","main",str(root),str(clone))
    with Server(exe,"--services","--service-root",str(clone),"--service-project","design",
                "--service-storage","seeded","--service-git",str(clone)) as s:
        checkout(s)
        second=git(s,"plan",options=opts)
        assert second["digest"]==q["digest"] and not second["paths"]
        assert run(clone,"status","--short")==""
    with Server(exe,"--services","--service-root",str(slots),"--service-project","recovered",
                "--service-storage","seeded") as s:
        checkout(s)
        git(s,"status",403)
    return script_support


def nested(folder):
    root=folder/"app"
    root.mkdir()
    run(root,"init","--quiet","-b","main")
    run(root,"config","user.name","Fixture")
    run(root,"config","user.email","fixture@localhost.invalid")
    doc=root/"app.txt"
    doc.write_text("base")
    run(root,"add","app.txt")
    run(root,"commit","-qm","Existing app")
    doc.write_text("staged")
    run(root,"add","app.txt")
    doc.write_text("unsaved")
    (root/"untracked.txt").write_text("private")
    before=run(root,"ls-files","--stage","app.txt")
    slots=folder/"saved"
    slots.mkdir()
    subprocess.check_output([exe,"services",str(slots),"init","shop"])
    with Server(exe,"--services","--service-root",str(slots),"--service-project","shop",
                "--service-git",str(root),"--git-folder","mocks") as s:
        q=git(s,"plan",options=dict(expected=1,slot="shop"))
        a=stage(s,q)
        run(root,"commit","--allow-empty","--only","-qm","Concurrent writer")
        git(s,"commit",409,review=a["review"])
        git(s,"cancel",plan=q["plan"])
        q=git(s,"plan",options=dict(expected=1,slot="shop"))
        assert {"design/tests/available.json","design/collections/stock.json"}<=set(x["path"] for x in q["paths"])
        git(s,"commit",review=stage(s,q)["review"])
        assert run(root,"show","HEAD:app.txt")=="base"
        assert run(root,"show",":app.txt")=="staged" and doc.read_text()=="unsaved"
        assert run(root,"ls-files","--stage","app.txt")==before
        assert (root/"untracked.txt").read_text()=="private"
        assert run(root,"status","--short","mocks")==""
        check=subprocess.check_output([exe,"services",str(root/"mocks"),"validate","design"])
        assert json.loads(check)["cases"]==[dict(id="available",request="stock",passed=True)]


def source(folder):
    from service_scripts import grant,example,revoke
    root=folder/"scripts"
    root.mkdir()
    with Server(exe,"--services","--service-storage","seeded","--scripts","--service-git",str(root)) as s:
        assert activate(s,example("service-flow"))==1
        git(s,"init",root=git(s,"status")["root"])
        grant(s)
        q=git(s,"plan",options=dict(expected=1,script="loyalty",seeds=True))
        payload=git(s,"file",plan=q["plan"],path="scripts/loyalty.json",before=False)
        copy=json.loads(payload["text"])
        original=example("discount-script")
        original["access"].sort()
        assert not copy["enabled"] and copy["approval_required"] and copy["source"]==original
        stage1=stage(s,q)
        revoke(s,"loyalty")
        git(s,"commit",400,review=stage1["review"])
        assert not (root/"scripts").exists()


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as d:
        folder=Path(d)
        enabled=standalone(folder)
        nested(folder)
        if enabled:
            source(folder)
    print("M61: Git selection, hook refusal, conflict, secret, symlink, index preservation, lost reply, restore, clean clone S06 and deterministic exports passed. Reviewed script:",enabled)
