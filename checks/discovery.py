"""Black-box model picker, pagination, authorization and atomic activation."""
from copy import deepcopy
import json
from pathlib import Path
import sys
from server import Server, call, bearer

o = "/openai/v1/models"
a = "/anthropic/v1/models"
g = "/gemini/v1beta/models"
admin = "/control/v1/catalog"


def names(page):
    return [m["id"] for m in page["data"]]


def verify(s):
    one = s.issue(ttl_seconds=120, models=["demo-a"], pin_catalog=True)
    restricted = bearer(one["test"])
    other = s.issue(ttl_seconds=120, models=["demo-b"])
    akey = {"x-api-key":s.keys["test"], "anthropic-version":"2026-10-21"}
    gkey = {"x-goog-api-key":s.keys["test"]}
    p = call(s.data,o+"?limit=1",s.test)
    assert p == {"object":"list","data":[{"id":"demo-b","object":"model","created":0,"owned_by":"mock"}],
                 "first_id":"demo-b","last_id":"demo-b","has_more":True}
    assert names(call(s.data,o+"?after=demo-b",s.test)) == ["demo-a"]
    assert names(call(s.data,o+"?order=asc",s.test)) == ["demo-a","demo-b"]
    assert names(call(s.data,o,restricted)) == ["demo-a"]
    assert call(s.data,o+"/starter",restricted)["id"] == "demo-a"
    for detail in ["/demo-b","/missing","/../demo-a","/demo-a%2Fx"]:
        call(s.data,o+detail,restricted,expected=404)
    call(s.data,o+"/starter",bearer(other["test"]),expected=404)
    for query in ["after=demo-b","after=missing","limit=0","limit=1&limit=2","order=any"]:
        call(s.data,o+"?"+query,restricted,expected=400)
    assert names(call(s.data,a+"?before_id=demo-a",akey))==["demo-b"]
    call(s.data,a+"?after_id=demo-b&before_id=demo-a",akey,expected=400)
    assert call(s.data,a+"/starter",akey)["created_at"]=="1970-01-01T00:00:00Z"
    for bad in [{}, {"anthropic-version":"invalid"}]:
        call(s.data,a,dict({"x-api-key":s.keys["test"]},**bad),expected=400)
    assert call(s.data,a+"/missing",akey,expected=404)["type"]=="error"
    empty = s.issue(ttl_seconds=60, models=[])
    empty_page = call(s.data,o,bearer(empty["test"]))
    assert empty_page["data"]==[] and not empty_page["has_more"] and empty_page["first_id"] is None
    page=call(s.data,g+"?pageSize=1",gkey)
    assert page["models"][0]["name"]=="models/demo-a"
    assert page["models"][0]["inputTokenLimit"]==8192
    token=page["nextPageToken"]
    next_page=g+"?pageSize=1&pageToken="+token
    assert call(s.data,next_page,gkey)["models"][0]["name"]=="models/demo-b"
    call(s.data,g+"?pageToken="+token,gkey,expected=400)
    call(s.data,next_page,{"x-goog-api-key":one["test"]},expected=400)
    assert call(s.data,g+"/bad",gkey,expected=404)["error"]["status"]=="NOT_FOUND"
    assert call(s.data,g,{},expected=401)["error"]["status"]=="UNAUTHENTICATED"
    assert names(call(s.data,o+"?limit=1",bearer(other["test"])))==["demo-b"]
    call(s.control,"/control/v1/keys/"+str(other["id"]),s.owner,"DELETE")
    call(s.data,o+"?after=demo-b",bearer(other["test"]),expected=401)

    old=call(s.control,admin,s.owner)
    assert "mock-test-" not in json.dumps(old) and "mock-owner-" not in json.dumps(old)
    call(s.control,admin+"/rollback",s.owner,"POST",{"expected":1},409)
    for invalid in [{"id":"demo-b"},{"id":"../bad"},{"aliases":["demo-b"]},
                    {"aliases":["demo-a"]},{"context":0},{"unrecognized":True}]:
        bad=deepcopy(old["catalog"])
        bad["models"][0].update(invalid)
        call(s.control,admin+"/activate",s.owner,"POST",{"expected":1,"catalog":bad},400)
        assert call(s.control,admin,s.owner)==old
    update=deepcopy(old["catalog"])
    update["models"][0]["id"]="manual"
    update["models"][1]["tools"]=not old["catalog"]["models"][1]["tools"]
    update["models"][2]["lifecycle"]="retired"
    body={"expected":1,"catalog":update}
    delta=call(s.control,admin+"/preview",s.owner,"POST",body)
    assert [m["id"] for m in delta["removed"]]==["demo-a"]
    assert [m["id"] for m in delta["added"]]==["manual"]
    assert len(delta["changed"])==2 and call(s.control,admin,s.owner)==old
    assert call(s.control,admin+"/activate",s.owner,"POST",body)==delta
    call(s.control,admin+"/activate",s.owner,"POST",body,409)
    call(s.data,next_page,gkey,expected=400)
    assert call(s.data,o+"/starter",s.test)["id"]=="manual"
    assert call(s.data,o+"/starter",restricted)["id"]=="demo-a"
    assert names(call(s.data,a,akey))==["demo-b"]
    assert names(call(s.data,a+"?lifecycle=retired",akey))==["demo-a"]
    call(s.control,admin+"/rollback",s.owner,"POST",{"expected":2})
    assert call(s.control,admin,s.owner)==dict(old,revision=3)
    assert names(call(s.data,o,restricted))==["demo-a"]
    catalog={"schema":"antigem.catalog/v1","models":[
        {"provider":"openai","id":f"large-{i:04}","context":2048} for i in range(1000)]}
    call(s.control,admin+"/activate",s.owner,"POST",{"expected":3,"catalog":catalog})
    found=[]
    while True:
        cursor="&after="+found[-1] if found else ""
        page=call(s.data,o+"?order=asc&limit=37"+cursor,s.test)
        found.extend(names(page))
        if not page["has_more"]:
            break
    assert found==[m["id"] for m in catalog["models"]]
    assert names(call(s.data,o,restricted))==["demo-a"]
    print("M03: 3 formats, accounts, cursors, stale and invalid changes, pin, rollback and 1000-model walk passed")


if __name__ == "__main__":
    with Server(str(Path(sys.argv[1]).resolve()), "--catalog", str(Path("fixtures/catalog.json").resolve())) as server:
        verify(server)
        server.shutdown()
