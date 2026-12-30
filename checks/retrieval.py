"""Reference vectors, scores, label types and revisioned evidence."""
import base64
import json
import math
from pathlib import Path
import struct
import sys
from server import Server,bearer,call

exe=str(Path(sys.argv[1]).resolve())
seed=json.loads(Path("fixtures/retrieval.json").read_text())
ordinary="/openai/v1/embeddings"
gemini="/gemini/v1beta/"
core="/retrieval/v1/"


def verify(s):
    def issue(**params):
        return s.issue(ttl_seconds=600,scopes=["retrieval"],**params)["test"]
    first,other=bearer(issue()),bearer(issue())
    google={"x-goog-api-key":issue(provider="gemini")}
    def post(path,data,status=200,key=first):
        return call(s.data,path,key,"POST",data,status)
    req=dict(input=["red","blue","purple"],model="text-embedding-3-small",dimensions=4)
    post(ordinary,req,403,s.test)
    post(ordinary,req,403,bearer(issue(models=["invisible"])))
    post(ordinary,req|{"dimensions":65},400)
    post(ordinary,req|{"input":[]},400)
    post(ordinary,req|{"encoding_format":"int"},400)
    gold=[[1,0,0,0],[0,1,0,0],[1,1,0,0]]
    assert [v["embedding"]for v in post(ordinary,req)["data"]]==gold
    encoded=post(ordinary,req|{"encoding_format":"base64"})["data"]
    assert [list(struct.unpack("<4f",base64.b64decode(v["embedding"],validate=True))) for v in encoded]==gold
    assert post(ordinary,req|{"input":"red"})["data"][0]["embedding"]==gold[0]
    context="/perplexity/v1/contextualizedembeddings"
    doc=dict(input=[["red","blue"],["red"]],model="pplx-embed-context-v1-0.6b")
    results=post(context,doc)["data"]
    assert [[v["embedding"]for v in item["data"]]for item in results]==[[[1.25,.25],[.25,1.25]],[[1.25,0]]]
    post(context,doc|{"input":["flat"]},400)
    image="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
    media=gemini+"models/gemini-embedding-2:embedContent"
    body={"content":{"parts":[{"text":"red"},{"inlineData":{"mimeType":"image/png","data":image}}]},"outputDimensionality":3}
    assert post(media,body,key=google)["embedding"]["values"]==[1,1,0]
    post(media,{"content":{"parts":[{"fileData":{"fileUri":"https://invalid.example"}}]}},400,google)
    def index(op,status=200,key=first,collection="notes",request=None,**fields):
        payload=dict(collection=collection,command=dict(op=op,**fields))
        if request:payload["request"]=request
        return post(core+"index",payload,status,key)
    index("create",request="create",collection="empty",dimensions=2)
    assert not index("search",collection="empty",vector=[1,1])["matches"]
    for auth in [first,other]:
        assert index("rebuild",request="seed",key=auth)["documents"]==4
    index("search",400,vector=[1])
    index("search",400,vector=[0,0])
    query=[2,1]
    def rank(row):
        a,b=row["vector"]
        return (a*2+b)/(math.hypot(a,b)*math.sqrt(5))
    expected=sorted(seed["documents"],key=lambda row:(-rank(row),row["id"]))
    ranked=index("search",vector=query)["matches"]
    assert [r["id"] for r in ranked]==[r["id"] for r in expected]
    assert all(math.isclose(a["score"],rank(b),abs_tol=1e-12) for a,b in zip(ranked,expected,strict=True))
    assert [r["id"] for r in ranked]==["plum","apple","berry","sky"]
    assert not index("search",vector=query,filter={"group":"none"})["matches"]
    page=index("search",vector=[1,0],filter={"group":"fruit"},limit=1)
    cursor=page["next"]
    second=index("search",vector=[1,0],filter={"group":"fruit"},cursor=cursor,limit=1)
    assert page["matches"][0]["id"]=="apple" and second["matches"][0]["id"]=="berry"
    index("search",409,vector=[1,0],filter={"group":"fruit"},cursor=cursor,limit=1,key=other)
    index("search",409,vector=[0,1],filter={"group":"fruit"},cursor=cursor,limit=1)
    cite=index("file_search",query="red",limit=1)["matches"][0]["citation"]
    assert index("citation",**cite)["verified"]
    index("citation",400,**(cite|{"quote":"incorrect"}))
    upsert=dict(request="new",expected=1,document={"id":"ship","text":"red ship","vector":[1,0],"metadata":{"group":"outside"}})
    index("upsert",400,**(upsert|{"document":upsert["document"]|{"vector":[1,2,3]}}))
    receipt=index("upsert",**upsert)
    assert receipt["revision"]==2 and index("upsert",**upsert)==receipt
    index("upsert",409,**(upsert|{"expected":2}))
    index("citation",409,**cite)
    index("search",409,vector=[1,0],filter={"group":"fruit"},cursor=cursor,limit=1)
    index("remove",request="remove",id="apple",expected=2)
    index("citation",404,**cite)
    assert index("citation",key=other,**cite)["verified"]
    assert index("rebuild",request="restore")["revision"]==4
    assert [r["id"] for r in index("search",vector=query)["matches"]]==[r["id"] for r in expected]
    rerank=post(core+"rerank",{"query":"red","documents":["blue","purple","red","red"]})
    assert [r["index"] for r in rerank["results"]]==[2,3,1,0]
    assert math.isclose(rerank["results"][2]["relevance_score"],1/math.sqrt(2))
    # A deliberate wrong expectation must be detected by the ranking oracle.
    try:
        assert ranked[0]["id"]=="sky"
    except AssertionError:
        pass
    else:
        raise AssertionError("wrong rank")
    ocr="/mistral/v1/ocr"
    invoice={"model":"mistral-ocr-latest","document":{"type":"file","file_id":"invoice"}}
    parsed=post(ocr,invoice)
    assert parsed["errors"]==[{"index":1,"code":"corrupt_page"}]
    table=parsed["pages"][0]["tables"][0]
    assert table["bottom_right_x"]<=parsed["pages"][0]["dimensions"]["width"] and "| Apple | 2 |" in table["content"]
    assert post(ocr,invoice|{"pages":[1]})["pages"]==[]
    post(ocr,invoice|{"pages":[2]},404)
    moderation=post("/openai/v1/moderations",dict(model="omni-moderation-latest",input=["normal","fixture-reject"]))
    assert [r["flagged"] for r in moderation["results"]]==[False,True]
    oq={"type":"choice","name":"team","instructions":"Select","choices":[{"value":"true"},{"value":True}]}
    od=dict(model="gpt-6-luna",input="true",questions=[oq])
    openai="/openai/v1/decisions"
    assert post(openai,od)["answers"][0]["choice"]=="true"
    alternative=post(openai,od,key=first|{"x-mock-seed":"3"})["answers"][0]
    assert alternative["choice"] is True and alternative["confidence"]==.8
    assert post(openai,od|{"input":"fixture-refuse"})["answers"]==[{"name":"team","type":"refusal"}]
    post(openai,od|{"questions":[oq,oq]},400)
    choose=dict(type="choice",instructions="Select",criteria={"billing":"Pay","help":"Ask"})
    score=dict(type="score",instructions="Rate",criteria=["low","mid","high"])
    questions={"group":choose,"rating":score,"flag":dict(type="noul",instructions="Review")}
    for model in ["gemini-decision-1","gemini-decision-2"]:
        result=post(gemini+"decisions",dict(model=model,input="help",questions=questions),key=google)["answers"]
        assert result["group"]["choice"]=="help" and result["rating"]["legend"]["0"]=="low"
        assert result["flag"]["noul"]==.8 and math.isclose(result["rating"]["score"],1.7)
    vertex=bearer(issue(label="sample-project"))
    query=dict(model="gemini-decision-2",input="help",questions=questions)
    for location in ("global","us","eu"):
        endpoint=f"/vertex/v1beta1/projects/sample-project/locations/{location}/decisions"
        assert post(endpoint,query,key=vertex)["answers"]==result
        post(endpoint,query,403,other)
    post(endpoint.replace("/eu/","/bad/"),query,404,vertex)
    post(endpoint,query|{"model":"gemini-decision-1"},404,vertex)
    one=post("/systemone/v1/systemone",dict(model="systemone-fixture",state="billing",questions=questions))["answers"]
    assert one["group"]["confidence"]==.6 and one["flag"]=={"type":"noul","noul":.8}
    assert post(core+"classify",dict(input="help",question=choose))["result"]["choice"]=="help"
    assert math.isclose(post(core+"score",dict(input="value",question=score))["result"]["score"],1.7)
    post(core+"score",dict(input="value",question=score|{"criteria":["low"]}),400)


with Server(exe) as s:
    verify(s)
print("M39: fixed, contextual and multimodal vectors, cosine oracle, replay, OCR, citations, decisions and rebuild passed")
