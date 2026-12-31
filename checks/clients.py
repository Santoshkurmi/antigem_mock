"""Independent, disposable four-family comparison. Only run in the offline namespace."""
from contextlib import ExitStack
from hashlib import sha256
from importlib.metadata import version as installed
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
from unittest.mock import patch

import anthropic
from google import genai
from google.genai.errors import ClientError
import httpx2
import openai
from server import Server, call
from sdk import tool_turn

exe = str(Path(sys.argv[1]).resolve())
reference = json.loads(Path("checks/sdk-client/contract.json").read_text())
long_text = [f"{i:04d} " + "xyz" * 120 + " 🌲\n" for i in range(96)]
model = "demo-a"
messages = [{"role":"user","content":"Hello"}]


def digest(s):
    return sha256(s.encode("utf8")).hexdigest()


def python_clients(peers):
    assert [installed(pkg) for pkg in ("openai","anthropic","google-genai")]==["3.76.1","2.25.0","3.12.0"]
    def options(s):
        return dict(api_key=s.keys["test"],timeout=9,max_retries=0)
    def oa(s,path="/openai/v1"):
        return openai.OpenAI(base_url=s.data+path,**options(s))
    def an(s):
        return anthropic.Anthropic(base_url=s.data+"/anthropic",**options(s))
    def gg(s,version="v1beta"):
        return genai.Client(api_key=s.keys["test"],http_options=dict(
            base_url=s.data+"/gemini",api_version=version,timeout=9000,retry_options={"attempts":1}))
    sample = peers["preview"]
    send = httpx2.Client.send
    wire = []
    def record(client,req,*args,**kwargs):
        assert str(req.url).startswith(sample.data+"/") and req.method=="POST"
        assert sample.keys["test"] not in req.content.decode()
        wire.append([str(req.url)[len(sample.data):],req.headers.get("anthropic-version"),req.content.decode()])
        return send(client,req,*args,**kwargs)
    plain = []
    with patch.object(httpx2.Client,"send",record):
        with oa(sample) as c:
            out=c.chat.completions.create(model=model,messages=messages)
            plain.append([out.choices[0].message.content,out.usage.total_tokens])
        for path in ("/openai/v1","/openresponses/v1"):
            with oa(sample,path) as c:
                r=c.responses.create(model=model,input="Hello")
                plain.append([r.output_text,r.usage.total_tokens])
        for version in ("2023-06-01","2026-10-21"):
            with an(sample) as c:
                m=c.messages.create(model=model,messages=messages,max_tokens=128,extra_headers={"anthropic-version":version})
                plain.append([m.content[0].text,m.usage.input_tokens+m.usage.output_tokens])
        for version in ("v1","v1beta"):
            with gg(sample,version) as c:
                g=c.models.generate_content(model=model,contents="Hello")
                plain.append([g.text,g.usage_metadata.total_token_count])
    def streams(s,prompt):
        args=dict(model=model,messages=[dict(role="user",content=prompt)])
        outputs=[]
        counts=[]
        with oa(s) as c:
            with c.chat.completions.create(**args,stream=True,stream_options={"include_usage":True}) as stream:
                chunks=list(stream)
            outputs.append("".join(e.choices[0].delta.content or "" for e in chunks if e.choices))
            assert chunks[-1].usage.total_tokens==7
            counts.append(len(chunks))
            with c.responses.create(model=model,input=prompt,stream=True) as stream:
                events=list(stream)
            assert events[-1].type=="response.completed" and events[-1].response.usage.total_tokens==7
            outputs.append("".join(e.delta for e in events if e.type=="response.output_text.delta"))
            counts.append(len(events))
        with an(s) as c, c.messages.stream(**args,max_tokens=128) as stream:
            events=list(stream)
            msg=stream.get_final_message()
            assert msg.usage.input_tokens+msg.usage.output_tokens==7
            outputs.append("".join(b.text for b in msg.content if b.type=="text"))
            counts.append(len(events))
        with gg(s) as c:
            parts=list(c.models.generate_content_stream(model=model,contents=prompt))
            assert parts[-1].usage_metadata.total_token_count==7
            outputs.append("".join(p.text or "" for p in parts))
            counts.append(len(parts))
        return dict(answers=list(map(digest,outputs)),counts=counts)
    normal=streams(sample,"Hello")
    long=streams(peers["large"],"Long")
    errors=[]
    def denied(fn,status,kind):
        try:
            fn()
        except kind as e:
            assert getattr(e,"status_code",None)==status or getattr(e,"code",None)==status
            errors.append(type(e).__name__)
        else:
            raise AssertionError("invalid operation accepted")
    with oa(sample) as c, an(sample) as a, gg(sample) as g:
        denied(lambda:c.chat.completions.create(model="no-such-model",messages=messages),404,openai.NotFoundError)
        denied(lambda:c.responses.create(model=model,input="Hello",background=True),400,openai.BadRequestError)
        denied(lambda:a.messages.create(model=model,messages=messages,max_tokens=0),400,anthropic.BadRequestError)
        denied(lambda:g.models.generate_content(model=model,contents="Hello",config={"candidate_count":9}),400,ClientError)
        result=c.with_options(max_retries=1).chat.completions.create(model=model,messages=[dict(role="user",content="Throttle")])
        assert result.choices[0].message.content=="Retry accepted."
        try:
            with c.chat.completions.create(model=model,messages=[dict(role="user",content="Interrupt")],stream=True) as stream:
                list(stream)
        except (httpx2.RemoteProtocolError,openai.APIError):
            pass
        else:
            raise AssertionError("lost delivery reported as success")
        with oa(peers["slow"]) as slow, slow.chat.completions.create(model=model,messages=messages,stream=True) as stream:
            assert next(e for e in stream if e.choices[0].delta.content)
        assert c.chat.completions.create(model=model,messages=messages).choices[0].finish_reason=="stop"
    toolInputs=tool_turn(peers["tools"])
    return dict(plain=plain,wire=wire,normal=normal,long=long,errors=errors,lost=True,canceled=True,toolInputs=toolInputs)


