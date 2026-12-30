"""Independent loopback coordinator, receipt observer and crash driver."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import http.client
import json
import sqlite3
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit
from server import Server, bearer, call

exe = str(Path(sys.argv[1]).resolve())
control = "/control/v1/team"
peer = "/openai/v1/team"
chat = "/openai/v1/chat/completions"
scenario = str(Path("examples/team.yaml").resolve())
root = "coordinator"
roles = [root, "researcher", "coder", "reviewer", "tester"]
prompt = {"model":"demo-a", "messages":[{"role":"user","content":"Hello"}]}


def view(s):
    return call(s.control, control, s.owner)


def send(s, action, status=200, **fields):
    fields.setdefault("expected", view(s)["version"])
    return call(s.control, control, s.owner, "POST", dict(action=action, **fields), status)


def start(s, reverse=False, capacity=100):
    return send(s, "start", reverse=reverse, capacity=capacity)


def team(s):
    return view(s)["state"]["team"]


def step(s, actor, op, status=200, generation=None, **fields):
    if generation is None:
        generation = team(s)["tasks"][actor]["generation"]
    data = dict(actor=actor, generation=generation, command=dict(op=op, **fields))
    return send(s, "step", status, step=data)


def advance_until(s, op):
    for _ in range(28):
        v = view(s)
        if v["next"]["command"]["op"] == op:
            return v
        send(s, "next", expected=v["version"])
    raise AssertionError("barrier not reached")


def bind(s, actor):
    issued = s.issue(ttl_seconds=60, scopes=["generate"], provider="openai", models=["demo-a"])
    gen = team(s)["tasks"][actor]["generation"]
    v = send(s, "bind", actor=actor, key_id=issued["id"], generation=gen)
    return bearer(issued["test"]) | {"x-mock-actor":actor, "x-mock-run":v["run"],
                                     "x-mock-team-generation":str(gen)}


def check_final(s, spent, first):
    v = view(s)["state"]
    t = v["team"]
    assert (v["active"], v["reserved"], v["spent"]) == (0, 0, spent)
    assert len(t["accepted"]) == 4 and t["accepted"][0][0] == first
    assert sorted(t["accepted"]) == sorted([[r,t["tasks"][r]["generation"]] for r in roles[1:]])
    assert all(x["status"] == "accepted" for x in t["tasks"].values())
    assert (t["effect"],t["writes"],t["revision"]) == ("verified",1,3)
    assert t["checks"] == [False, True] and t["joined"] and t["approved"] and t["conflicts"] == 1
    assert v["files"] == {"src/sum.ts":"// public API\nexport const sum = (a,b) => a+b;\n",
                          "tests/private.ts":"assert(sum(3,2) === 5);\n"}
    assert t["canceled"] == 0
    log = t["tasks"][root]["history"]
    assert sorted(h["child"] for h in log if h["event"]=="manager_result") == ["coder","researcher","reviewer"]
    assert [h["event"] for h in t["tasks"]["reviewer"]["history"] if h.get("child")] == ["handoff","handoff_returned"]


def scripted(s):
    for reverse in (False, True):
        start(s, reverse)
        before = advance_until(s, "write")
        assert before["state"]["team"]["effect"] == "pending"
        send(s, "next", 504)
        assert team(s)["effect"] == "unknown"
        step(s, root, "write", 409)
        send(s, "start", 409, capacity=100, reverse=False)
        step(s, root, "probe")
        step(s, root, "probe", 409)
        check_final(s, 27, "coder" if reverse else "researcher")
        try:
            check_final(s, 26, "coder" if reverse else "researcher")
        except AssertionError:
            pass
        else:
            raise AssertionError("wrong spend accepted")


def coordinator(s):
    call(s.control, control, s.test, expected=401)
    viewer = call(s.control, "/control/v1/viewers", s.owner, "POST", {"action":"create","seconds":60}, 201)
    call(s.control, control, bearer(viewer["viewer"]), expected=403)
    start(s)
    step(s,root,"join",400,claim="success")
    send(s, "bind", 403, actor=root, generation=1, key_id=s.keys["id"])
    call(s.data, peer, s.test, "POST", {"action":"context"}, 403)
    # A role-like hint and model prose confer no membership or proof of work.
    unknown = call(s.data, chat, s.test | {"x-mock-actor":"coder"}, "POST", prompt)
    assert unknown["choices"][0]["message"]["content"] == "unknown"
    assert view(s)["unknown"] == 1
    actors = {root:bind(s,root)}
    def ask(actor):
        headers = actors[actor]
        context = call(s.data, peer, headers, "POST", {"action":"context"})
        body = {"model":"demo-a","messages":[{"role":"user","content":json.dumps(context["input"])}]}
        answer = call(s.data, chat, headers, "POST", body)
        return answer["choices"][0]["message"]["content"]
    assert ask(root) == "delegate"
    for child in roles[1:4]:
        step(s, root, "dispatch", child=child, ttl=5000)
        actors[child] = bind(s,child)
    assert view(s)["state"]["active"] == 3
    assert [team(s)["tasks"][r]["budget"] for r in roles] == [20,15,35,20,10]
    assert view(s)["state"]["reserved"] == 82
    a = actors["researcher"]
    for wrong in [{"x-mock-actor":"coder"},{"x-mock-run":"other"},{"x-mock-team-generation":"2"},s.test]:
        call(s.data, peer, a | wrong, "POST", {"action":"context"}, 403)
    call(s.data, chat, {"Authorization":a["Authorization"]}, "POST", prompt, 403)
    call(s.data, chat, a, "POST", prompt | {"model":"demo-b"}, 403)
    call(s.data, chat, a, "POST", prompt | {"tools":[]}, 403)
    notes = call(s.data, peer, a, "POST", {"action":"context"})
    assert list(notes["input"]) == ["public_notes"] and notes["task"]["tools"] == ["public_notes"]
    assert "private.ts" not in json.dumps(notes)
    call(s.data, peer, a, "POST", {"action":"return"}, 409)
    call(s.data, peer, a, "POST", {"action":"return","claim":"SECRET_SENTINEL"}, 400)
    with ThreadPoolExecutor(2) as pool:
        notes, proposal = pool.map(ask, ["researcher","coder"])
    assert (notes, proposal) == ("preserve comments", "propose")
    step(s, "coder", "dispatch", 403, child=root, ttl=1)
    step(s, "reviewer", "write", 403)
    step(s, root, "join", 409)
    step(s, "coder", "read")
    step(s, "coder", proposal, base=1)
    verdict = ask("reviewer")
    assert verdict == "decline"
    step(s, "reviewer", verdict)
    step(s, "coder", "propose", base=1)
    assert team(s)["conflicts"] == 1
    context = call(s.data, peer, actors["coder"], "POST", {"action":"context"})
    assert context["input"]["revision"] == 2 and context["input"]["declined"]
    step(s, "coder", "read")
    step(s, "coder", "propose", base=2)
    step(s, "reviewer", "dispatch", 409, child="tester", ttl=5)
    def finish(actor):
        return call(s.data, peer, actors[actor], "POST", {"action":"return"})
    simultaneous(s, peer, actors["coder"], {"a":{"action":"return"},"b":{"action":"return"}})
    call(s.data, chat, actors["coder"], "POST", prompt, 409)
    call(s.data, peer, actors["coder"], "POST", {"action":"return"}, 409)
    step(s, "reviewer", "dispatch", child="tester", ttl=500)
    actors["tester"] = bind(s, "tester")
    call(s.data, chat, actors["reviewer"], "POST", prompt, 409)
    assert ask("tester") == "begin_check"
    ctx = call(s.data, peer, actors["tester"], "POST", {"action":"context"})
    assert ctx["task"]["depth"] == 2 and ctx["task"]["parent"] == "reviewer"
    assert list(sorted(ctx["input"])) == ["postimage","simulated"]
    step(s, "reviewer", "approve", 409)
    for _ in range(2):
        step(s, "tester", "begin_check")
        step(s, "tester", "end_check")
    finish("tester")
    step(s, "reviewer", "approve", 409)
    finish("researcher")
    verdict = ask("reviewer")
    assert verdict == "approve"
    step(s, "reviewer", verdict)
    finish("reviewer")
    step(s, root, "join")
    step(s, root, "begin_write")
    step(s, root, "write", 504)
    step(s, root, "probe")
    check_final(s, 33, "coder")


def simultaneous(s, path, headers, bodies):
    def submit(item):
        name, body = item
        u = urlsplit(s.control if path == control else s.data)
        assert u.scheme == "http" and u.hostname == "127.0.0.1"
        c = http.client.HTTPConnection(u.hostname, u.port, timeout=5)
        try:
            c.request("POST", path, json.dumps(body), headers | {"Content-Type":"application/json"})
            r = c.getresponse()
            r.read()
            return name, r.status
        finally:
            c.close()
    with ThreadPoolExecutor(2) as pool:
        results = list(pool.map(submit, bodies.items()))
    assert sorted(dict(results).values()) == [200,409]
    return next(name for name,status in results if status==409)


def race(s):
    # Only one child fits after reserving the coordinator and tester.
    v = start(s, capacity=50)
    bodies = {child: {"action":"step","expected":v["version"],
                      "step":{"actor":root,"generation":1,"command":{"op":"dispatch","child":child,"ttl":100}}}
              for child in ["researcher","reviewer"]}
    rejected = simultaneous(s, control, s.owner, bodies)
    err = step(s, root, "dispatch", 409, child=rejected, ttl=1)
    assert err["error"]["code"] == "team_budget"
    assert view(s)["state"]["active"] == 1
    send(s, "advance", ms=100)
    assert view(s)["state"]["active"] == 0
    step(s, root, "cancel")


def interrupt(s):
    start(s)
    advance_until(s, "read")
    step(s, "researcher", "fail")
    assert team(s)["tasks"]["coder"]["status"] == "running"
    step(s, root, "join", 409)
    step(s, root, "dispatch", child="researcher", ttl=200)
    step(s, "researcher", "return", 409, generation=1)
    advance_until(s, "begin_check")
    for _ in range(3):
        send(s, "next")
    assert team(s)["checking"] and team(s)["checks"] == [False]
    step(s, root, "cancel")
    step(s, "tester", "end_check", 409)
    assert team(s)["canceled"] == 3 and view(s)["state"]["reserved"] == 0
    assert team(s)["writes"] == 0


def recovery(db):
    args = (exe,"--team",str(db))
    with Server(*args) as s:
        start(s)
        advance_until(s,"read")
        busy = subprocess.run([exe,"serve","--team",str(db)], capture_output=True,timeout=8)
        assert busy.returncode == 2 and b"team_busy" in busy.stderr, busy.stderr[:60]
        headers = bind(s,"coder")
        call(s.data, peer, headers, "POST", {"action":"return","claim":"SECRET_SENTINEL"}, 400)
        old = team(s)["tasks"]
        s.proc.kill()
        s.proc.wait()
    with Server(*args) as s:
        assert view(s)["durable"]
        assert team(s)["tasks"]["coder"]["generation"] == 2
        for role in roles:
            assert team(s)["tasks"][role]["tools"] == old[role]["tools"]
        call(s.data, peer, headers, "POST", {"action":"context"}, 401)
        step(s,"coder","return",409,generation=1)
        advance_until(s,"join")
        accepted = team(s)["accepted"]
        s.proc.kill()
        s.proc.wait()
    with Server(*args) as s:
        assert team(s)["accepted"] == accepted
        advance_until(s,"write")
        send(s,"next",504)
        s.proc.kill()
        s.proc.wait()
    with Server(*args) as s:
        assert team(s)["effect"] == "unknown" and view(s)["next"] is None
        step(s,root,"write",409)
        step(s,root,"cancel")
        send(s,"start",409,capacity=100,reverse=False)
        step(s,root,"probe")
        assert team(s)["effect"] == "verified" and team(s)["writes"] == 1
        assert view(s)["state"]["reserved"] == 0
    with Server(*args) as s:
        start(s)
        advance_until(s,"write")
        s.proc.kill()
        s.proc.wait()
    with Server(*args) as s:
        assert team(s)["effect"] == "unknown" and view(s)["next"] is None
        step(s,root,"probe")
        assert team(s)["effect"] == "absent" and team(s)["writes"] == 0
        step(s,root,"begin_write")
        step(s,root,"write",504)
        step(s,root,"probe")
        check_final(s,28,"researcher")
    assert db.stat().st_mode & 0o777 == 0o600
    for marker in [b"mock-test-",b"mock-owner-",b"SECRET_SENTINEL"]:
        assert marker not in db.read_bytes()
    db.chmod(0o644)
    denied = subprocess.run([exe,"serve","--team",str(db)], capture_output=True,timeout=6)
    assert denied.returncode == 2 and b"private_file_required" in denied.stderr
    db.chmod(0o600)
    for sql,code in [("UPDATE team SET format=2",b"team_version"),
                     ("UPDATE team SET format=1,data=x'00'",b"team_integrity")]:
        with sqlite3.connect(db) as con:
            con.execute(sql)
        con.close()
        result = subprocess.run([exe,"serve","--team",str(db)], capture_output=True,timeout=6)
        assert result.returncode == 2 and code in result.stderr


if __name__ == "__main__":
    with Server(exe, "--scenario", scenario) as s:
        coordinator(s)
        scripted(s)
        race(s)
        interrupt(s)
    with tempfile.TemporaryDirectory() as folder:
        recovery(Path(folder).resolve()/"team.db")
    print("M32: coordinator, both orders, budget race, interruption, restart, stale actors and independent readback passed")
