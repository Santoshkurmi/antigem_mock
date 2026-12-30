"""Independent path, auth, discovery, generation and import samples."""
from copy import deepcopy
from pathlib import Path
from urllib.parse import urlsplit
import hashlib
import http.client
import json
import subprocess
import sys
import tempfile

from server import Server,call,bearer
from tools import tool
from provider_queue import matrix

exe=str(Path(sys.argv[1]).resolve())
control="/control/v1/presets"
catalog="/control/v1/catalog"
# These routes deliberately do not come from the manifest under test.
paths={
    "openrouter":"api/v1/", "deepseek":"v1/", "groq":"openai/v1/", "xai":"v1/",
    "mistral":"v1/", "togetherai":"v1/", "fireworks-ai":"inference/v1/",
    "cerebras":"v1/", "nvidia":"v1/", "alibaba":"compatible-mode/v1/",
    "minimax":"v1/", "zai":"api/paas/v4/", "moonshotai":"v1/", "perplexity":""
}


def command(s,action,status=200,**params):
    return call(s.control,control,s.owner,"POST",dict(action=action,**params),status)


def key(s,name,**options):
    return bearer(s.issue(ttl_seconds=600,scopes=["presets"],provider="openai",label=name,**options)["test"])


def activate(s,manifest,rev):
    preview=command(s,"preview",manifest=manifest,expected=rev)
    assert call(s.control,control,s.owner)["revision"]==rev
    assert command(s,"activate",expected=rev,manifest=manifest,reviewed=preview["review"])["revision"]==rev+1
    return preview


def stream(s,url,headers,request,torn=False):
    target=urlsplit(s.data)
    assert target.hostname=="127.0.0.1"
    c=http.client.HTTPConnection(target.hostname,target.port,timeout=6)
    try:
        c.request("POST",url,json.dumps(request|{"stream":True,"stream_options":{"include_usage":True}}),
                  headers|{"Content-Type":"application/json"})
        r=c.getresponse()
        assert r.status==200 and r.getheader("Content-Type").startswith("text/event-stream")
        try:
            data=r.read()
            assert not torn
        except http.client.IncompleteRead as e:
            assert torn and b"[DONE]" not in e.partial and b"Partial answer" in e.partial
            return
        lines=data.decode().splitlines()
        assert lines[-2:]==["data: [DONE]",""]
        parts=[json.loads(line[6:]) for line in lines[:-2] if line]
        assert len({x["id"] for x in parts})==1 and all(x["model"]=="demo-a" for x in parts)
        assert parts[-1]["usage"]["total_tokens"]==7 and not parts[-1]["choices"]
        return [x["choices"][0] for x in parts[:-1]]
    finally:
        c.close()


def sample(name,prompt="Hello",size="small"):
    return {"model":name+"-"+size,"messages":[{"role":"user","content":prompt}]}


def load_update():
    source=Path("examples/preset-update.json")
    digest=hashlib.sha256(source.read_bytes()).hexdigest()
    def run(path,pin):
        return subprocess.run([sys.executable,"-B","examples/import_presets.py",path,"--reviewed",pin],capture_output=True,timeout=5)
    assert run(source,"0"*64).returncode==1
    with tempfile.TemporaryDirectory() as folder:
        path=Path(folder)/"bad.json"
        path.write_bytes(source.read_bytes().replace(b'demo-a',b'SECRET_SENTINEL'))
        r=run(path,hashlib.sha256(path.read_bytes()).hexdigest())
        assert r.returncode==1 and not r.stdout and b"SECRET_SENTINEL" not in r.stderr
    return json.loads(run(source,digest).stdout)