def typescript(peers,pin):
    data={name:dict(base=s.data,key=s.keys["test"]) for name,s in peers.items()}
    p=subprocess.run(["node","checks/sdk-client/client.ts",pin],input=json.dumps(data),
                     text=True,capture_output=True,timeout=80)
    if p.returncode:
        # Never echo request headers, values or exception bodies into the CI log.
        lines=[line for line in p.stderr.splitlines() if "client.ts:" in line or
               re.fullmatch(r"[A-Za-z]+(?:Error|Exception)(?: \[ERR_ASSERTION\])?: [A-Za-z0-9 _.,-]{1,110}",line)]
        raise AssertionError((pin,lines[:4]))
    return json.loads(p.stdout)


def run(pin,root):
    with ExitStack() as stack:
        peers={}
        for label,doc in (("preview","preview.yaml"),("tools","tools.yaml"),("slow","slow-stream.yaml"),("large",root/"long.json")):
            path=Path("examples",doc).resolve()
            peers[label]=stack.enter_context(Server(exe,"--scenario",str(path)))
        result=python_clients(peers) if pin=="python" else typescript(peers,pin)
        def records(name):
            s=peers[name]
            return call(s.control,"/control/v1/requests",s.owner)["records"]
        for _ in range(60):
            rows=records("slow")
            if rows and rows[-1].get("delivery")=="canceled":
                break
            time.sleep(.025)
        assert len(rows)==1 and rows[-1]["delivery"]=="canceled"
        preview=records("preview")
        # Invalid bodies fail admission. Check the complete recorded suffix so
        # a second retry or a lost reply counted as a success cannot pass.
        assert [(r.get("status"),r.get("delivery")) for r in preview]==(
            [(200,"completed")]*11+[(404,"rejected"),(429,"rejected"),(200,"completed"),
                                    (200,"interrupted"),(200,"completed")])
        assert [r["delivery"] for r in records("large")]==["completed"]*4
        for s in peers.values():
            s.shutdown()
        return result


def compare(pin,result):
    language = "python" if pin=="python" else "typescript"
    for got,(path,header,family) in zip(result["wire"],reference["profiles"],strict=True):
        expected=reference["bodies"][family]
        # Compare the exact UTF-8 bytes before allowing two reviewed serializer
        # differences. No normalization of paths, versions, roles or values.
        ordered=expected
        if language=="python" and family=="messages":
            ordered={k:expected[k] for k in ("max_tokens","messages","model")}
        spaced=language=="python" and family=="generate"
        encoded=json.dumps(ordered,separators=None if spaced else (",",":"))
        assert got[:2]==[path,header] and got[2].encode()==encoded.encode(),(pin,family)
        assert json.loads(got[2])==expected
    assert result["plain"]==[reference["answer"]]*7
    assert result["toolInputs"]==[reference["tool_inputs"]]*4
    assert [result[k]["counts"] for k in ("normal","long")]==reference["events"][language]
    assert result["normal"]["answers"]==[digest(reference["answer"][0])]*4
    assert result["long"]["answers"]==[digest("".join(long_text))]*4
    assert result["errors"]==reference["errors"][language] and result["lost"] and result["canceled"]


if __name__=="__main__":
    if not __debug__:
        sys.exit(2)
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp)
        actions=[{"text":p} for p in long_text]+[{"usage":{"input":3,"output":4}},{"finish":"stop"}]
        (root/"long.json").write_text(json.dumps({"schema":"antigem.rules/v1","id":"client","revision":1,
            "on_miss":"fail","rules":[{"id":"long","when":{"all":[{"field":"last_user.text","eq":"Long"}]},"priority":1,"wire":{"schedule":{"interval_ms":2}},"actions":actions}]}))
        rows={pin:run(pin,root) for pin in ("python","prior","current")}
        for pin,result in rows.items():
            compare(pin,result)
        # Review even key order and whitespace within the same language.
        assert rows["prior"]["wire"]==rows["current"]["wire"]
        assert rows["python"]["normal"]["answers"]==rows["current"]["normal"]["answers"]
        for fault in ("usage","body","arguments","dropped_event"):
            changed=json.loads(json.dumps(rows["current"]))
            if fault=="usage":
                changed["plain"][0][1]+=1
            if fault=="body":
                changed["wire"][0][2]+=" "
            if fault=="arguments":
                changed["toolInputs"][0][0]["id"]=99
            if fault=="dropped_event":
                changed["long"]["counts"][2]-=1
            try:
                compare("current",changed)
            except AssertionError:
                continue
            raise AssertionError("missed "+fault)
        print("M47: 3 client sets x 7 wire requests, 4 families, text, SSE, parallel calls, errors, Chat retry, loss and cancellation passed")
        print("M47: 96 chunks,",len("".join(long_text).encode()),"UTF-8 bytes per long stream, 4 negative controls detected")
