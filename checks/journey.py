"""Check the application and the simulator against independent expected states."""
from copy import deepcopy
from pathlib import Path
import json
import subprocess
import sys
import tempfile

sys.path.insert(0,str(Path("examples").resolve()))
from support_app import Support, run

exe = str(Path(sys.argv[1]).resolve())
pack = Path("examples/journey.json")
source = json.loads(pack.read_text())


def scripted(path, *opts, error=None):
    p = subprocess.run([exe,"journey",path,"--scripted",*opts],capture_output=True,timeout=80)
    if error:
        assert p.returncode==2 and error.encode() in p.stderr and not p.stdout
        assert b"SECRET_SENTINEL" not in p.stderr
        return
    assert p.returncode==0 and not p.stderr,p.stderr[:80]
    return json.loads(p.stdout)


class Watch(Support):
    def __init__(self, shared=False):
        super().__init__()
        self.shared=shared
        self.seen={}
    def handle(self, req):
        n=req["turn"]
        if req["attempt"]==2:
            assert req["operation"] in self.received
        if n<=18 or n>=9999:
            self.seen[n]=req
        history=json.dumps(req["messages"])
        if req["actor"]=="visitor":
            assert req["view"]["source"] is None and req["attachment"] is None
            assert req["language"]=="ne" and "A0" not in history
            if not self.shared:
                assert req["view"]["search"]=="B01"
        else:
            assert "B01" not in history
            assert req["language"]=="en"
            if n>=3:
                assert "A02" in history and "A01" not in history
        return super().handle(req)


def verify(report):
    west,east=(report["worlds"][k] for k in ["west","east"])
    assert report["status"]=="completed" and report["checkpoint"]["through"]==10000
    assert [s["through"] for s in report["checkpoints"]]==[9800,9900,10000]
    assert not report["pending"] and not report["inactive"]
    assert west==dict(order="A02",indexed="A02",visible_at=None,revision=2,ticket=True,
                      owner="specialist",project="a+b",writes=1,corrections=1)
    assert east==dict(order="B01",indexed="B01",visible_at=None,revision=1,ticket=True,
                      owner="front_desk",project="a-b",writes=0,corrections=0)
    assert report["retries"]==2
    results={r["turn"]:r for r in report["receipts"]}
    assert len(results)==len(report["receipts"])
    assert results[3]["attempts"]==results[11]["attempts"]==2
    assert results[5]["outcome"]=="stale" and results[13]["outcome"]=="current"
    assert [results[n]["outcome"] for n in [4,8,15]]==["denied"]*3
    assert results[9]["outcome"]=="child_canceled" and results[9]["writes"]==0
    assert results[11]["outcome"]=="verified" and results[11]["writes"]==1
    assert results[17]["owner"]=="supervisor" and results[9999]["forwarded"]=="A02"
    assert all(v["visits"]==5000 and v["retired"]>4900 for v in report["users"].values())


def negative(path):
    class Wrong(Watch):
        def handle(self, req):
            result=super().handle(req)
            if req["turn"]==7:
                result["forwarded"]="A01"
            return result
    try:
        run(Wrong(),exe,path,"--until","7")
    except ValueError as e:
        assert str(e)=="unexpected_app_event"
    else:
        raise AssertionError("stale handoff accepted")


