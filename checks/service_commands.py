"""Qualify a fixed host profile. Test only synthetic, read-only worker input."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from server import Server
from services import project
from service_actions import begin,decide,exe,grant,op,private,req,result,review,scope,wire
from service_data import start_project
from service_collections import start,wait as complete
from server import call

work=Path(os.environ["TMPDIR"])
trace=work/"trace"
value=dict(amount=840)
object_schema=dict(type="object",required=["amount"],properties=dict(amount=dict(type="integer",minimum=0,maximum=10000)),additionalProperties=False)
read='import json,sys\nv=json.load(sys.stdin)\n'
denials=read+'''
import os
if any(key!="LC_CTYPE" for key in os.environ):
    raise RuntimeError()
for name in ["/proc/self/status","/etc/passwd","/sim","/work/anything"]:
    try:
        open(name)
    except OSError:
        pass
    else:
        raise RuntimeError()
try:
    os.fork()
except OSError:
    pass
else:
    raise RuntimeError()
print(json.dumps(v))
'''


def template(name,runtime,source="",args=None,**opts):
    binary={"python":"python3.14","powershell":"pwsh"}.get(runtime,runtime)
    path=Path("/usr/bin")/binary
    sha=hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else "0"*64
    adapter=dict(kind="command",runtime=runtime,sha256=sha,source=source,args=args or [])
    return dict(dict(id=name,tenant="default",project="shop",service="inventory",input=object_schema,
                     output=object_schema,fields=["amount"],adapter=adapter,fixture=value,
                     effect="read",retain=True,timeout_ms=5000),**opts)


def count():
    return trace.read_text(errors="replace").count('execve("/tool",')


def process(timeout=4):
    deadline=time.monotonic()+timeout
    while time.monotonic()<deadline:
        pids=re.findall(r'^(\d+) +execve\("/tool",',trace.read_text(errors="replace"),flags=re.M)
        for pid in reversed(pids):
            proc=Path("/proc")/pid
            try:
                name=(proc/"cmdline").read_bytes()
                if name.startswith(b"/tool\0") and b"while :" in name:
                    return proc
            except (FileNotFoundError,ProcessLookupError):
                pass
        time.sleep(.01)
    raise AssertionError("no confined worker")


def check_worker(proc):
    facts=(proc/"status").read_text()
    for k,v in [("CapEff","0000000000000000"),("NoNewPrivs","1"),("Seccomp","2"),("Threads","1")]:
        assert re.search("^"+k+r":\s+"+v+"$",facts,re.M),k
    assert not (proc/"root/etc/passwd").exists()
    assert not (proc/"root/home").exists()
    assert not (proc/"root"/str(work).lstrip("/")).exists()
    assert b"PRIVATE_MARKER" not in (proc/"environ").read_bytes()
    assert all("ro" in row.split()[5].split(",") for row in (proc/"mountinfo").read_text().splitlines())
    for ns in ["pid","mnt","net","user","ipc","uts","cgroup"]:
        assert (proc/"ns"/ns).stat().st_ino!=Path("/proc/self/ns",ns).stat().st_ino


def gone(proc):
    for _ in range(300):
        if not proc.exists():
            return
        time.sleep(.01)
    raise AssertionError("worker left behind")


def run():
    bad=template("bad","bash","printf test")
    bad["adapter"]["sha256"]="0"*64
    specs=[bad,template("echo","cat"),
        template("shell","bash",'read -r data; printf \'{"amount":%s}\\n\' "$1"',[dict(field="amount")],post_path="shopprice"),
        template("interpreter","python",denials),
        template("nodeapp","node","const fs = require('fs'); console.log(JSON.stringify(JSON.parse(fs.readFileSync(0, 'utf8'))))"),
        template("power","powershell","Write-Output 1"),
        template("reject","bash","printf invalid"),
        template("exit","bash","printf '{\"amount\":840}'; exit 17",exits={"17":422}),
        template("timer","bash","while :; do :; done",timeout_ms=160),
        template("hold","bash","while :; do :; done"),
        template("hash","sha256sum",fields=["text"],parser="line",fixture=None,output=dict(type="object",required=["text"]))]
    specs.append(json.loads(Path("examples/service-actions.json").read_bytes())["actions"][1])
    policy=private(work/"operations.json",dict(schema="antigem.actions/v1",actions=specs))
    launch=start_project(work,source=project)+["--service-actions",str(policy)]
    assert subprocess.run([exe,"__action_worker"],input=b"",capture_output=True,timeout=3).returncode!=0
    with Server(exe,*launch) as s:
        profiles={p["name"]:p for p in op(s,"status")["profiles"]}
        assert not profiles["power"]["available"] and not profiles["bad"]["available"]
        for name in ["power","bad"]:
            review(s,req(name,name,"live",value),code=503)
        fixture=wire(s,req("shell","example","fixture",value))
        assert fixture["result"]==value and count()==0
        if sys.argv[2]=="absent":
            assert not any(p["available"] for p in profiles.values())
            review(s,req("shell","denied","live",value),code=503)
            print("M55C: commands unavailable, live refused and fixture passed without a worker")
            return
        for name in ["shell","echo","interpreter","nodeapp","hash"]:
            request=req(name,"run"+name,"record",value)
            plan=grant(s,request,"service")
            n=count()
            if name=="shell":
                wire(s,dict(request,input=dict(amount=841)),403)
                assert count()==n
                decide(s,plan,409)
            answer=wire(s,request)
            expected=value if name!="hash" else dict(text=hashlib.sha256(b'{"amount":840}\n').hexdigest()+"  -")
            assert answer["result"]==expected and answer["exit"]==0,(name,answer)
            assert wire(s,request)==answer and count()==n+1
            if name=="echo": saved=answer["receipt"]
            replay=req(name,"copy"+name,"replay",value,source=answer["receipt"])
            assert wire(s,replay)["result"]==expected and count()==n+1
            print("M55C: recorded",name,"and replayed without execution")
        example=req("discount","sample","live",dict(cents=1120))
        grant(s,example,"service")
        assert call(s.data,"/services/v1/inventory/sale",{**s.test,"Idempotency-Key":"sample"},"POST",dict(cents=1120))==dict(cents=840)
        invocation=req("shell","price","live",value)
        grant(s,invocation,"service")
        assert call(s.data,"/services/v1/inventory/shopprice",{**s.test,"Idempotency-Key":"price"},"POST",value)==value
        n=count()
        r=req("shell","order","live",value)
        grant(s,r,"collection",actor="collection",run="checkout")
        wire(s,r,403,{"X-Mock-Actor":"collection","X-Mock-Run":"checkout"})
        body=dict(r)
        body.pop("name")
        step=dict(id="compute",status=200,request=dict(method="POST",url="/_actions/shell",body=dict(kind="json",value=body)),
              checks=[dict(select=dict(source="json",field="result.amount"),equals=840)])
        c=dict(schema="antigem.collection/v1",id="checkout",service="inventory",environments=dict(local={}),start="compute",steps=[step])
        assert not complete(s,start(s,dict(c,id="other")))["passed"] and count()==n
        assert complete(s,start(s,c))["passed"]
        assert not complete(s,start(s,c))["passed"] and count()==n+1
        for name,code in [("reject","action_output"),("timer","action_timeout")]:
            request=req(name,name,"live",value)
            grant(s,request)
            row=result(s,begin(s,request))
            assert row["error"]==code,row
        branch=req("exit","special","live",value)
        grant(s,branch,"service")
        assert wire(s,branch,422)["exit"]==17
        for id,method in [("cancelled","cancel"),("revoked","revoke")]:
            hold=req("hold",id,"live",value)
            token=grant(s,hold)
            task=begin(s,hold)
            proc=process()
            check_worker(proc)
            op(s,method,receipt=token["receipt"])
            assert result(s,task)["state"]=="cancelled"
            gone(proc)
        killed=req("hold","interrupted","live",value)
        grant(s,killed)
        task=begin(s,killed)
        proc=process()
        s.proc.kill()
        s.proc.wait(timeout=4)
        gone(proc)
    with Server(exe,*launch) as s:
        assert result(s,task)["state"]=="unknown"
        before=count()
        assert begin(s,killed)["state"]=="unknown"
        assert not op(s,"status")["approvals"]
        op(s,"disable")
        assert wire(s,req("echo","restored","replay",value,source=saved))["result"]==value
        assert count()==before
    raw=trace.read_text(errors="replace")
    assert 'openat(AT_FDCWD, "/proc/self/status"' in raw and "EACCES" in raw
    assert "landlock_restrict_self(" in raw and "SECCOMP_SET_MODE_FILTER" in raw
    assert "RLIMIT_NPROC" in raw and "socketpair(AF_UNIX" in raw and "EPERM" in raw
    assert count()==14,count()
    print("M55C: five approved programs, argument change, denial, timeout, revoke, kill cleanup, restart and output handling passed")


if __name__=="__main__":
    run()
