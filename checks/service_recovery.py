"""Database Studio checks using independent SQLite reads and a bounded private home."""
import base64
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import sqlite3
import sys
import tempfile

from server import Server
from services import inspect,manage
from service_data import project,exe,request,info,admin,start_project,files

def exercise(folder):
    initial=deepcopy(project)
    db=initial["services"][0]["database"]
    products=db["collections"]["products"]
    products["indexes"]=["price"]
    products["schema"]["properties"]["value"]={"type":"integer"}
    products["computed"]={"value":{"op":"multiply","fields":["stock","price"]}}
    db["collections"]["favorites"]["cascade"]=["item"]
    opts=start_project(folder,"recover",initial)
    portable=files(folder)
    def maintain(s, op, commit=True, status=200, run="main", action="data_maintain", **values):
        args=dict(expected=inspect(s)["revision"],request=dict(service="shop",tenant="default",
            run=run,version=info(s,run)["version"],task=dict(op=op,**values)))
        reviewed=manage(s,action,status,**args)
        if status!=200 or op=="compare":
            return reviewed
        assert not reviewed["applied"]
        expected=reviewed["review"]
        args["reviewed"]=expected
        if not commit:
            return args
        result=manage(s,action,**args)
        assert result["applied"] and result["review"]==expected
        return result

    with Server(exe,*opts) as s:
        row=request(s,"products/p1")[0]
        assert row["value"]==500 and "cost" not in row
        assert request(s,"products?filter[price][eq]=500")[0]["total"]==2
        request(s,"products/p1","PATCH",{"value":1},422)
        assert request(s,"products/p1","PATCH",{"stock":2})[0]["value"]==1000
        admin(s,"snapshot",snapshot="before")
        batch=[{"id":"p9","title":"Fixture","price":75,"sku":"Z9","stock":3}]
        maintain(s,"import",collection="products",rows=batch,mapping={"title":"name"})
        assert request(s,"products/p9")[0]["value"]==225
        compare=maintain(s,"compare",snapshot="before")
        assert compare["tables"]["products"]==dict(changed=1,live=4,snapshot=3)
        request(s,"favorites","POST",{"item":"p9"},201)
        assert request(s,"favorites")[0]["total"]==1
        request(s,"products/p9","DELETE")
        assert request(s,"favorites")[0]["total"]==0
        png=Path("fixtures/media/chart-16x12.png").read_bytes()
        digest=hashlib.sha256(png).hexdigest()
        payload=dict(name="chart",table="products",row="p2",mime="image/png",sha256=digest,base64=base64.b64encode(png).decode())
        maintain(s,"attach",status=422,**dict(payload,sha256="wrong"))
        maintain(s,"attach",**payload)
        maintain(s,"job",id="bill",kind="invoice",delay_ms=0)
        maintain(s,"job",id="label",kind="print",delay_ms=30000)
        maintain(s,"transition",id="bill",state="running")
        request(s,"products/p3","PATCH",{"stock":5},headers={"Idempotency-Key":"updated"})
        prior=info(s)
        assert prior["assets"]==1 and len(prior["jobs"])==2 and prior["receipts"]==1
        preview=maintain(s,"backup",name="older",commit=False)
        assert manage(s,"data_maintain",**preview)["applied"]
        pending=maintain(s,"restore",target="recovered",name="older",commit=False)
        request(s,"products/p3","PATCH",{"stock":6})
        manage(s,"data_maintain",409,**pending)
        restore=maintain(s,"restore",target="recovered",name="older")
        assert restore["after"]["assets"]==1 and restore["after"]["receipts"]==1
        assert info(s,"recovered")["jobs"]["bill"]["state"]=="reconcile"
        old=info(s,"recovered")
        replay=request(s,"products/p3","PATCH",{"stock":5},headers={"Idempotency-Key":"updated","X-Mock-Run":"recovered"})
        assert replay[0]["stock"]==5 and info(s,"recovered")==old
        assert request(s,"products/p3",headers={"X-Mock-Run":"recovered"})[0]["stock"]==5
        maintain(s,"restore",target="recovered",name="older",status=409)
        seed=maintain(s,"seed",action="data_export",selected={"products":["p1","p3"]})["export"]
        assert len(seed["seeds"]["default"]["products"])==2
        assert all(marker not in json.dumps(seed) for marker in ["cost","value","chart","bill","mock-test-"])
        maintain(s,"seed",status=403,selected={"products":[]})
        maintain(s,"purge",status=403,action="data_export")
        assert files(folder)==portable
        s.proc.kill()
        s.proc.wait(timeout=4)
    with Server(exe,*opts) as s:
        current=info(s)
        assert current["jobs"]["bill"]["state"]=="reconcile"
        assert current["jobs"]["label"]["state"]=="pending"
        assert current["receipts"]==1 and current["assets"]==1
        maintain(s,"transition",id="bill",state="complete")
        maintain(s,"retain",events=1,finished_jobs=True)
        assert info(s)["events"]==1 and list(info(s)["jobs"])==["label"]
        # Rename a field, keeping IDs, references and attachments in the same transaction.
        later=deepcopy(db)
        later["version"]=2
        fields=later["collections"]["products"]["schema"]["properties"]
        fields["title"]=fields.pop("name")
        required=later["collections"]["products"]["schema"]["required"]
        required[required.index("name")]="title"
        for tenant in later["seeds"].values():
            for record in tenant["products"]:
                record["title"]=record.pop("name")
        proposal=dict(expected=1,request=dict(service="shop",database=later,
            edits=[{"op":"rename","table":"products","from":"name","to":"title"}]))
        pending=manage(s,"data_migrate",**proposal)
        assert pending["datasets"]>=3 and pending["retained_assets"]==2
        assert request(s,"products/p2")[0]["name"]=="Green mug"
        request(s,"products/p1","PATCH",{"stock":3})
        manage(s,"data_migrate",409,**proposal,reviewed=pending["review"])
        reviewed=manage(s,"data_migrate",**proposal)
        new=manage(s,"data_migrate",**proposal,reviewed=reviewed["review"])
        assert new["revision"]==2
        assert request(s,"products/p2")[0]["title"]=="Green mug"
        assert info(s)["schema_version"]==2
        assert info(s)["assets"]==1
        assert files(folder)==portable
        s.shutdown()
    with Server(exe,*opts,"--service-storage","readonly") as s:
        assert info(s)["mode"]=="readonly"
        assert request(s,"products/p2")[0]["title"]=="Green mug"
        request(s,"products/p2","DELETE",code=403)
        admin(s,"reset",status=403)
        maintain(s,"purge",status=403)
        s.shutdown()
    # Open the original definition in an independent checkout and restore into a fresh run.
    other=folder/"other"
    other.mkdir()
    old_opts=start_project(other,"recover",initial)
    with Server(exe,*old_opts) as s:
        result=maintain(s,"restore",target="clean",name="older")
        assert result["after"]["assets"]==1 and result["after"]["jobs"]==2
        assert info(s,"clean")["receipts"]==1
        assert request(s,"products/p2",headers={"X-Mock-Run":"clean"})[0]["name"]=="Green mug"
        assert info(s)["assets"]==0
        s.shutdown()
    with Server(exe,*old_opts) as s:
        assert info(s,"clean")["jobs"]["label"]["state"]=="pending"
        backup=next((Path.home()/".antigem_mock").glob("restore-*.json"))
        original=backup.read_bytes()
        records=json.loads(original)
        records["payload"]["records"]["assets"]["chart"]["base64"]="bad"
        backup.write_text(json.dumps(records))
        maintain(s,"restore",status=503,target="badcopy",name="older")
        assert info(s,"clean")["assets"]==1
        backup.write_bytes(original)
        maintain(s,"purge",run="clean")
        assert info(s,"clean")["counts"]["products"]==0 and info(s,"clean")["assets"]==0
        s.shutdown()
    versions=[]
    for store in (Path.home()/".antigem_mock").glob("services-*.sqlite3"):
        sql=sqlite3.connect(f"file:{store}?mode=ro",uri=True)
        versions.append(sql.execute("PRAGMA user_version").fetchone()[0])
        if versions[-1]==2:
            contents=[json.loads(v[0]) for v in sql.execute("SELECT payload FROM datasets")]
            assert all(f["row"] in data["rows"][f["table"]] for data in contents for f in data["assets"].values())
            assert all(hashlib.sha256(base64.b64decode(f["base64"])).hexdigest()==f["sha256"]
                       for state in contents for f in state["assets"].values())
        sql.close()
    assert {1,2}.issubset(versions)
    print("M52B: two schema generations, indexed results, cascades, jobs, private recovery, stale and corrupt backups passed")
    print("M52B: backup bytes",len(original),"SQLite bytes",sum(p.stat().st_size for p in (Path.home()/".antigem_mock").glob("services-*.sqlite3")))


with tempfile.TemporaryDirectory() as root:
    exercise(Path(root))
