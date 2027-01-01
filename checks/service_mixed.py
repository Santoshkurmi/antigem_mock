"""Correlate four independent views of one write amid unrelated local traffic."""
from copy import deepcopy
import json
from pathlib import Path
import tempfile

from server import Server, call, bearer
from services import exe, manage, inspect, cli, project as minimum, item, expected
from service_data import order, info, admin, start_project
from service_journeys import Peer, send, who, work, control, activate, status
import service_grpc as rpc
import service_compat as web
import service_mqtt as mqtt
import graphql

project = json.loads(Path("examples/service-mixed.json").read_text())
receipt = project["services"][4]["config"]
schema = graphql.build_schema(receipt["sdl"])
query = 'query Receipt($key:ID!){ order(id:$key){id totalCents} }'
payload = dict(query=query, variables={"key":"o1"})
endpoint = "/services/v1/receipt/graphql"
ctl = "/control/v1/service-graphql"


def draft(run, actor="ada", **changes):
    return dict(project=project["id"], run=run, tenant="default", actor=actor, order=order, **changes)


def read(s, row, code=200, key=None, body=payload):
    return call(s.data, endpoint, {**(key or s.test), **who(row)}, "POST", body, code)


def observe(s, ready):
    a = work(s,"begin",request=draft("north"))
    b = work(s,"begin",request=draft("south","bea"))
    read(s,a,403)
    peer = Peer(s,headers=who(a))
    peer.join("orders")
    record, event = send(s,a)
    frame = peer.event("order_created")
    assert frame["id"] == frame["data"]["event_id"] == event
    assert frame["data"]["correlation"] == a["correlation"]
    assert frame["data"]["order"] == record["id"] == "o1"
    assert frame["data"]["total_cents"] == record["total_cents"] == 1120
    # Acknowledge only after the other buyer has completed and a different
    # listener has stopped. Neither step should release the blocked observer.
    assert work(s,"execute",run="south")["passed"]
    assert rpc.op(s,"stop")["closed"]
    assert not work(s,"status",run="north")["acknowledged"]
    rest = call(s.data,"/services/v1/shop/api/orders/o1",{**s.test,**who(a)})
    assert rest == record
    resolver = lambda _,id: dict(id=id,totalCents=rest["total_cents"])
    target = graphql.graphql_sync(schema,query,root_value={"order":resolver},variable_values={"key":"o1"})
    assert not target.errors and read(s,a) == target.formatted
    body = dict(action="graphql_run",expected=1,service="receipt",key_id=1,request=payload,run="north",actor="ada")
    assert cli(ready,"POST",ctl,json.dumps(body)) == target.formatted
    call(s.control,ctl,s.owner,"POST",dict(body,expected=0),409)
    peer.ack(frame["sequence"])
    reply = status(s,a)
    assert reply["journey"]["event_id"] == event and reply["journey"]["total_cents"] == 1120
    assert event in reply["choices"][0]["message"]["content"]
    assert work(s,"status",run="north")["passed"]
    assert send(s,a) == (record,event)
    other = s.issue(label="default",ttl_seconds=80,scopes=["service"])
    read(s,dict(a,actor="bea"),403)
    read(s,a,403,key=bearer(other["test"]))
    read(s,a,403,body=dict(payload,variables={"key":"o2"}))
    read(s,a,400,body=dict(query='mutation { purchase(id:"p1"){id} }'))
    control(s,"pause",run="north")
    read(s,a,403)
    control(s,"resume",run="north")
    peer.close()
    n = info(s,"north")
    assert n["counts"]["orders"] == n["receipts"] == n["events"] == 1
    assert n["schema_version"] == 1
    admin(s,"reset","north",status=409)
    control(s,"revoke",run="south")
    assert admin(s,"reset","south")["counts"]["orders"] == 0
    read(s,b,403)
    assert info(s,"north") == n and read(s,a) == target.formatted
    work(s,"begin",request=draft("abandoned",paused=True))
    control(s,"revoke",run="abandoned")
    work(s,"execute",403,run="abandoned")
    assert info(s,"abandoned")["counts"]["orders"] == 0


def shared(s,ready):
    mqtt.op(s,"start",key_id=1)
    rpc.op(s,"start",key_id=1)
    web.op(s,"start",key_id=1)
    ports = [mqtt.ticket(s)["port"],rpc.op(s,"ticket")["port"],web.op(s,"ticket")["port"]]
    assert len(set(ports)) == 3
    with mqtt.device(mqtt.ticket(s)) as (_,subscribe,_,receive):
        subscribe("weather/+")
        with mqtt.device(mqtt.ticket(s,"sensor")) as (_,_,publish,_):
            publish("weather/now","rain")
            receive("rain",1)
            rpc.console(s,ready)
            observe(s,ready)
            assert rpc.listener(s) is None
            assert web.op(s,"play",call=dict(protocol="http2",method="REPORT",path="/fixture",expect_status=200))["passed"]
            assert web.op(s,"stop")["closed"]
            publish("weather/now","sun")
            receive("sun",1)
    mqtt.op(s,"stop")
    work(s,"begin",request=draft("pending",fault="socket"))
    pending = work(s,"execute",run="pending")
    assert pending["committed"] and pending["pending"] == ["publish"]
    return pending["event_id"]


def run():
    with Server(exe,"--services") as s:
        if not inspect(s)["websocket"]:
            manage(s,"preview",400,expected=0,project=project)
            activate(s,minimum)
            assert call(s.data,item,s.test) == expected
            print("M58: absent adapters refused, inventory restored")
            return
        assert graphql.__version__ == "3.2.6"
        for change in [dict(source="listings"),dict(journey_read=False),
                       dict(introspection_tenants=["default"]),dict(sdl=receipt["sdl"].replace("totalCents","items"))]:
            invalid = deepcopy(project)
            invalid["services"][4]["config"].update(change)
            manage(s,"preview",400,project=invalid,expected=0)
    with tempfile.TemporaryDirectory() as folder:
        ready = Path(folder)/"ready.json"
        opts = start_project(Path(folder),"suite",project)
        with Server(exe,*opts,"--ready",str(ready)) as s:
            event = shared(s,ready)
        with Server(exe,*opts) as s:
            pending = draft("pending")
            work(s,"begin",409,request=pending)
            recovered = work(s,"begin",request=pending,recover=True)
            assert recovered["paused"] and recovered["event_id"] == event
            read(s,recovered,403)
            control(s,"resume",run="pending")
            final = work(s,"execute",run="pending")
            assert final["passed"] and final["event_id"] == event
            assert read(s,final)["data"]["order"]["totalCents"] == 1120
            assert info(s,"pending")["receipts"] == info(s,"pending")["counts"]["orders"] == 1
            assert not mqtt.op(s,"status")["brokers"] and rpc.listener(s) is None and web.status(s) is None
            manage(s,"drain",expected=1)
            activate(s,minimum)
            assert call(s.data,item,s.test) == expected
            call(s.data,endpoint,s.test,"POST",payload,404)
    print("M58: REST, GraphQL, event and chat matched o1 at 1120 cents, one commit, reset, cancellation, shared listeners, restart and withdrawal passed")


if __name__ == "__main__":
    run()
