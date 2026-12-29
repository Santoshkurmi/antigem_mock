"""Callers only return synthetic receipts. No tool or shell is invoked."""
from pathlib import Path
from urllib.parse import urlsplit
from server import Server,call,bearer
from chat import chat_path
import http.client
import json
import sys
import time

tool={"type":"function","function":{"name":"read_note","parameters":{"type":"object",
    "properties":{"id":{"type":"integer"}},"required":["id"],"additionalProperties":False}}}


def verify(s):
    model="demo-b"
    def request(prompt,**attrs):
        return {"model":model,"messages":[{"role":"user","content":prompt}],"tools":[tool]}|attrs
    def send(body,status=200,key=s.test):
        return call(s.data,chat_path,key,"POST",body,status)
    def returns(calls,failed=False):
        return {"model":model,"messages":[
            {"role":"tool","tool_call_id":c["id"],"name":"read_note",
             "is_error":failed,"content":[{"type":"file","file_id":"fixture-01"},{"type":"text","text":"PRIVATE_MARKER"}]}
            for c in calls]}
    for bad,code in [(dict(tools=[]),"tool_not_offered"),(dict(tool_choice="none"),"tool_forbidden"),
                     (dict(tool_choice={"type":"function","function":{"name":"other"}}),"named_tool_mismatch"),
                     (dict(parallel_tool_calls=False),"parallel_disabled"),
                     (dict(tools=[{"type":"function","function":{"name":"read_note","parameters":{"type":"string"}}}]),"tool_argument_schema")]:
        assert send(request("Notes",**bad),400)["error"]["message"]==code
    first=send(request("Notes",tool_choice={"type":"function","function":{"name":"read_note"}}))
    calls=first["choices"][0]["message"]["tool_calls"]
    assert len(calls)==2 and calls[0]["id"]!=calls[1]["id"]
    assert [c["function"]["arguments"] for c in calls]==['{"id":12}','{"id":13}']
    send(returns(calls),400,bearer(s.issue(ttl_seconds=60)["test"]))
    diag=send(returns(calls[:1]),400)
    assert diag["error"]["mock_detail"]=={"expected":"messages[].tool_call_id","missing":[{"name":"read_note","index":1}]}
    assert "PRIVATE_MARKER" not in json.dumps(diag)
    send(returns([calls[0],calls[0]]),400)
    wrong=returns(calls)
    wrong["messages"][0]["name"]="other"
    send(wrong,400)
    other=send(request("Notes"))["choices"][0]["message"]["tool_calls"]
    send(returns([calls[0],other[1]]),400)
    assert send(returns(calls[::-1]))["choices"][0]["message"]["content"]=="Both receipts arrived."
    send(returns(calls),409)
    assert send(returns(other,True))["choices"][0]["message"]["content"]=="An operation was declined."
    send(returns([{"id":"unknown"}]),400)
    invalid=send(request("Bad"))["choices"][0]["message"]["tool_calls"]
    assert invalid[0]["function"]["arguments"]=='{"id":oops'
    send(returns(invalid),400)
    # A disconnection before tool argument completion leaves no receivable call.
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=5)
    conn.request("POST",chat_path,json.dumps(request("Truncate",stream=True)),s.test|{"Content-Type":"application/json"})
    try:
        conn.getresponse().read()
    except http.client.IncompleteRead as e:
        complete=[json.loads(x[6:]) for x in e.partial.split(b"\n\n")[:-1]]
        lost=complete[-1]["choices"][0]["delta"]["tool_calls"]
    else:
        raise AssertionError("truncation was not detected")
    finally:
        conn.close()
    send(returns(lost),400)
    key=bearer(s.issue(ttl_seconds=1)["test"])
    old=send(request("Notes"),key=key)["choices"][0]["message"]["tool_calls"]
    time.sleep(1.1)
    send(returns(old),401,key)
    send(returns(old),400)
    print("M12: parallel groups, scope, restricted offers, failed and binary references, quarantine, late and replay checks passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/tools.yaml").resolve())) as s:
        verify(s)
        s.shutdown()
