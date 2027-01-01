"""Consume the issued files independently. Only fixed audited client/test sources may run."""
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile
from services import Server, call, cli, ctl, exe, inspect, manage
from service_journeys import activate
from service_reference import generate, project, buy

def op(s,command,status=200,**args):
    if command not in ("read","status") and "expected" not in args:
        args["expected"]=inspect(s)["revision"]
    return manage(s,"handoff_"+command,status,**args)


def checkout(s,reference,base=None,notes=None):
    params=dict(reference=reference["id"],notes=notes or {})
    if base:params["base"]=base["id"]
    pending=op(s,"prepare",**params)["staged"]
    assert op(s,"prepare",**params)["staged"]==pending
    assert not pending["stale"]
    result=op(s,"commit",id=pending["id"])
    assert result==op(s,"commit",id=pending["id"])
    return result["current"]


def read(s,p,key):
    offset=0
    result=""
    while offset is not None:
        page=op(s,"read",id=p["id"],format=key,offset=offset)
        result+=page["text"]
        offset=page["next"]
    assert sha256(result.encode()).hexdigest()==page["sha256"]==next(f for f in p["files"] if f["format"]==key)["sha256"]
    return result


def independent(s,edition,root):
    files={v["format"]:read(s,edition,v["format"]) for v in edition["files"]}
    assert len(files)==10
    manifest=json.loads(files["manifest"])
    assert sha256(files["manifest"].encode()).hexdigest()==edition["id"]
    assert set(files)-{"manifest"}==set(manifest["files"])
    for k,v in manifest["files"].items():
        assert sha256(files[k].encode()).hexdigest()==v
    for k in ("bundle","types","collection","tests","client"):
        assert not any(x in files[k] for x in ("/services/v1/","x-mock-","Blue mug","mock-test-",s.keys["test"],"PRIVATE_MARKER"))
    src=Path("crates/cli/src/server/custom/services/handoff")
    for key,filename in [("client","client.mjs"),("tests","contract.mjs")]:
        assert (src/filename).read_text()==files[key]
        (root/filename).write_text(files[key])
    for key in ("collection","bundle","mapping"):
        (root/(key+".json")).write_text(files[key])
    assert "stateDiagram-v2" in files["guide"] and "sequenceDiagram" in files["guide"]
    assert "shop.products" in files["guide"] and "shop.orders" in files["guide"]
    (root/"operations.ts").write_text(files["types"])
    (root/"consumer.ts").write_text('''import type {Operations} from "./operations.js"
const order:Operations["shop.data.orders.create"]["input"]={items:[{id:"p1",quantity:1}]}
// @ts-expect-error the declared quantity is numeric
const wrong:Operations["shop.data.orders.create"]["input"]={items:[{id:"p1",quantity:"one"}]}
''')
    tsc=str(Path("studio/node_modules/.bin/tsc").resolve())
    subprocess.run([tsc,"--ignoreConfig","--noEmit","--strict","--target","es2022","consumer.ts"],cwd=root,check=True,timeout=18)
    # Credentials arrive from the test host over stdin. They are never included
    # in a generated file, fixture command line or shared assertion.
    subprocess.run(["node",str(Path("checks/handoff-client.mjs").resolve())],cwd=root,check=True,timeout=12,
        input=json.dumps(dict(origin=s.data,headers=s.test,source=edition["source"])).encode())


def run():
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        ready=root/"ready.json"
        # A checkout persists a row. Recreate the synthetic dataset before
        # the schema revision instead of migrating the checkout under test.
        with Server(exe,"--services","--service-storage","seeded","--ready",str(ready)) as s:
            activate(s,project)
            ref=generate(s)
            params=dict(reference=ref["id"])
            call(s.control,ctl,s.test,"POST",dict(action="handoff_prepare",expected=1,**params),401)
            op(s,"prepare",409,expected=0,**params)
            op(s,"prepare",400,notes={buy:"SECRET_SENTINEL"},**params)
            op(s,"prepare",400,notes={"unknown":"test"},**params)
            pending=op(s,"prepare",**params)["staged"]
            op(s,"commit",409,id="wrong")
            op(s,"cancel",id=pending["id"])
            assert op(s,"status")["current"] is None
            note={buy:"Verify tax rounding at the transaction boundary."}
            edition=checkout(s,ref,notes=note)
            op(s,"prepare",409,**params)
            assert op(s,"status")==cli(ready,"POST",ctl,json.dumps(dict(action="handoff_status")))
            independent(s,edition,root)
            original=read(s,edition,"bundle")
            changed=deepcopy(project)
            fields=changed["services"][0]["database"]["collections"]["products"]["schema"]["properties"]
            fields["price"]["maximum"]=8500
            pending=op(s,"prepare",base=edition["id"],**params)["staged"]
            activate(s,changed)
            assert op(s,"status")["current"]["stale"]
            op(s,"commit",409,id=pending["id"])
            op(s,"prepare",409,base=edition["id"],**params)
            updated=checkout(s,generate(s),edition)
            assert json.loads(read(s,updated,"notes"))==note
            report=json.loads(read(s,updated,"impact"))
            assert buy in report["retest"]
            assert any(row["potentially_breaking"] for row in report["changes"])
            assert op(s,"restore",id=edition["id"])["current"]["stale"]
            assert read(s,edition,"bundle")==original
            assert not op(s,"restore",id=updated["id"])["current"]["stale"]
    with Server(exe,"--services","--service-storage","memory") as s:
        p=json.loads(Path("examples/service-contracts.json").read_text())
        activate(s,p)
        one=checkout(s,generate(s))
        p["services"][0]["contracts"]["book"]["inputs"]["body"]["properties"]["unit"]["default"]="bag"
        activate(s,p)
        two=checkout(s,generate(s),one)
        diff=json.loads(read(s,two,"impact"))
        assert diff["changes"][0]["kind"]=="default_changed"
        assert "body.unit" in read(s,two,"bundle")
    with Server(exe,"--services","--service-storage","memory") as s:
        p=json.loads(Path("examples/service-flow.json").read_text())
        activate(s,p)
        flow=checkout(s,generate(s))
        guide=read(s,flow,"guide")
        assert "flowchart TD" in guide and "checkout" in guide and "wait " in guide and "transaction" in guide
    print("M60: typed fixture, request and error observations, workflow diagrams, annotations, impact, defaults, interrupted assembly and stale rollback passed")


if __name__=="__main__":
    run()
