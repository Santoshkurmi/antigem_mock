"""Independent graphql-core execution, real HTTP, events and SQLite receipts."""
from copy import deepcopy
import http.client
import json
from pathlib import Path
import socket
import sys
import tempfile
from urllib.parse import urlsplit
from server import Server,call,bearer,raw
from services import exe,manage,inspect,cli
from service_data import request,info,start_project
from service_behavior import install
from service_peers import until

sys.path.insert(0,str(Path("target/protocol-clients").resolve()))
import graphql
assert graphql.__version__=="3.2.6"
project=json.loads(Path("examples/service-graphql.json").read_bytes())
config=project["services"][0]["config"]
endpoint="/services/v1/catalog/graphql"
ctl="/control/v1/service-graphql"
sdl=graphql.build_schema(config["sdl"])
listing="""
query Page($limit:Int!, $cursor:String, $cost:Int! = 500, $visible:Boolean! = true) {
  list: products(first:$limit,maxPrice:$cost,after:$cursor) {
    nodes { ...Details ... on Product { twice: lineTotal(quantity:2) } }
    endCursor hasNextPage total
  }
}
fragment Details on Product { id price name @include(if:$visible) description @skip(if:true) }
"""
buy="""mutation Buy($key:String!){ paid: purchase(id:"p1",quantity:1,key:$key,coupon:"SAVE20"){
   id totalCents items { quantity product { id price stock } }
} }"""
subscription='subscription Stock { productChanged(id:"p1") { id stock } }'
one='{ product(id:"p1"){ id stock price } }'

def run_query(s,q,variables=None,status=200,auth=None,name=None):
    body={"query":q}
    if name:body["operationName"]=name
    if variables is not None:body["variables"]=variables
    return call(s.data,endpoint,auth or s.test,"POST",body,status)

def operator(s,op,status=200,revision=1,**args):
    if op!="status":args.update(expected=revision,service="catalog")
    return call(s.control,ctl,s.owner,"POST",dict(action="graphql_"+op,**args),status)

def valid(s):
    assert not graphql.validate(sdl,graphql.parse(listing))
    doc=graphql.print_ast(graphql.parse(listing))
    graphql.validate_schema(sdl)
    first=run_query(s,doc,{"limit":1})["data"]["list"]
    assert first["total"]==2 and first["hasNextPage"]
    assert first["nodes"]==[dict(id="p1",price=500,name="Blue mug",twice=1000)]
    reference=request(s,"products?filter[price][lte]=500&sort=price&limit=1")[0]
    assert reference["total"]==first["total"] and reference["next"]==first["endCursor"]
    def resolver(root,info,**args):
        return dict(nodes=reference["data"],total=reference["total"],endCursor=reference["next"],hasNextPage=True)
    sdl.type_map["Query"].fields["products"].resolve=resolver
    sdl.type_map["Product"].fields["lineTotal"].resolve=lambda root,info,quantity:root["price"]*quantity
    independent=graphql.graphql_sync(sdl,doc,variable_values={"limit":1})
    assert not independent.errors and independent.data=={"list":first}
    second=run_query(s,doc,dict(limit=1,cursor=first["endCursor"],visible=False))["data"]["list"]
    assert not second["hasNextPage"] and second["endCursor"] is None
    assert second["nodes"]==[dict(id="p2",price=500,twice=1000)]
    other=bearer(s.issue(label="B",scopes=["service"],ttl_seconds=60)["test"])
    b=run_query(s,doc,dict(limit=1),auth=other)["data"]["list"]
    assert b["total"]==1 and b["nodes"][0]["id"]=="p4"
    for auth,cost in [(s.test,600),(other,500)]:
        bad=run_query(s,doc,dict(limit=1,cost=cost,cursor=first["endCursor"]),auth=auth)
        assert bad["data"]["list"] is None and bad["errors"][0]["path"]==["list"]
    result=run_query(s,'{ good:product(id:"p1"){id} bad:product(id:"p2"){id lineTotal(quantity:0)} }')
    assert result["data"]==dict(good={"id":"p1"},bad=None)
    assert result["errors"][0]["path"]==["bad","lineTotal"]
    ops='query A {product(id:"p1"){id}} query B {product(id:"p2"){id}}'
    assert run_query(s,ops,name="B")["data"]["product"]["id"]=="p2"
    assert "errors" in run_query(s,ops,status=400)

def negatives(s):
    for args in ({},{"limit":"1"},{"limit":False},{"limit":21},{"limit":1,"other":0},{"limit":1,"visible":0}):
        assert "errors" in run_query(s,listing,args,400)
    for doc in ['{ product(id:"p1") {cost} }','{ __schema { types {name} } }',
                '{ product(id:"p1") {name @absent} }','query($n:Int!){product(id:$n){id}}',
                '{product(id:"p1"){id}} fragment X on Unknown {id} query Y { __typename }',
                'query{product(id:"p1"){...Cycle}} fragment Cycle on Product {id ...Cycle}',
                '{ products(first:20,maxPrice:900) {nodes {id name price stock description __typename lineTotal(quantity:2)} total hasNextPage endCursor}}',
                '{product(id:"p1"){id id}}', 'subscription{a:productChanged(id:"p1"){id} b:productChanged(id:"p2"){id}}',
                'mutation { a:purchase(id:"p1",quantity:1,key:"left"){id} b:purchase(id:"p2",quantity:1,key:"right"){cost} }']:
        result=run_query(s,doc,status=400)
        assert result["errors"] and "data" not in result
    assert request(s,"products/p1")[0]["stock"]==1
    run_query(s,subscription,status=400)
    operator(s,"run",status=403,key_id=999,request=dict(query=one))
    operator(s,"inspect",status=409,revision=0,config=config)
    operator(s,"inspect",status=400,config=dict(config,sdl=config["sdl"].replace("price: Int!","cost: Int!")))
    changed=operator(s,"inspect",config=dict(config,sdl=config["sdl"].replace("description: String","")))
    assert changed["removed"]==["Product.description: String"]
    assert not changed["added"]
    call(s.control,ctl,s.test,"POST",dict(action="graphql_status"),401)

