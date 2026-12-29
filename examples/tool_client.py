"""Local synthetic tool client. Start the tools.yaml scenario and install
the sample tool inventory from Studio first. Reads data credentials only.
"""
import argparse
from http.client import HTTPConnection
import json
from pathlib import Path
import secrets
import time
from urllib.parse import urlsplit

args=argparse.ArgumentParser()
args.add_argument("mode",choices=["notes","hosted","calendar","client"])
mode=args.parse_args().mode
ready=json.loads(input("Paste readiness JSON with no credentials: "))
url=urlsplit(ready["data"])
if url.scheme!="http" or url.hostname!="127.0.0.1" or not url.port:
    raise SystemExit("Use the numeric local data address.")
keys=json.loads(Path(ready["credentials"]).read_text())
if keys["instance"]!=ready["instance"]:
    raise SystemExit("Mismatched instance.")
headers={"Authorization":"Bearer "+keys["test"],"Content-Type":"application/json",
         "x-mock-run":"example-"+secrets.token_hex(5),"x-mock-actor":"writer"}


def post(path,body,extra=None):
    conn=HTTPConnection("127.0.0.1",url.port,timeout=5)
    try:
        conn.request("POST",path,json.dumps(body),headers|(extra or {}))
        res=conn.getresponse()
        data=json.loads(res.read())
        if res.status!=200:
            raise SystemExit(f"Local service returned {res.status}. Check the scenario, inventory and selected permissions.")
        return data
    finally:
        conn.close()


def peer(action,**fields):
    return post("/tools/v1/dispatch",dict(action=action,**fields))


def wait(call):
    end=time.monotonic()+45
    printed=0
    while time.monotonic()<end:
        row=peer("poll",call_id=call)
        for e in row["events"][printed:]:
            print(e["stage"],e.get("text",""),flush=True)
        printed=len(row["events"])
        if row["stage"]=="granted":
            peer("invoke",call_id=call)
        elif row["stage"] not in ("approval","running"):
            return row
        time.sleep(.10)
    peer("cancel",call_id=call)
    raise SystemExit("Reached local deadline.")


discovery=peer("discover")
tools={d["name"]:d for d in discovery["tools"]}
offer=discovery["offer"]
if mode=="notes":
    d=tools["read_note"]
    endpoint="/openai/v1/chat/completions"
    schema={"type":"function","function":{"name":d["name"],"parameters":d["arguments"]}}
    res=post(endpoint,{"model":"demo-b","messages":[{"role":"user","content":"Notes"}],"tools":[schema]},
             {"x-mock-tool-offer":str(offer)})
    messages=[]
    for item in res["choices"][0]["message"]["tool_calls"]:
        if item["function"]["name"]!=d["name"]:raise SystemExit("Unexpected tool.")
        row=wait(item["id"])
        if not row["verified"]:raise SystemExit("Missing synthetic receipt.")
        messages.append({"role":"tool","tool_call_id":item["id"],"name":"read_note",
                         "content":json.dumps(row["receipt"]["content"])})
    print(post(endpoint,{"model":"demo-b","messages":messages})["choices"][0]["message"]["content"])
else:
    d=tools[{"hosted":"search","calendar":"create_event","client":"client_edit"}[mode]]
    ident="demo"
    peer("propose",request=dict(offer=offer,tool=d["name"],revision=d["revision"],turn=1,
                                timeout_ms=45000,call_id=ident,arguments=d["example"]))
    if d["approval"]:print("Check the request in Studio.",flush=True)
    row=wait(ident)
    if row["stage"]=="client":
        # Intentionally supply a claim with no execution to test the evidence gap.
        row=peer("return",call_id=ident,content={"ok":True})
    elif row["verified"]:
        proof=row["receipt"]
        row=peer("return",call_id=ident,result_id=proof["result_id"],content=proof["content"])
    print(json.dumps({k:row[k]for k in ("stage","observation","verified","receipt")}))
