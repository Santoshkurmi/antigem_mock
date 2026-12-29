"""Typed interpolation and redaction through the service and local preview."""
from pathlib import Path
import json
import subprocess
import sys
from server import Server, call

exe=str(Path(sys.argv[1]).resolve())
src=str(Path("examples/templates.yaml").resolve())
preview=json.loads(subprocess.check_output([exe,"preview",src,"--request","fixtures/hello-request.json"],timeout=5))
assert json.loads(preview["plan"]["parts"][0])["max_tokens"]==1024

with Server(exe,"--scenario",src) as s:
    url="/openai/v1/chat/completions"
    def ask(text,expected=200):
        body={"model":"demo-a","messages":[{"role":"user","content":text}]}
        reply=call(s.data,url,s.test,"POST",body,expected)
        if expected!=200:return reply
        return reply["choices"][0]["message"]["content"]
    value='{"nested":"${params.edition}"} 👩‍💻\n\\""'
    first=json.loads(ask(value))
    assert first==json.loads(ask(value))
    assert first["original"]==value and first["heading"]=="## Local · "+value
    assert first["missing"] is None and first["flags"]["active"] is False
    assert first["edition"]==2 and first["max_tokens"]==1024
    assert [r["city"] for r in first["stations"]]==["Kathmandu","Pokhara","Dhulikhel"]
    assert len(set(row["id"] for row in first["stations"]))==3
    assert "```rust" in ask("Markdown")
    assert ask(s.keys["owner"],409)["error"]["code"]=="protected_capture"
    assert "nested" not in json.dumps(call(s.control,"/control/v1/requests",s.owner))
    new={"schema":"antigem.rules/v1","revision":2,"id":"disabled","on_miss":"demo",
         "templates":{"enabled":False},"rules":[
             {"id":"templated","priority":1,"when":{"field":"last_user.text","eq":"X"},
              "actions":[{"template":{"$clock":"ms"}},{"finish":"stop"}]},
             {"id":"fixed","priority":0,"catch_all":True,"actions":[{"text":"OK"},{"finish":"stop"}]}]}
    call(s.control,"/control/v1/scenario",s.owner,"POST",{"expected":1,"scenario":new})
    assert ask("X",409)["error"]["code"]=="templates_disabled"
    assert ask("Y")=="OK"
    s.shutdown()
print("M15: preview, escaping, types, secret refusal, fixture data and literal fallback passed")
