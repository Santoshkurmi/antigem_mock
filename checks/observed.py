"""Independent L03 transfer and a cancellable L04 producer for a real browser."""
import http.client
import json
from pathlib import Path
import time
from large import Server,EXE,CATALOG,measure,request,CHAT,GOLD,GIB,LONG,NDJSON,publish,repeated,connection,MIB,call,ACTIVE

with Server(EXE,"--require-key","--scenario",str(Path("examples/one-gib.yaml").resolve()),"--catalog",CATALOG,"--connection-timeout","300") as s:
    print(json.dumps({"control":s.control,"credentials":str(s.path)}),flush=True)
    assert input()=="large"
    measure(s,CHAT,request(LONG),GIB,GOLD)
    print("delivered",flush=True)
    assert input()=="controls"
    publish(s,repeated(4*MIB,chunk=1024,tick=5))
    c,r=connection(s,NDJSON,request())
    assert r.readline()
    print("cancel",flush=True)
    try:r.read()
    except http.client.IncompleteRead:pass
    else:raise AssertionError("observer did not stop generator")
    r.close()
    c.close()
    for _ in range(100):
        if not call(s.control,ACTIVE,s.owner):break
        time.sleep(.01)
    assert not call(s.control,ACTIVE,s.owner)
    print("settled",flush=True)
    assert input()=="done"
    s.shutdown()
