"""Check the user-facing performance option separately from host qualification."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import tempfile
from xml.etree import ElementTree
from server import Server
from service_data import start_project,info
from service_suites import source,run,begin,finish,op,cli
from service_client import wait

exe=str(Path(sys.argv[1]).resolve())
example=source("service-suite")
profile=source("service-performance")


def check(s,ready):
    before=info(s)
    assert profile==json.loads(Path("checks/service-load.json").read_bytes())["workloads"]["suite"]
    view=run(s,example,profile=profile)
    m=view["measurement"]
    assert view["passed"] and m["within_budget"],(m,view.get("error"),view["results"][:1])
    assert m["requested"]==m["client_us"]["count"]==m["dispatch_us"]["count"]==40
    assert m["warmup_cases"]==8 and m["per_lane"]=={"1":20,"2":20}
    assert m["client_us"]["p95"]>=m["dispatch_us"]["p95"] and m["missing"]==0
    assert info(s)==before
    impossible=run(s,example,profile=dict(profile,p95_us=1))
    assert not impossible["passed"] and impossible["measurement"]["limits_failed"]==["latency"]
    xml=ElementTree.fromstring(op(s,"report",id=impossible["id"],format="junit")["text"])
    assert xml.get("failures")=="1" and xml.find('./testcase[@name="performance"]/failure') is not None
    comparison=op(s,"compare",first=view["id"],second=impossible["id"])
    assert comparison["comparable"] and comparison["rate_ratio"]>0 and not comparison["missing"]
    raw=cli(ready,Path("examples/service-suite.json"),"--profile","examples/service-performance.json","--format","json")
    assert json.loads(raw)["measurement"]["received"]==40
    invalid=dict(suite=example,expected=1,profile=dict(profile,lanes=20))
    op(s,"validate",400,batch=invalid)
    altered=deepcopy(example)
    altered["cases"][0]["steps"][0]["wait_ms"]=250
    slow=dict(profile,deadline_ms=100,warmup=1,waves=1)
    stopped=run(s,altered,only="purchase-0",profile=slow)
    assert not stopped["passed"] and stopped["state"]=="interrupted" and stopped["measurement"]["missing"]==4
    ongoing=begin(s,example,profile=profile)
    wait(lambda:op(s,"status",id=ongoing),lambda v:v.get("phase")=="measuring")
    op(s,"cancel",id=ongoing)
    interrupted=finish(s,ongoing)
    assert not interrupted["passed"] and interrupted["state"] in ("cancelled","reconcile")
    assert interrupted["measurement"]["missing"]>0
    incomplete=op(s,"compare",first=view["id"],second=ongoing)
    assert not incomplete["comparable"] and incomplete["missing"] and incomplete["rate_ratio"] is None
    failing=deepcopy(example)
    failing["cases"][0]["assertions"]["buy"]["json"]["/total_cents"]=1121
    bad=run(s,failing,profile=profile)
    assert not bad["passed"] and bad["error"]=="warmup_failed"
    archived=op(s,"restore",id=bad["id"])
    assert archived["suite"]==failing and archived["profile"]==profile
    short=run(s,archived["suite"],only="purchase-0")
    assert short["results"][0]["difference"]["code"]=="json" and not short["passed"]
    assert info(s)==before


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as name:
        root=Path(name)
        ready=root/"ready.json"
        args=start_project(root,source=source("service-flow"))
        with Server(exe,*args,"--ready",str(ready)) as s:
            check(s,ready)
        # A service policy with live capabilities must not be a load destination.
        policy=root/"actions.json"
        policy.write_bytes(Path("examples/service-actions.json").read_bytes())
        policy.chmod(0o600)
        with Server(exe,*args,"--service-actions",str(policy)) as s:
            op(s,"validate",403,batch=dict(suite=example,profile=profile,expected=1))
    print("M56B: closed-loop lane accounting, missing work, timing split, cancellation, low budget, minimal rerun and host profile denial passed")
