"""Independent graph API, branch oracle and checkpoint tests."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
from server import Server,call

exe=str(Path(sys.argv[1]).resolve())
path="/control/v1/graph"


def gallery(s):
    def post(action,document=None,status=200,**opts):
        return call(s.control,path,s.owner,"POST",dict(action=action,document=document,**opts),status)
    call(s.control,path,s.test,expected=401)
    for name,steps,elapsed,answer in [("join",11,37,"Status verified."),("repair",13,41,"ready")]:
        doc=post("example",name=name)
        file=Path("examples",name+".graph.json")
        assert doc==json.loads(file.read_bytes())
        assert subprocess.check_output([exe,"validate",file]).strip()==b"valid"
        run=post("run",doc)
        assert run==json.loads(subprocess.check_output([exe,"graph",file,"--all"]))
        assert run["result"]==answer and run["clock_ms"]==elapsed
        assert run["checkpoint"]["steps"]==steps,(name,run["checkpoint"]["steps"])
        moved=deepcopy(doc)
        moved["layout"]["main/"+moved["flows"]["main"]["entry"]]=[210,43]
        assert post("run",moved)==run
        copy=post("parse",source=[json.dumps(moved)],format="json")
        assert copy==moved
    assert [e["value"]["value"] for e in run["events"] if e["kind"]=="tool"]==["pending","ready"]
    assert {e["value"]["args"]["path"] for e in run["events"] if e["kind"]=="tool"}=={"src/status.txt"}
    assert len([e for e in run["events"] if e["kind"]=="manual"])==1
    paused=post("run",doc,controls={"single_step":True})
    while paused["checkpoint"]["steps"]<steps:
        assert paused["disposition"]=="paused"
        paused=post("run",doc,controls={"single_step":True,"checkpoint":paused["checkpoint"]})
    assert paused==run
    tamper=deepcopy(paused["checkpoint"])
    tamper["prefix"]="0"*64
    assert post("run",doc,400,controls={"checkpoint":tamper})["error"]["code"]=="checkpoint_diverged"
    denied=deepcopy(doc)
    denied["fixtures"]["main/permission"][0]["value"]=False
    declined=post("run",denied)
    assert declined["result"]=="Declined" and not any(v["kind"]=="tool" for v in declined["events"])
    for research in [0,15,19,20,99,100]:
        for review in [1,15,20,40,150]:
            team=json.loads(Path("examples/join.graph.json").read_bytes())
            team["fixtures"]["main/read"][0]["ms"]=research
            team["flows"]["main"]["nodes"]["think"]["ms"]=review
            team["flows"]["main"]["nodes"]["gather"]["timeout_ms"]=40
            combined=post("run",team)
            assert combined["clock_ms"]==min(max(research,review),40)
            assert combined["result"]==("Timed out" if max(research,review)>=40 else "Status verified.")
    timed=deepcopy(doc)
    timed["fixtures"]["main/permission"][0]["ms"]=200
    assert post("run",timed)["result"]=="Unconfirmed"
    assert post("compare",doc,compare=timed)["first"]==1
    invalid=deepcopy(doc)
    invalid["flows"]["main"]["nodes"]["again"]["links"]["next"]="again"
    assert post("check",invalid,400)["error"]["code"]=="unbounded_cycle"
    post("save",doc,expected=0)
    post("save",invalid,400,expected=1)
    post("save",timed,409,expected=0)
    assert call(s.control,path,s.owner)=={"revision":1,"document":doc}
    assert call(s.control,"/control/v1/requests",s.owner)["records"]==[]
    print("M25: CLI and API parity, arrival times, fixture order, every checkpoint, layout, timeout, stale saves and cycle refusal passed")


with Server(exe) as s:
    gallery(s)
    s.shutdown()
