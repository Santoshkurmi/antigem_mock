"""Wire and export consistency of interactive stream projects."""
from copy import deepcopy
import hashlib
import http.client
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit

from server import Server,call
from chat import frames

exe=str(Path(sys.argv[1]).resolve())
endpoint="/control/v1/streams"


def action(s,op,code=200,**payload):
    return call(s.control,endpoint,s.owner,"POST",dict(action=op,**payload),code)


def project(s,**options):
    fields=dict(family="chat",text=["first","second 🌲","third"],usage=[20,4])
    doc=action(s,"render",**(fields|options))
    doc["schedule"].update(interval_ms=0,headers_ms=0)
    return doc


def compare(s,doc,tmp,expected=None):
    response=action(s,"preview",document=doc)
    plan=response["plan"]
    wire=b"".join(r["bytes"].encode()[:r["length"]] for r in plan["frames"])
    assert hashlib.sha256(wire).hexdigest()==plan["digest"] and len(wire)==plan["length"]
    if expected is not None:assert plan["result"]["text"]==expected
    script=tmp/"stream.json"
    script.write_text(json.dumps(response["timeline"]))
    archive=tmp/"capture"
    if archive.exists():archive.unlink()
    subprocess.run([exe,"timeline",script,"--save",archive],check=True,capture_output=True,timeout=5)
    assert subprocess.check_output([exe,"trace",archive,"--bytes"],timeout=5)==wire
    c=http.client.HTTPConnection("127.0.0.1",urlsplit(s.control).port,timeout=6)
    c.request("POST",endpoint,json.dumps({"action":"play","document":doc}),s.owner|{"Content-Type":"application/json"})
    r=c.getresponse()
    assert r.status==200
    tag=int(r.getheader("x-mock-request-id"))
    try:
        try:raw=r.read()
        except http.client.IncompleteRead as e:
            assert plan["interrupted"]
            raw=e.partial
        else:assert not plan["interrupted"]
    finally:c.close()
    assert raw==wire,(len(raw),len(wire))
    for _ in range(50):
        detail=call(s.control,f"/control/v1/requests/{tag}",s.owner)
        if detail.get("details",{}).get("writes"):break
        time.sleep(.01)
    writes=detail["details"]["writes"]
    assert writes["count"]>0 and writes["http_bytes"]>len(raw)
    assert writes["last_us"]>=writes["released_us"] and len(writes["samples"])<=48
    assert detail["fields"]["stream"]==(doc["transport"]=="sse")
    return plan


def verify(s,tmp):
    call(s.control,endpoint,s.test,"POST",{},401)
    original=project(s)
    source=deepcopy(original)
    plan=compare(s,source,tmp,"firstsecond 🌲third")
    assert {v["at_ms"] for v in plan["frames"]}=={0}
    assert plan["result"]["terminal"] and plan["result"]["usage"]["total_tokens"]==24
    usage=next(i for i,v in enumerate(plan["frames"]) if v["lane"]=="usage")
    assert plan["frames"][usage-1]["lane"]=="stop"
    split=next(v for v in plan["frames"] if "🌲" in v["bytes"])
    raw=split["bytes"].encode()
    assert split["boundaries"][0]==raw.index("🌲".encode())+1
    source["schedule"].update(burst=2,heartbeat_ms=20,jitter_ms=9,first_text_ms=80,slice_bytes=2)
    paced=compare(s,source,tmp,"firstsecond 🌲third")
    assert any(v["lane"]=="heartbeat" for v in paced["frames"])
    diff=action(s,"compare",document=source,baseline=original)
    assert diff["changed"] and not diff["same_payload"]
    for option,answer in [("duplicate","firstfirstsecond 🌲third"),("drop","second 🌲third"),("swap","second 🌲firstthird")]:
        doc=deepcopy(original)
        doc["schedule"]["fault"]={"effect":option,"at":"text"}
        assert action(s,"preview",400,document=doc)["error"]["code"]=="fault_mode_required"
        doc["mode"]="fault"
        compare(s,doc,tmp,answer)
    cut=deepcopy(original)
    cut["mode"]="fault"
    cut["schedule"]["fault"]={"at":"text","occurrence":2,"effect":"cut_bytes","bytes":split["boundaries"][0]}
    shortened=compare(s,cut,tmp,"first")
    assert shortened["interrupted"] and shortened["result"]["errors"]
    tool=project(s,tool=True)
    complete=compare(s,tool,tmp)
    assert json.loads(complete["result"]["arguments"]["0"])=={"id":42}
    tool["mode"]="fault"
    tool["schedule"]["fault"]={"at":"arguments","effect":"partial_arguments"}
    partial=compare(s,tool,tmp)
    assert partial["interrupted"] and not partial["result"]["terminal"]
    for family in ["messages","responses","gemini"]:
        doc=project(s,family=family,thought="Test idea")
        replay=compare(s,doc,tmp,"firstsecond 🌲third")
        assert "Test idea" in replay["result"]["thought"]
    plain=project(s,transport="json")
    compare(s,plain,tmp,"firstsecond 🌲third")
    plain["mode"]="fault"
    plain["schedule"]["fault"]={"at":"text","effect":"duplicate"}
    assert action(s,"preview",400,document=plain)["error"]["code"]=="unsupported_byte_edit"
    # Publish a broken schedule and repair the same active rule.
    broken=deepcopy(original)
    broken["mode"]="fault"
    broken["schedule"]["fault"]={"at":"text","effect":"abort_after"}
    action(s,"publish",document=broken,rule="hello",expected=1)
    assert not frames(s,"Hello")[1]
    action(s,"publish",409,document=original,rule="hello",expected=1)
    action(s,"publish",document=original,rule="hello",expected=2)
    assert frames(s,"Hello")[1]
    print("M26: tied events, after-stop usage, UTF-8 cut, partial arguments, four wire formats, independent socket counts and exact export passed")


with tempfile.TemporaryDirectory() as work:
    with Server(exe,"--scenario",str(Path("examples/preview.yaml").resolve())) as s:
        verify(s,Path(work))
        s.shutdown()
