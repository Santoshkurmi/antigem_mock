"""Independent clients for the virtual local servers. No libraries that load weights."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlsplit
import http.client
import json
import os
import sys
import time

from server import Server,bearer,call

exe=str(Path(sys.argv[1]).resolve())
ctl="/control/v1/local"
clock="/control/v1/clock"
oll="/local/ollama/api/"
lm="/local/lmstudio/api/v1/"
pull=oll+"pull"
gen=oll+"generate"
chat=oll+"chat"
tiny={"model":"tiny"}
medium={"model":"medium"}
prompt=tiny|{"prompt":"hello"}
messages=[{"role":"user","content":"hello"}]


def manage(s,op,identity,code=200,**extra):
    revision=call(s.control,ctl,s.owner)["revision"]
    return call(s.control,ctl,s.owner,"POST",dict(expected=revision,action=op,key_id=identity,**extra),code)


def start(s,**opts):
    k=s.issue(ttl_seconds=600,scopes=["local"])
    manage(s,"start",k["id"],**opts)
    return k["id"],bearer(k["test"])


def tick(s,op,**opts):
    rev=call(s.control,clock,s.owner)["revision"]
    return call(s.control,clock,s.owner,"POST",dict(id=f"time-{rev}",expected=rev,op=op,**opts))


def state(s,i):
    return call(s.control,ctl,s.owner)["nodes"][str(i)]


def wait(s,i,predicate):
    end=time.monotonic()+4
    while time.monotonic()<end:
        data=state(s,i)
        if predicate(data):return data
        time.sleep(.01)
    raise AssertionError(data)


def issue(s,url,auth,body=None):
    host=urlsplit(s.data)
    assert host.hostname=="127.0.0.1"
    conn=http.client.HTTPConnection("127.0.0.1",host.port,timeout=6)
    conn.request("POST" if body else "GET",url,json.dumps(body) if body else None,auth|{"Content-Type":"application/json"})
    r=conn.getresponse()
    assert r.status==200 and r.getheader("Cache-Control")=="no-store",(url,r.status)
    return conn,r


def read(s,url,key,body=None,mime="application/x-ndjson"):
    c,r=issue(s,url,key,body)
    try:
        assert r.getheader("Content-Type").startswith(mime)
        buf=b""
        while data:=r.read(3):
            buf+=data
            assert len(buf)<65536
        return buf.decode()
    finally:
        r.close()
        c.close()


def path_check(s):
    _,a=start(s)
    marker=Path(os.environ["TMPDIR"])/"weight-marker-m38.gguf"
    (marker.parent/"observer-control-m38").write_text("independent sentinel")
    for model in [str(marker),"../weight-marker-m38.gguf","https://invalid.example/model"]:
        call(s.data,pull,a,"POST",{"model":model},404)
    assert len(call(s.data,oll+"tags",a)["models"])==1
    body={"model":"tiny","stream":False}
    call(s.data,pull,a,"POST",body)
    call(s.data,gen,a,"POST",body|{"prompt":"hello"})
    manage(s,"reset",2)


def verify(s):
    call(s.control,ctl,s.test,expected=401)
    manage(s,"start",1,403)
    i,a=start(s,memory=4,metrics=True)
    j,b=start(s,memory=6)
    assert state(s,i)["models"]["tiny"]["state"]=="unloaded"
    assert call(s.data,oll+"version",a)["version"]=="0.40.26"
    call(s.data,oll+"version",s.test,expected=403)
    tags=call(s.data,oll+"tags",a)["models"]
    assert [x["name"] for x in tags]==["tiny"]
    assert call(s.data,oll+"show",a,"POST",tiny)["details"]["family"]=="mock"
    call(s.data,oll+"show",a,"POST",medium,404)
    call(s.data,gen,a,"POST",prompt,503)
    call(s.data,"/local/vllm/health",a,expected=503)
    tick(s,"pause")
    c,r=issue(s,pull,a,medium)
    assert json.loads(r.readline())["completed"]==0
    assert state(s,i)["models"]["medium"]["state"]=="loading"
    call(s.data,pull,a,"POST",medium,429)
    r.close()
    c.close()
    canceled=wait(s,i,lambda v:v["canceled"]==1)
    assert canceled["reserved"]==0 and not canceled["models"]["medium"]["installed"]
    # Independent models can pull concurrently within the memory ceiling.
    p,x=issue(s,pull,b,tiny)
    q,y=issue(s,pull,b,medium)
    assert json.loads(x.readline())["status"]==json.loads(y.readline())["status"]=="pulling manifest"
    assert state(s,j)["reserved"]==6
    tick(s,"advance",ms=100)
    assert json.loads(x.readline())==json.loads(y.readline())=={"status":"success"}
    for conn,response in [(p,x),(q,y)]:
        response.close()
        conn.close()
    assert state(s,j)["completed"]==2
    tick(s,"resume")
    load=call(s.data,lm+"models/load",a,"POST",tiny|{"context_length":4096})
    assert load["status"]=="loaded"
    assert call(s.data,lm+"models",a)["models"][0]["loaded_instances"][0]["id"]==load["instance_id"]
    assert call(s.data,oll+"ps",a)["models"][0]["name"]=="tiny"
    assert call(s.data,gen,a,"POST",tiny)["done_reason"]=="load"
    assert call(s.data,oll+"embed",a,"POST",tiny|{"input":["abc","ab"]})["embeddings"]==[[0,1],[1,0]]
    call(s.data,gen,a,"POST",prompt|{"options":{"gpu":2}},400)
    call(s.data,chat,a,"POST",tiny|{"messages":messages,"options":{"top_k":0}},400)
    for url,body in [(gen,prompt),(chat,tiny|{"messages":messages})]:
        data=read(s,url,a,body|{"options":{"temperature":0.3,"num_predict":10}})
        rows=[json.loads(line) for line in data.splitlines()]
        assert [row["done"] for row in rows]==[False,True] and rows[-1]["done_reason"]=="stop"
        assert rows[0].get("response",rows[0].get("message",{}).get("content"))=="Local response"
        assert call(s.data,url,a,"POST",body|{"stream":False})["eval_count"]==2
    # Stop one in-flight generation and wait for the single queued reader.
    tick(s,"pause")
    c,r=issue(s,gen,a,prompt)
    assert not json.loads(r.readline())["done"]
    call(s.data,gen,a,"POST",prompt,429)
    assert "mock_running 1" in read(s,"/local/vllm/metrics",a,mime="text/plain")
    with ThreadPoolExecutor(1) as pool:
        queued=a|{"x-mock-queue":"wait"}
        future=pool.submit(call,s.data,gen,queued,"POST",prompt|{"stream":False})
        wait(s,i,lambda v:v["queue_depth"]==1)
        assert "mock_waiting 1" in read(s,"/local/llama/metrics",a,mime="text/plain")
        call(s.data,gen,queued,"POST",prompt,429)
        r.close()
        c.close()
        wait(s,i,lambda v:v["queue_depth"]==0 and v["canceled"]==2 and v["models"]["tiny"]["state"]=="busy")
        tick(s,"advance",ms=30)
        assert future.result(timeout=6)["done"]
    tick(s,"resume")
    call(s.data,"/local/llama/metrics",b,expected=404)
    for host in ["lmstudio","vllm","llama"]:
        base="/local/"+host+"/"
        assert call(s.data,base+"v1/models",a)["data"][0]["id"]=="tiny"
        endpoints=[("chat/completions",tiny|{"messages":messages})]
        if host!="lmstudio":
            assert call(s.data,base+"health",a)["status"]=="ok"
            endpoints.append(("completions",prompt))
        for end,body in endpoints:
            url=base+"v1/"+end
            reply=call(s.data,url,a,"POST",body|{"top_k":5,"max_tokens":16})
            assert reply["choices"][0]["finish_reason"]=="stop"
            rows=read(s,url,a,body|{"stream":True},mime="text/event-stream").splitlines()
            assert rows[-2]=="data: [DONE]" and json.loads(rows[-4][6:])["choices"][0]["finish_reason"]=="stop"
    assert call(s.data,"/local/llama/slots",a)[0]["is_processing"] is False
    assert call(s.data,"/local/llama/completion",a,"POST",prompt|{"n_predict":4})["content"]=="Local response"
    remember=call(s.data,lm+"chat",a,"POST",tiny|{"input":"remember red"})
    follow=tiny|{"input":"recall","previous_response_id":remember["response_id"],"store":False}
    result=call(s.data,lm+"chat",a,"POST",follow)
    assert result["output"][0]["content"]=="red" and "response_id" not in result
    call(s.data,lm+"chat",b,"POST",follow,409)
    assert call(s.data,lm+"models/unload",a,"POST",{"instance_id":load["instance_id"]})["status"]=="unloaded"
    call(s.data,gen,a,"POST",tiny)
    call(s.data,lm+"chat",a,"POST",follow,409)
    assert call(s.data,gen,a,"POST",tiny|{"keep_alive":0})["done_reason"]=="unload"
    call(s.data,gen,a,"POST",tiny)
    # Lose the successful pull acknowledgment and retry without allocating twice.
    c,r=issue(s,pull,a,medium|{"stream":False})
    r.close()
    c.close()
    count=state(s,i)["completed"]
    assert call(s.data,pull,a,"POST",medium|{"stream":False})=={"status":"success"}
    view=state(s,i)
    assert view["completed"]==count and view["evictions"]==1 and view["reserved"]==4
    assert view["models"]["tiny"]["state"]=="evicted"
    call(s.data,gen,a,"POST",prompt,503)
    call(s.data,pull,a,"POST",{"model":"broken","stream":False},400)
    assert state(s,i)["models"]["broken"]["state"]=="failed"
    call(s.data,oll+"delete",a|{"Content-Type":"text/plain"},"DELETE",medium,415)
    call(s.data,oll+"delete",a,"DELETE",medium)
    assert call(s.data,oll+"tags",a)["models"]==tags
    tick(s,"pause")
    c,r=issue(s,pull,a,medium)
    r.readline()
    manage(s,"stop",i)
    try:
        r.read()
    except http.client.IncompleteRead:
        pass
    else:
        raise AssertionError("stopped generation incorrectly completed")
    r.close()
    c.close()
    call(s.data,oll+"tags",a,expected=503)
    manage(s,"restart",i)
    assert state(s,i)["reserved"]==0
    assert state(s,j)["models"]["medium"]["installed"]
    manage(s,"restart",j)
    assert state(s,j)["models"]["medium"]["installed"] and state(s,j)["reserved"]==0
    manage(s,"reset",j)
    assert not state(s,j)["models"]["medium"]["installed"]
    manage(s,"drop",j)
    assert str(j) not in manage(s,"drop",i)["nodes"]
    k,small=start(s,memory=2)
    call(s.data,pull,small,"POST",medium|{"stream":False},507)
    assert state(s,k)["reserved"]==0
    manage(s,"drop",k)
    print("M38: local inventory, fragmented NDJSON, competing pulls, warmup, queue, sessions, eviction, failure and clean restart passed")


with Server(exe) as s:
    (path_check if sys.argv[2:]==["--paths"] else verify)(s)