def stream(s,auth=None):
    target=urlsplit(s.data)
    connection=http.client.HTTPConnection(target.hostname,target.port,timeout=5)
    connection.request("POST",endpoint,json.dumps(dict(query=subscription)),
        {**(auth or s.test),"Accept":"text/event-stream","Content-Type":"application/json"})
    response=connection.getresponse()
    assert response.status==200 and response.getheader("content-type")=="text/event-stream"
    return connection,response

def event(response):
    assert response.readline().strip()==b"event: next"
    line=response.readline()
    assert line.startswith(b"data: ") and response.readline()==b"\n"
    return json.loads(line[6:])["data"]["productChanged"]

def closed(s):
    until(lambda:operator(s,"status")["schemas"][0]["subscriptions"]==0)

def subscription_cases(s):
    streams=[]
    try:
        for _ in range(8):
            c,r=stream(s)
            streams.append((c,r))
            assert event(r)["stock"]==1
        assert operator(s,"status")["schemas"][0]["subscriptions"]==8
        rejected=run_query(s,subscription,status=400,auth={**s.test,"Accept":"text/event-stream"})
        assert rejected["errors"][0]["extensions"]["code"]=="graphql_budget"
    finally:
        for c,r in streams:
            r.close()
            c.close()
    closed(s)
    c,r=stream(s)
    assert event(r)==dict(id="p1",stock=1)
    r.close()
    c.close()
    closed(s)
    g=s.issue(label="default",scopes=["service"],ttl_seconds=60)
    c,r=stream(s,bearer(g["test"]))
    assert event(r)["stock"]==1
    call(s.control,"/control/v1/keys/"+str(g["id"]),s.owner,"DELETE")
    assert r.read()==b""
    c.close()
    closed(s)

def purchase(s):
    c,r=stream(s)
    assert event(r)["stock"]==1
    payload=json.dumps(dict(query=buy,variables={"key":"sale"})).encode()
    header=(f"POST {endpoint} HTTP/1.1\r\nHost: HOST\r\nAuthorization: Bearer KEY\r\n"
            f"Content-Type: application/json\r\nContent-Length: {len(payload)}\r\n\r\n")
    with raw(s,header) as sock:
        sock.sendall(payload[:-3])
        sock.shutdown(socket.SHUT_WR)
        sock.recv(256)
    assert info(s)["events"]==0
    with raw(s,header) as sock:
        sock.sendall(payload)
        assert sock.recv(16,socket.MSG_PEEK).startswith(b"HTTP/1.1 200")
    assert event(r)["stock"]==0
    r.close()
    c.close()
    closed(s)
    assert info(s)["events"]==1
    receipt=run_query(s,buy,dict(key="sale"))["data"]["paid"]
    assert receipt==dict(id="o1",totalCents=400,items=[dict(quantity=1,product=dict(id="p1",price=500,stock=0))])
    assert request(s,"orders/o1")[0]["total_cents"]==400
    assert info(s)["events"]==1
    ordered=run_query(s,'mutation { first:purchase(id:"p2",quantity:1,key:"second"){id} next:purchase(id:"p2",quantity:1,key:"third"){id}}')
    assert ordered["data"]==dict(first={"id":"o2"},next=None) and ordered["errors"][0]["path"]==["next"]

def run():
    with Server(exe,"--services") as s:
        if not inspect(s)["websocket"]:
            manage(s,"preview",400,expected=0,project=project)
            operator(s,"status",404)
            print("M57C: non-realtime build refused GraphQL")
            return
    with tempfile.TemporaryDirectory() as folder:
        ready=Path(folder)/"ready.json"
        options=start_project(folder,source=project)
        with Server(exe,*options,"--ready",str(ready)) as s:
            valid(s)
            negatives(s)
            subscription_cases(s)
            result=cli(ready,"POST",ctl,json.dumps(dict(action="graphql_run",expected=1,key_id=1,service="catalog",request=dict(query=one))))
            assert result==run_query(s,one)
            purchase(s)
            modified=deepcopy(project)
            modified["services"][0]["config"].update(introspection_tenants=["default"])
            install(s,modified)
            intro="{__schema{queryType{name}}}"
            assert run_query(s,intro)["data"]["__schema"]["queryType"]["name"]=="Query"
            b=bearer(s.issue(label="B",scopes=["service"],ttl_seconds=60)["test"])
            run_query(s,intro,status=400,auth=b)
            manage(s,"restore",expected=2)
            run_query(s,intro,status=400)
            assert request(s,"orders/o1")[0]["total_cents"]==400
        with Server(exe,*options) as s:
            assert run_query(s,buy,dict(key="sale"))["data"]["paid"]["id"]=="o1"
            assert info(s)["events"]==2
    print("M57C: graphql-core 3.2.6, S02, cost denial, projected errors, SSE cancellation, lost mutation and rollback passed")

if __name__=="__main__":
    run()
