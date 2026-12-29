"""Exercise sequence reservation, inspection and replacement via HTTP."""
import concurrent.futures
import json
from pathlib import Path
import sys
from server import Server, call, bearer


def check(s):
    sim = "/openai/v1/simulate"
    dry = "/openai/v1/explain"
    ctl = "/control/v1/scenario"
    request = {"model":"demo-a","messages":[{"role":"user","content":"retry"}]}
    def ask(path, status=200, key=s.test):
        return call(s.data,path,key,"POST",request,status)
    def slot(_):
        return ask(sim)["decision"]["slot"]

    assert ask(dry)["decision"]["slot"] == 0
    assert ask(dry)["decision"]["slot"] == 0
    assert "plan" not in ask(dry)
    assert ask(sim)["plan"]["status"] == 429
    assert ask(dry)["decision"]["slot"] == 1
    invalid = {"expected":1,"scenario":{"revision":2,"on_miss":"demo","rules":[]}}
    call(s.control,ctl,s.owner,"POST",invalid,400)
    assert call(s.control,ctl,s.owner)["revision"] == 1
    assert ask(dry)["decision"]["slot"] == 1
    answer = ask(sim)["plan"]
    assert json.loads(answer["parts"][0]) == {"ok":True, "attempt":2}
    assert answer["usage"] == {"input":5,"output":8}
    assert ask(sim,409)["decision"]["reason"] == "exhausted"
    other = bearer(s.issue(ttl_seconds=60)["test"])
    assert ask(sim,key=other)["decision"]["slot"] == 0

    file = {"schema":"antigem.rules/v1","id":"parallel","revision":2,"on_miss":"fail",
            "rules":[{"id":"queue","priority":10,"when":{"all":[{"field":"model","eq":"demo-a"}]},
                      "sequence":[[{"text":str(i)},{"finish":"stop"}] for i in range(16)]}]}
    body = {"expected":1,"scenario":file}
    call(s.control,ctl,s.test,"POST",body,401)
    assert call(s.control,ctl,s.owner,"POST",body)["id"] == "parallel"
    call(s.control,ctl,s.owner,"POST",body,409)
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        assert sorted(pool.map(slot,range(16))) == list(range(16))
    assert ask(sim,409)["decision"]["reason"] == "exhausted"
    print("M05: dry run, failure, reload, isolated accounts and 16 distinct reservations passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/retry.yaml").resolve())) as s:
        check(s)
        s.shutdown()
