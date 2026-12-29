"""Compare nearly identical requests, dry runs, scope labels and edits."""
from pathlib import Path
import json
import sys
import subprocess
from server import Server, call, bearer

exe=str(Path(sys.argv[1]).resolve())
config=str(Path("examples/conditions.yaml").resolve())
left=json.loads(Path("fixtures/hello-request.json").read_text())
right=dict(left,temperature=None)
why=subprocess.run([exe,"explain",config,"--request","fixtures/hello-request.json","--versus","fixtures/hello-null.json"],
                   capture_output=True,check=True,timeout=5)
verdict=json.loads(why.stdout)
assert verdict["different_winner"]
assert verdict["left"]["winner"]=="local-welcome" and verdict["right"]["winner"]=="temperature-cleared"
assert b"Hello" not in why.stdout
with Server(exe,"--scenario",config) as s:
    def explain(body,headers=s.test):
        return call(s.data,"/openai/v1/explain",headers,"POST",body)["decision"]
    decision=explain(left)
    assert decision["captures"]==["greeting"] and "Hello" not in json.dumps(decision)
    assert decision["candidates"][0]["skipped"]==1
    assert explain(right)["winner"]=="temperature-cleared"
    key=s.issue(ttl_seconds=60,label="tester")
    labels={"x-mock-client":"editor","x-mock-language":"ne"}
    assert explain(left,s.test|labels)["winner"]=="local-welcome"
    assert explain(left,bearer(key["test"])|labels)["winner"]=="regional"
    assert explain(dict(left,temperature=.8))["winner"]=="other"
    assert explain(dict(left,stream=True))["winner"]=="other"
    ctl="/control/v1/scenario"
    fixture=json.loads(Path("examples/hello.json").read_text())
    fixture["revision"]=2
    rule=fixture["rules"][0]
    initial=rule["when"]
    for field in ["native.metadata.apiKey","headers.cookie","native.password"]:
        rule["when"]={"field":field,"present":False}
        call(s.control,ctl,s.owner,"POST",{"expected":1,"scenario":fixture},400)
        assert explain(left)["winner"]=="local-welcome"
    rule["when"]=initial
    alt=dict(rule,id="updated",priority=99)
    fixture["rules"].append(alt)
    record=call(s.control,ctl,s.owner,"POST",{"expected":1,"scenario":fixture})
    assert record["lint"]==["shadowed greet updated"]
    assert explain(left)["winner"]=="greet"
    alt["priority"]=101
    fixture["revision"]=3
    call(s.control,ctl,s.owner,"POST",{"expected":2,"scenario":fixture})
    assert explain(left)["winner"]=="updated"
    s.shutdown()
print("M14: safe request comparison, priority changes, labels and refused selectors passed")
