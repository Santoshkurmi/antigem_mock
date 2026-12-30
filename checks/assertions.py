"""Check judgments against independently assembled observations and a real virtual diff."""
from collections import Counter
from copy import deepcopy
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile

exe=str(Path(sys.argv[1]).resolve())
plan=Path("examples/assertions.json")
sample=json.loads(Path("examples/observations.json").read_text())
approved="f0d20358b73883780dafac9d03d570e9426d07b21f7b12388ba92be7596456c9"


def invoke(*args,code=0):
    p=subprocess.run([exe,*args],capture_output=True,timeout=12)
    assert p.returncode==code,(args[0],p.returncode,p.stderr[:60])
    assert b"SECRET_SENTINEL" not in p.stdout+p.stderr
    return p.stderr if code==2 else p.stdout


def recount(trace):
    counts=Counter(row["source"] for row in trace["events"])
    for name,window in trace["sources"].items():
        window["rows"]=counts[name]
    return trace


def row(trace,name):
    return next(item for item in trace["events"] if item["id"]==name)


def exercise(folder):
    data=folder/"trace.json"
    def check(trace,status="pass",reason=None,refresh=True):
        if refresh:
            recount(trace)
        data.write_text(json.dumps(trace))
        result=json.loads(invoke("assert","check",plan,data,"--reviewed",approved,code=int(status!="pass")))
        assert result["status"]==status and result["seed"]==137,(status,result)
        if reason:
            assert reason in [a["reason"] for a in result["assertions"]],reason
        return result

    canonical=json.dumps(json.loads(plan.read_text()),sort_keys=True,separators=(",",":"))
    assert hashlib.sha256(canonical.encode()).hexdigest()==approved
    assert json.loads(invoke("assert","review",plan))["expected_sha256"]==approved
    expected=check(deepcopy(sample))
    assert len(expected["assertions"])==13 and expected["first"] is None and expected["leaks"]==[]
    assert b"assertion_usage" in invoke("assert","check",plan,data,code=2)
    updated=json.loads(plan.read_text())
    updated["assertions"][9]["check"]["equals"]["after"]="changed"
    alternate=folder/"alternate.json"
    alternate.write_text(json.dumps(updated))
    assert b"expectation_review_required" in invoke("assert","check",alternate,data,"--reviewed",approved,code=2)
    updated["assertions"][7]["requires"]=["app"]
    alternate.write_text(json.dumps(updated))
    assert b"invalid_assertions" in invoke("assert","review",alternate,code=2)

    # Compare separately requested edit, reconstructed diff and application snapshot.
    fixture=Path("examples/project.json")
    jobs=Path("examples/project-steps.json")
    execution=json.loads(invoke("project","run",fixture,jobs))
    delta=folder/"delta.json"
    delta.write_bytes(invoke("project","run",fixture,jobs,"--diff"))
    independent=json.loads(invoke("project","verify",fixture,delta))
    change=json.loads(delta.read_text())["changes"][0]
    real=deepcopy(sample)
    receipt=execution["events"][3]
    row(real,"write").update(actor=receipt["actor"],operation=receipt["id"],intent=receipt["intent"],value=receipt["after"])
    row(real,"readback")["value"]=independent["work"]
    row(real,"file")["value"]={"path":change["path"],"before":change["before"]["content"]["text"],
                             "after":change["after"]["content"]["text"]}
    row(real,"state")["value"]={k:independent[k] for k in ("changed","verified")}
    assert check(real)==expected
    # Neither sibling is required to finish first.
    real["events"][1:3]=reversed(real["events"][1:3])
    assert check(real)["first"] is None
    for event,changes,reason in [
        ("write",{"tenant":"east"},"foreign_tenant"),("grant",{"value":False},"permission_refused"),
        ("write",{"actor":"other"},"binding_mismatch"),("write",{"intent":"other"},"binding_mismatch"),
        ("review",{"ms":8},"reversed"),("join",{"causes":["notes"]},"no_causal_path"),
        ("tool",{"value":{"name":"SECRET_SENTINEL"}},"payload_mismatch"),
        ("charge",{"value":6},"over_budget"),("readback",{"ms":36},"too_late"),
        ("state",{"value":{"verified":False}},"snapshot_mismatch"),
        ("file",{"value":"SECRET_SENTINEL"},"snapshot_mismatch"),
        ("readback",{"value":"success"},"wrong_postimage"),
        ("tool",{"kind":"shell"},"excess_count"),("closed",{"actor":"unrelated"},"unbalanced_handle")]:
        trace=deepcopy(sample)
        row(trace,event).update(changes)
        result=check(trace,"fail",reason)
        assert result["first"] and len(result["first"]["segment"])<=2
    trace=deepcopy(sample)
    row(trace,"write").update(kind="message",source="app",value="success")
    check(trace,"fail","missing_receipt")
    trace=deepcopy(sample)
    trace["events"].insert(8,row(trace,"write")|{"id":"extra"})
    result=check(trace,"fail","duplicate_effect_record")
    assert result["first"]["at"]==8
    trace=deepcopy(sample)
    trace["events"].remove(row(trace,"tool"))
    check(trace,"fail","short_count")
    trace=deepcopy(sample)
    trace["events"].remove(row(trace,"closed"))
    assert check(trace,"fail","resource_leak")["leaks"]==[["handle","owner"]]
    assert b"resource_leak" in invoke("assert","check",plan,data,"--reviewed",approved,"--text",code=1)
    trace=deepcopy(sample)
    trace["events"].remove(row(trace,"write"))
    assert "verify" in check(trace,"unobserved","source_gap",False)["untouched"]
    trace=deepcopy(sample)
    del row(trace,"write")["fault"]
    assert check(trace,"unobserved","untouched_path")["coverage"]["missing_faults"]==["lost_reply"]
    for state in ["unsupported","unobserved","interrupted"]:
        trace=deepcopy(sample)
        trace["sources"]["probe"]["status"]=state
        check(trace,state,"source_gap")
    trace=deepcopy(sample)
    del trace["sources"]["probe"]
    check(trace,"unobserved","source_gap")
    trace=deepcopy(sample)
    row(trace,"readback").pop("value")
    check(trace,"unobserved","missing_postimage")
    trace=deepcopy(sample)
    trace["events"].append(row(trace,"tool"))
    data.write_text(json.dumps(trace))
    assert b"invalid_observations" in invoke("assert","check",plan,data,"--reviewed",approved,code=2)


with tempfile.TemporaryDirectory() as tmp:
    exercise(Path(tmp))
print("M35: 13 reviewed assertions, independent virtual diff, five verdicts, swapped siblings and evidence mutations passed")
