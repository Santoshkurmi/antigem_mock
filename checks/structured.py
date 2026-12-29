"""Check provider-visible outputs independently of Rust parsers."""
from server import Server,call
from pathlib import Path
from urllib.parse import urlsplit
import http.client
import json
import sys

schema={"type":"object","properties":{"label":{"type":"string","enum":['Pine "🌲"']},
        "rank":{"type":"integer","minimum":7}},"required":["label","rank"],"additionalProperties":False}
value={"label":'Pine "🌲"',"rank":7}
path="/openai/v1/chat/completions"


def request(prompt,**extra):
    return {"model":"demo-a","messages":[{"role":"user","content":prompt}],**extra}


def stream(s,source):
    conn=http.client.HTTPConnection("127.0.0.1",urlsplit(s.data).port,timeout=6)
    conn.request("POST",path,json.dumps(source|{"stream":True,"stream_options":{"include_usage":True}}),
                 s.test|{"Content-Type":"application/json"})
    response=conn.getresponse()
    assert response.status==200
    events=response.read().decode().split("\n\n")
    conn.close()
    assert events[-2:]==["data: [DONE]",""]
    return [json.loads(x[6:]) for x in events[:-2]]


def verify(s):
    def ask(doc,status=200):return call(s.data,path,s.test,"POST",doc,status)
    def fmt(spec):return {"type":"json_schema","json_schema":{"name":"note","schema":spec}}
    for name in ["Generate","Exact"]:
        doc=request(name,response_format=fmt(schema))
        plain=ask(doc)
        assert json.loads(plain["choices"][0]["message"]["content"])==value
        events=stream(s,doc)
        assert events[-1]["usage"]==plain["usage"]
        assert json.loads("".join(c["delta"].get("content","") for e in events for c in e["choices"]))==value
    assert plain["usage"]["total_tokens"]==11
    assert plain["usage"]["prompt_tokens_details"]=={"cached_tokens":3,"audio_tokens":1}
    assert plain["usage"]["completion_tokens_details"]=={"reasoning_tokens":2,"audio_tokens":1}
    assert ask(request("Exact",response_format=fmt({"type":"array"})),400)["error"]["code"]=="schema_mismatch"
    for spec in [{"$ref":"https://example.invalid/a"},{"$ref":"#/$defs/v","$defs":{"v":{"$ref":"#/$defs/v"}}}]:
        assert ask(request("Generate",response_format=fmt(spec)),400)["error"]["code"]=="unsupported_schema"
    assert ask(request("Hello"*8000),400)["error"]["code"]=="context_length_exceeded"
    assert ask(request("Mismatch"))["usage"]["total_tokens"]==100
    assert ask(request("Generate",response_format={"type":"json_object"}))["choices"][0]["message"]["content"]=="{}"
    def run(prompt):return ask(request(prompt,response_format=fmt(schema)))["choices"][0]
    assert json.loads(run("Invalid")["message"]["content"])!={} and run("Invalid")["finish_reason"]=="stop"
    assert run("Partial")["finish_reason"]=="length" and run("Partial")["message"]["content"]=='{"rank":'
    assert run("Decline")["message"]=={"role":"assistant","content":None,"refusal":"Synthetic refusal."}
    assert run("Filter")["finish_reason"]=="content_filter"
    options=request("Options",n=3,logprobs=True)
    plain=ask(options)
    assert "usage" not in plain
    events=stream(s,options)
    assert all(e.get("usage") is None for e in events)
    for i,name in enumerate(["Sun","Water","Hills"]):
        c=plain["choices"][i]
        assert c["index"]==i and c["logprobs"]["content"][0]["logprob"]==-.3
        assert c["message"]["content"]==name
        assert c["message"]["annotations"][0]["url_citation"]["url"]=="https://example.invalid/note"
        assert "".join(v["delta"].get("content","") for e in events for v in e["choices"] if v["index"]==i)==name
    common={"type":"json_schema","schema":schema}
    r=call(s.data,"/openai/v1/responses",s.test,"POST",{"model":"demo-a","input":"Generate","text":{"format":dict(common,name="x")}})
    assert json.loads(r["output"][0]["content"][0]["text"])==value
    akey={"x-api-key":s.keys["test"],"anthropic-version":"2026-10-21"}
    a=call(s.data,"/anthropic/v1/messages",akey,"POST",request("Generate",max_tokens=200,output_config={"format":common}))
    assert json.loads(a["content"][0]["text"])==value
    g=call(s.data,"/gemini/v1beta/models/demo-a:generateContent",{"x-goog-api-key":s.keys["test"]},"POST",
          {"contents":[{"parts":[{"text":"Generate"}]}],"generationConfig":{"responseMimeType":"application/json","responseJsonSchema":schema}})
    assert json.loads(g["candidates"][0]["content"]["parts"][0]["text"])==value
    print("M13: four independent structured payloads, parity, usage, refusals, failures and bounds passed")


if __name__=="__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/structured.yaml").resolve())) as s:
        verify(s)
        s.shutdown()