def exercise(s):
    assert len(matrix())==764
    call(s.control,control,s.test,expected=401)
    doc=command(s,"example")
    assert doc==json.loads(Path("examples/presets.json").read_text())
    first=key(s,"deepseek")
    base="/compatible/deepseek/v1/"
    call(s.data,base+"models",first,expected=404)
    for invalid in [dict(prefix="https://invalid.example/"),dict(parameters=["stream"]),dict(models={"starter":"demo-b"}),
                    dict(parameters=["tools","tools"]),dict(extra="unreviewed"),dict(extends="deepseek")]:
        bad=deepcopy(doc)
        bad["profiles"][0].update(invalid)
        command(s,"preview",400,expected=0,manifest=bad)
    command(s,"preview",400,expected=0,manifest=doc|{"profiles":doc["profiles"][:1]*2})
    command(s,"preview",400,expected=0,manifest=doc|{"attribution":"missing"})
    unknown=deepcopy(doc)
    unknown["profiles"][0]["id"]="openai-chatgpt"
    command(s,"preview",404,expected=0,manifest=unknown)
    command(s,"activate",409,manifest=doc,expected=0,reviewed="unreviewed")
    assert len(activate(s,doc,0)["added"])==28
    command(s,"preview",409,manifest=doc,expected=0)
    call(s.data,base+"models",s.test,expected=403)
    call(s.data,base+"models",key(s,"groq"),expected=403)
    call(s.data,base+"models",bearer("bad"),expected=401)
    call(s.data,base+"models",{"x-api-key":first["Authorization"][7:]},expected=401)
    call(s.data,"/openai/v1/models",first,expected=403)
    for name,prefix in paths.items():
        url=f"/compatible/{name}/{prefix}"
        auth=key(s,name,models=["demo-a"])
        chat=url+"chat/completions"
        shown=call(s.data,url+"models",auth)
        assert shown=={"object":"list","data":[{"object":"model","id":name+"-small","created":0,"owned_by":name}]}
        assert call(s.data,url+"models/"+name+"-small",auth)==shown["data"][0]
        call(s.data,url+"models/"+name+"-large",auth,expected=404)
        call(s.data,chat,auth,"POST",sample(name,size="large"),404)
        call(s.data,chat,auth,"POST",sample(name)|{"provider":"route"},400)
        call(s.data,chat,auth,"POST",sample(name)|{"model":"demo-a"},404)
        plain=call(s.data,chat,auth,"POST",sample(name)|{"temperature":0,"max_tokens":128})
        assert plain["model"]=="demo-a" and plain["id"].startswith("chatcmpl-mock-")
        message=plain["choices"][0]["message"]
        assert message["content"]=="Hello, local client! 🌲" and plain["usage"]["total_tokens"]==7
        assert ("reasoning_content" in message)==(name=="deepseek")
        assert ("citations" in plain)==(name=="perplexity")
        if name=="deepseek":
            assert plain["usage"]["prompt_cache_hit_tokens"]==0 and plain["usage"]["prompt_cache_miss_tokens"]==3
        if name=="perplexity":
            assert plain["citations"]==["mock://sources/fixture"]
        parts=stream(s,chat,auth,sample(name))
        def verify_stream(rows):
            assert [v["finish_reason"] for v in rows]==[None,None,None,"stop"]
            assert "".join(c["delta"].get("content","") for c in rows)==message["content"]
        verify_stream(parts)
        changed=deepcopy(parts)
        changed[-1]["finish_reason"]="length"
        try:
            verify_stream(changed)
        except AssertionError:
            pass
        else:
            raise AssertionError("changed stream accepted")
        stream(s,chat,auth,sample(name,"Interrupt"),True)
        call(s.data,chat,auth,"POST",sample(name,"Throttle"),429)

    # Preserve local models in the independently revisioned catalog.
    snapshot=call(s.control,catalog,s.owner)
    custom=deepcopy(snapshot["catalog"])
    custom["models"].append(dict(provider="openai",id="local",context=2048))
    call(s.control,catalog+"/activate",s.owner,"POST",{"expected":snapshot["revision"],"catalog":custom})
    retained=call(s.control,catalog,s.owner)
    candidate=load_update()
    preview=command(s,"preview",manifest=candidate,expected=1)
    assert preview["source_changed"] and preview["added"]==["deepseek/reviewed-replacement"]
    assert preview["withdrawn"]==["deepseek/deepseek-small"]
    modified=deepcopy(candidate)
    modified["profiles"][1]["models"]["reviewed-replacement"]="local"
    command(s,"activate",409,manifest=modified,expected=1,reviewed=preview["review"])
    command(s,"activate",manifest=candidate,expected=1,reviewed=preview["review"])
    assert command(s,"preview",manifest=modified,expected=2)["remapped"]==["deepseek/reviewed-replacement"]
    call(s.data,base+"models/deepseek-small",first,expected=404)
    call(s.data,base+"models/reviewed-replacement",first)
    command(s,"rollback",expected=2)
    call(s.data,base+"models/deepseek-small",first)
    assert call(s.control,catalog,s.owner)==retained
    stale=deepcopy(doc)
    stale["profiles"][1]["reviewed_on"]="2025-12-30"
    assert activate(s,stale,3)["stale"]==["deepseek"]
    call(s.data,base+"models",first,expected=409)
    command(s,"rollback",expected=4)
    command(s,"quarantine",expected=5,id="deepseek",blocked=True)
    call(s.data,base+"models",first,expected=409)
    call(s.data,"/compatible/groq/openai/v1/models",key(s,"groq"))
    call(s.data,"/openai/v1/chat/completions",s.test,"POST",sample("deepseek")|{"model":"demo-a"})
    command(s,"quarantine",expected=6,id="deepseek",blocked=False)
    call(s.data,base+"models",first)


def tools(s):
    activate(s,command(s,"example"),0)
    for name,prefix in paths.items():
        auth=key(s,name,models=["demo-b"])
        data=sample(name,"Notes","large")|{"tools":[tool]}
        chat=f"/compatible/{name}/{prefix}chat/completions"
        if name in ["minimax","perplexity"]:
            call(s.data,chat,auth,"POST",data,400)
            continue
        response=call(s.data,chat,auth,"POST",data)
        calls=response["choices"][0]["message"]["tool_calls"]
        assert [json.loads(x["function"]["arguments"]) for x in calls]==[{"id":12},{"id":13}]
        feedback={"model":data["model"],"messages":[{"role":"tool","tool_call_id":x["id"],"content":"ok"} for x in reversed(calls)]}
        assert call(s.data,chat,auth,"POST",feedback)["choices"][0]["message"]["content"]=="Both receipts arrived."


for case,scenario in [(exercise,"preview"),(tools,"tools")]:
    with Server(exe,"--scenario",str(Path(f"examples/{scenario}.yaml").resolve())) as s:
        case(s)
print("M36: 338 dispositions, 762 operations, 14 scoped presets, stream errors, tool loops, reviewed update, quarantine and rollback passed")
