"""Compare authoring operations to the independent CLI and a real data client."""
import json
from pathlib import Path
import sys
import tempfile
import subprocess
from server import Server,call
import sessions

exe=str(Path(sys.argv[1]).resolve())
root="/control/v1/editor"
source="/control/v1/scenario/source"
scenario="/control/v1/scenario"


def editor(s,action,status=200,**fields):
    return call(s.control,root,s.owner,"POST",dict(action=action,**fields),status)


def request(text):
    return {"model":"demo-a","messages":[{"role":"user","content":text}]}


def check(s):
    original=call(s.control,source,s.owner)
    call(s.control,source,s.test,expected=401)
    call(s.control,root,s.test,"POST",{"action":"example","name":"hello"},401)
    docs={}
    for name in ["hello","lost-confirmation","one-gib","long-run","templates","probability"]:
        result=editor(s,"example",name=name)
        assert result["valid"] and result["yaml"] and result["json"] and not result["read_only"],(name,result.get("issues"))
        for fmt in ("json","yaml"):
            text=result[fmt]
            copy=editor(s,"parse",format=fmt,source=[text[:10],text[10:]])
            assert copy["fingerprint"]==result["fingerprint"] and copy["document"]==result["document"]
        docs[name]=result["document"]
    zero=editor(s,"evaluate",document=docs["probability"],request=request("Hello"),path="messages[*].text")
    assert zero["distribution"]["counts"][-1]==0 and zero["distribution"]["draws"]==256
    assert zero["sample"]=={"count":1,"values":["Hello"]}
    assert zero==editor(s,"evaluate",document=docs["probability"],request=request("Hello"),path="messages[*].text")
    editor(s,"evaluate",400,document=docs["hello"],request=request("Hello"),path="native.authorization")
    editor(s,"parse",400,format="json",source=['{"id":1,"id":2}'])
    bad=dict(docs["hello"],rules=[dict(docs["hello"]["rules"][0],when={"field":"unknown.path","eq":True})])
    issue=editor(s,"check",document=bad)
    assert not issue["valid"] and issue["issues"][0]["path"]=="/rules/0/when"
    missed=editor(s,"evaluate",document=docs["hello"],request=request("hello"))
    assert not missed["decision"]["winner"] and not missed["plan"]
    test=editor(s,"evaluate",document=docs["hello"],request=request("Hello"))
    assert test["decision"]["winner"]=="greet" and test["plan"]["parts"]==["Hello, local client!"]
    cli=json.loads(subprocess.check_output([exe,"explain","examples/hello.json","--request","fixtures/hello-request.json"]))
    assert test["decision"]==cli
    original_rule=docs["hello"]["rules"][0]
    overlap=docs["hello"]|{"rules":[original_rule,original_rule|{"id":"second","priority":1}]}
    assert "shadowed" in editor(s,"check",document=overlap)["warnings"][0]
    for doc in [dict(docs["hello"],extensions={"x-custom":{"unknown":["abc",14,True]}}),dict(docs["hello"],future_editor={"a":True})]:
        info=editor(s,"check",document=doc)
        assert info["valid"]==("extensions" in doc)
        assert editor(s,"parse",format="yaml",source=[info["yaml"]])["document"]==doc
    unsafe=editor(s,"check",document=dict(docs["hello"],seed=2**61))
    assert unsafe["read_only"] and "document" not in unsafe and str(2**61) in unsafe["json"]
    huge=editor(s,"sample",document=docs["one-gib"],name="ledger")
    samples=huge["samples"]
    assert samples["method"]=="indexed_lines" and samples["bytes"]==2**30 and samples["read"]==3072
    for region,index in zip(samples["regions"],[1,524289,1048576],strict=True):
        assert region["offset"]==(index-1)*1024 and region["row"]==index
        assert len(region["text"])==1024 and region["text"].startswith(f"entry={index} ")
        assert region["text"].endswith(f" end={index}\n")
    notes=editor(s,"sample",document=docs["long-run"],name="notes")
    assert notes["samples"]["bytes"]==3208620
    assert notes["samples"]["digest"]=="94d1e68567319004a2679fb000796bc4e8838afd361c5a54717df5650e000b19"
    assert notes["samples"]["regions"][2]["text"].endswith("[END-10000]\n")
    assert call(s.control,source,s.owner)==original
    assert not call(s.control,"/control/v1/requests",s.owner)["records"]
    assert not sessions.all_runs(s)
    # The reviewed stateful document has to work as an actual tool loop.
    approved=docs["lost-confirmation"]|{"revision":original["revision"]+1}
    call(s.control,scenario,s.owner,"POST",{"expected":original["revision"],"scenario":approved})
    sessions.synthetic(s,True)
    assert call(s.control,source,s.owner)["document"]==approved
    call(s.control,scenario,s.owner,"POST",{"expected":original["revision"],"scenario":approved},409)
    with tempfile.TemporaryDirectory() as folder:
        path=Path(folder)/"case.yaml"
        path.write_text(editor(s,"check",document=approved)["yaml"])
        assert subprocess.check_output([exe,"validate",path]).strip()==b"valid"
    print("M24: six lossless round-trips, dry match and miss, exact draws, unsafe paths, sparse 1 GiB preview, nested samples and tool observer passed")


if __name__=="__main__":
    with Server(exe,"--scenario",str(Path("examples/hello.json").resolve())) as server:
        check(server)
        server.shutdown()