def check(tmp):
    def save(data):
        dest=tmp/"data.json"
        dest.write_text(json.dumps(data))
        return dest
    app=Watch()
    actual=run(app,exe,pack)
    verify(actual)
    assert len(app.received)==10000 and app.retries==2
    assert app.transfers=={7:("buyer","A02"),17:("buyer","A02"),9999:("buyer","A02")}
    assert app.seen[1]["attachment"]=="receipt"
    assert app.seen[5]["view"]["search"]=="A01" and app.seen[13]["view"]["search"]=="A02"
    delay=app.seen[9]["at_ms"]+2500
    assert app.seen[10]["at_ms"]<delay<=app.seen[11]["at_ms"]
    assert app.seen[9999]["view"]["source"]=="a+b"
    assert actual==scripted(pack)
    # A second complete application run includes the same two lost replies.
    assert actual==run(Watch(),exe,pack)
    negative(pack)
    restart=save(actual["checkpoints"][0])
    resumed=Watch()
    assert actual==run(resumed,exe,pack,"--resume",restart)
    assert len(resumed.received)==200 and resumed.transfers=={9999:("buyer","A02")}
    paused=scripted(pack,"--until","16")
    branch=scripted(pack,"--resume",save(paused["checkpoint"]),"--choice","17:1","--until","17")
    assert branch["receipts"][-1]["outcome"]=="current" and branch["receipts"][-1]["owner"]=="specialist"
    assert branch["checkpoint"]!=scripted(pack,"--until","17")["checkpoint"]
    scripted(pack,"--resume",save(branch["checkpoint"]),"--choice","17:0",error="journey_checkpoint")
    scripted(pack,"--resume",save(paused["checkpoint"]|{"digest":"bad"}),error="journey_checkpoint")
    for n,attempt,effects in [(3,1,0),(11,2,1)]:
        aborted=run(Watch(),exe,pack,disconnect=(n,attempt))
        assert aborted["status"]=="interrupted" and aborted["pending"]["review"]
        assert aborted["pending"]["effect_recorded"]==(attempt==2)
        assert aborted["worlds"]["west"]["writes"]==effects
        ticket=save(aborted["checkpoint"])
        scripted(pack,"--resume",ticket,error="journey_checkpoint")
        restored=scripted(pack,"--resume",ticket,"--retry","--until","18")
        assert restored==scripted(pack,"--until","18")
    # The application keeps the last pending ticket outside a killed driver.
    survivor=Watch()
    with subprocess.Popen([exe,"journey",pack,"--stdio"],stdin=subprocess.PIPE,stdout=subprocess.PIPE) as proc:
        try:
            for line in proc.stdout:
                event=json.loads(line)
                if (event["turn"],event["attempt"])==(11,2):
                    ticket=save(event["checkpoint"])
                    break
                proc.stdin.write(json.dumps(survivor.handle(event)).encode()+b"\n")
                proc.stdin.flush()
        finally:
            proc.kill()
            proc.wait(timeout=5)
    assert proc.returncode<0 and ticket.exists()
    before=survivor.operations.copy()
    restored=run(survivor,exe,pack,"--resume",ticket,"--retry","--until","12")
    assert survivor.operations==before and restored==scripted(pack,"--until","12")
    assert restored["worlds"]["west"]["writes"]==1
    changed=tmp/"changed.json"
    changed.write_text(json.dumps(source|{"seed":138}))
    scripted(changed,"--resume",ticket,"--retry",error="journey_checkpoint")
    # Shared workspace data does not imply shared memory or write grants.
    shared=deepcopy(source)
    shared["users"]["visitor"]["workspace"]="west"
    visitor=Watch(shared=True)
    linked=run(visitor,exe,save(shared),"--until","14")
    assert visitor.seen[14]["view"]["search"]=="A02"
    assert linked["users"]["visitor"]["summary"]=="B01"
    assert linked["receipts"][3]["outcome"]=="denied"
    limited=deepcopy(source)
    limited["driver"]["steps"]=[{"at":1,"user":"Goodbye"}]
    limited["schedule"]={"2":{"delay_ms":1001}}
    stopped=scripted(save(limited),"--until","8")
    assert stopped["inactive"]==["buyer","visitor"]
    assert [r["outcome"] for r in stopped["receipts"]]==["abandoned","timeout"]
    for update,code in [({"index_lag_ms":60001},"invalid_journey"),
        ({"schema":"antigem.journey/v2"},"invalid_journey"),
        ({"schedule":{"2":{"attachment":"receipt"}}},"invalid_journey"),
        ({"vocabulary":{"SECRET_SENTINEL":"open"}},"unsafe_journey")]:
        scripted(save(source|update),error=code)
    assert scripted(pack,"--until","1")["worlds"]["west"]["order"]=="A01"
    print("M34: 10000 turns twice through app, hierarchy match, corrections, denial, delayed index, interruptions, retry, branch and restart",actual["checkpoint"]["digest"])


with tempfile.TemporaryDirectory() as folder:
    check(Path(folder))
