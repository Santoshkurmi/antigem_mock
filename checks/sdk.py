"""Opt-in SDK tests. Launch only in the private loopback test namespace."""
from importlib.metadata import version
from pathlib import Path
import sys
import anthropic
import openai
from google import genai
from server import Server


def discovery(s):
    test = s.keys["test"]
    with openai.OpenAI(api_key=test, base_url=s.data + "/openai/v1", max_retries=0) as client:
        assert [m.id for m in client.models.list().data] == ["demo-b", "demo-a"]
        assert client.models.retrieve("demo-a").owned_by == "mock"
        assert len(client.models.list(extra_query={"limit":1}).data) == 1
    with anthropic.Anthropic(api_key=test, base_url=s.data + "/anthropic", max_retries=0) as client:
        assert [m.id for m in client.models.list(limit=1)] == ["demo-b", "demo-a"]
        assert client.models.retrieve("starter").id == "demo-a"
    with genai.Client(api_key=test, http_options={
        "base_url": s.data + "/gemini", "api_version":"v1beta",
    }) as client:
        names = [m.name for m in client.models.list(config={"page_size":1})]
        assert names == ["models/demo-a","models/demo-b"], names
        assert client.models.get(model="demo-b").output_token_limit == 2048
    print("SDK discovery and details passed")


def socket_client(s):
    from websockets.sync.client import connect
    import json
    from server import bearer,call
    assert version("websockets")=="17.4"
    key=s.issue(ttl_seconds=60,scopes=["realtime"],provider="openai")
    policy=dict(websocket=True,event_stream=False,ttl_ms=8000,jitter_ms=0,reorder=False,window=0)
    call(s.control,"/control/v1/realtime",s.owner,"POST",dict(expected=0,policy=policy))
    url=s.data.replace("http://127.0.0.1:","ws://127.0.0.1:")+"/openai/v1/realtime?model=gpt-realtime"
    assert url.startswith("ws://127.0.0.1:")
    with connect(url,additional_headers=bearer(key["test"]),proxy=None,compression=None,
                 open_timeout=5,close_timeout=3) as ws:
        assert json.loads(ws.recv(timeout=4))["type"]=="session.created"
        ws.send(json.dumps({"type":"input_audio_buffer.append","audio":"AAE="}))
        assert json.loads(ws.recv(timeout=4))["type"]=="input_audio_buffer.speech_started"
        assert json.loads(ws.recv(timeout=4))["bytes"]==2
        ws.send(json.dumps({"type":"input_audio_buffer.commit"}))
        assert json.loads(ws.recv(timeout=4))["type"]=="input_audio_buffer.speech_stopped"
        assert json.loads(ws.recv(timeout=4))["type"]=="input_audio_buffer.committed"
        ws.send(json.dumps({"type":"response.create"}))
        assert json.loads(ws.recv(timeout=4))["type"]=="response.created"
        rows=[json.loads(ws.recv(timeout=4)) for _ in range(8)]
        assert rows[-1]["response"]["status"]=="completed"
        assert [r["mock"]["frame"] for r in rows if r["mock"]["frame"] is not None]==[0,1,2,3]
    print("Independent websockets 17.4 negotiated PCM and received four ordered packets")


def decisions(s):
    scoped=s.issue(ttl_seconds=300,provider="openai",scopes=["retrieval"])
    with openai.OpenAI(api_key=scoped["test"],base_url=s.data+"/openai/v1",max_retries=0) as client:
        vectors=client.embeddings.create(model="text-embedding-3-small",input=["red","blue"],dimensions=3)
        assert [r.embedding for r in vectors.data]==[[1,0,0],[0,1,0]]
        decision=client.decisions.create(model="gpt-6-luna",input="billing",questions=[
            {"type":"choice","name":"team","instructions":"Choose a team","choices":[
                {"value":"sales","description":"Sales"},{"value":"billing","description":"Payment"}]},
            {"type":"predicate","instructions":"Payment?"},
            {"type":"score","instructions":"Urgency","levels":[{"label":"Low"},{"label":"High"}]}])
        assert decision.answers[0].choice=="billing" and decision.answers[0].confidence==0.8
        assert decision.answers[1].probability==0.8 and decision.answers[2].score==0.8
    scoped=s.issue(ttl_seconds=300,provider="gemini",scopes=["retrieval"])
    with genai.Client(api_key=scoped["test"],http_options={"base_url":s.data+"/gemini","api_version":"v1beta"}) as client:
        result=client.decisions.create(model="gemini-decision-2",input="billing",questions={
            "team":{"type":"choice","instructions":"Choose","criteria":{"billing":"Pay","sales":"Buy"}},
            "urgent":{"type":"noul","instructions":"Urgent?"}})
        assert result.answers["team"].choice=="billing" and result.answers["urgent"].noul==0.8
    print("SDK embeddings and typed OpenAI and Gemini decisions passed")


def chat(s):
    import httpx2
    def send(text, **options):
        return client.chat.completions.create(model="demo-a", messages=[{"role":"user","content":text}], **options)
    with openai.OpenAI(api_key=s.keys["test"], base_url=s.data+"/openai/v1", max_retries=0, timeout=5) as client:
        plain=send("Hello")
        assert plain.choices[0].message.content=="Hello, local client! 🌲"
        assert plain.usage.total_tokens==7
        with send("Hello",stream=True,stream_options={"include_usage":True}) as stream:
            chunks=list(stream)
        assert "".join(x.choices[0].delta.content or "" for x in chunks if x.choices)==plain.choices[0].message.content
        assert chunks[-1].usage.total_tokens==7 and len(chunks)==5
        try:
            with send("Interrupt",stream=True) as stream:
                list(stream)
        except (httpx2.RemoteProtocolError,openai.APIError):
            pass
        else:
            raise AssertionError("SDK accepted interrupted body")
        assert send("Hello").choices[0].finish_reason=="stop"
        try:
            send("Throttle")
        except openai.RateLimitError as e:
            assert e.response.headers["retry-after"]=="1"
        else:
            raise AssertionError("missing rate limit")
        assert send("Throttle").choices[0].message.content=="Retry accepted."
        from server import call
        records=call(s.control,"/control/v1/requests",s.owner)["records"]
        assert len(records)==6
    print("SDK chat, SSE, interrupted stream, recovery and exactly two rate-limit attempts passed")


def responses(s):
    with openai.OpenAI(api_key=s.keys["test"],base_url=s.data+"/openai/v1",max_retries=0) as c:
        root=c.responses.create(model="demo-a",input="Hello",store=True)
        assert root.output_text=="Hello, local client! 🌲"
        assert c.responses.retrieve(root.id).id==root.id
        with c.responses.create(model="demo-a",input=[{"role":"user","content":"Hello"}],
                                previous_response_id=root.id,stream=True) as stream:
            events=list(stream)
        assert len(events)==10 and events[-1].response.output_text==root.output_text
        assert events[-1].response.previous_response_id==root.id
        assert c.responses.delete(root.id) is None  # The pinned SDK discards the wire object.
        try:
            c.responses.retrieve(root.id)
        except openai.NotFoundError:
            pass
        else:
            raise AssertionError("deleted response accessible")
    print("SDK Responses create, retrieve, streaming continuation and deletion passed")


def messages(s):
    import httpx2
    key=s.keys["test"]
    with anthropic.Anthropic(api_key=key,base_url=s.data+"/anthropic",max_retries=0,timeout=5) as c:
        def args(name):
            return dict(model="demo-a",max_tokens=100,system="fixture",
                        messages=[{"role":"user","content":name}],
                        tools=[{"name":"read_note","input_schema":{"type":"object"}}])
        mixed=args("mixed")
        assert c.messages.count_tokens(**{k:v for k,v in mixed.items() if k!="max_tokens"}).input_tokens==17
        plain=c.messages.create(**mixed)
        with c.messages.stream(**mixed) as stream:
            final=stream.get_final_message()
        for m in [plain,final]:
            assert m.content[0].text=="Local answer 🌲" and m.content[1].text=="Next"
            assert m.content[2].input=={"id":12} and m.stop_reason=="tool_use"
            assert (m.usage.input_tokens,m.usage.output_tokens)==(17,3)
            assert (m.usage.cache_read_input_tokens,m.usage.cache_creation_input_tokens)==(4,2)
        for fault in ["future_event","wrong_order","duplicate_index"]:
            with c.messages.create(**args(fault),stream=True) as stream:
                events=[e.type for e in stream]
                if fault=="future_event":assert "future_event" in events
                elif fault=="wrong_order":assert events[0]=="content_block_stop"
                else:assert events.count("content_block_start")==2
        for name in ["overload","partial","close"]:
            caught=False
            try:
                with c.messages.stream(**args(name)) as stream:
                    stream.get_final_message()
            except (anthropic.APIError,httpx2.RemoteProtocolError):
                caught=True
            assert caught,name
    print("SDK Messages count, mixed blocks, tool assembly, usage, unknown and fault frames passed")


def gemini(s):
    for version in ("v1beta","v1"):
        with genai.Client(api_key=s.keys["test"],http_options={"base_url":s.data+"/gemini","api_version":version}) as client:
            assert client.models.count_tokens(model="demo-a",contents="multi").total_tokens==10
            result=client.models.generate_content(model="demo-a",contents="multi",config={"candidate_count":2})
            assert len(result.candidates)==2 and result.candidates[1].content.parts[0].text=="Lake"
            assert result.usage_metadata.total_token_count==14
            assert not client.models.generate_content(model="demo-a",contents="blocked").candidates
            chunks=list(client.models.generate_content_stream(model="demo-a",contents="multi"))
            assert "".join(x.text or "" for x in chunks)=="Snow 🌲"
            assert chunks[-1].candidates[0].finish_reason=="STOP"
            if version=="v1beta":
                root=client.interactions.create(model="demo-a", input="multi",store=True)
                assert root.output_text=="Snow 🌲"
                assert client.interactions.get(root.id).id==root.id
                child=client.interactions.create(model="demo-a",input="multi",previous_interaction_id=root.id)
                assert child.status=="completed" and child.previous_interaction_id==root.id
                events=list(client.interactions.create(model="demo-a",input="multi",stream=True))
                assert events[0].event_type=="interaction.created"
                assert events[-1].event_type=="interaction.completed"
                assert "".join(e.delta.text for e in events if e.event_type=="step.delta")=="Snow 🌲"
    print("SDK Gemini count, candidates, safety, streaming, typed interactions and continuation passed")


def reasoning(s):
    key=s.keys["test"]
    with openai.OpenAI(api_key=key,base_url=s.data+"/openai/v1",max_retries=0) as client:
        plain=client.responses.create(model="demo-a",input="summary",reasoning={"effort":"high","summary":"auto"})
        assert plain.output[0].type=="reasoning" and plain.output_text=="Answer"
        with client.responses.create(model="demo-a",input="summary",stream=True) as stream:
            events=list(stream)
        assert any(e.type=="response.reasoning_summary_text.delta" for e in events)
        assert events[-1].response.usage.output_tokens_details.reasoning_tokens==4
    with anthropic.Anthropic(api_key=key,base_url=s.data+"/anthropic",max_retries=0) as client:
        with client.messages.stream(model="demo-a",max_tokens=100,messages=[{"role":"user","content":"summary"}]) as stream:
            final=stream.get_final_message()
        assert final.content[0].type=="thinking" and final.content[0].signature
        assert final.usage.output_tokens_details.thinking_tokens==4
    with genai.Client(api_key=key,http_options={"base_url":s.data+"/gemini","api_version":"v1beta"}) as client:
        summary=client.models.generate_content(model="demo-a",contents="summary")
        first=summary.candidates[0].content.parts[0]
        assert first.thought and first.thought_signature and summary.text=="Answer"
    print("SDK Responses, Messages and Gemini reasoning fixtures passed")


def tool_turn(s):
    import json
    assembled=[]
    model="demo-b"
    schema={"type":"object","properties":{"id":{"type":"integer"}},"required":["id"]}
    tool={"name":"read_note","parameters":schema}
    text=[{"role":"user","content":"Notes"}]
    key=s.keys["test"]
    with openai.OpenAI(api_key=key,base_url=s.data+"/openai/v1",max_retries=0) as client:
        with client.chat.completions.create(model=model,messages=text,tools=[{"type":"function","function":tool}],
                                            tool_choice="required",stream=True) as stream:
            ids={};args={};seen=[]
            for chunk in stream:
                for c in chunk.choices[0].delta.tool_calls or []:
                    if c.id:ids[c.index]=c.id
                    if c.function.arguments:
                        args[c.index]=args.get(c.index,"")+c.function.arguments
                        seen.append(c.index)
        assert seen==[0,1,0,1] and json.loads(args[1])=={"id":13}
        assembled.append([json.loads(args[i]) for i in (0,1)])
        returned=[{"role":"tool","tool_call_id":ids[i],"content":"ok"} for i in [1,0]]
        assert client.chat.completions.create(model=model,messages=text+returned).choices[0].message.content=="Both receipts arrived."
        with client.responses.create(model=model,input="Notes",tools=[{"type":"function",**tool}],stream=True,store=True) as stream:
            events=list(stream)
        reply=events[-1].response
        calls=[item for item in reply.output if item.type=="function_call"]
        assert len(calls)==2 and all(c.id!=c.call_id for c in calls)
        assert [e.output_index for e in events if e.type=="response.function_call_arguments.delta"]==[1,2,1,2]
        assembled.append([json.loads(c.arguments) for c in calls])
        outputs=[{"type":"function_call_output","call_id":c.call_id,"output":"ok"} for c in reversed(calls)]
        assert client.responses.create(model=model,previous_response_id=reply.id,input=outputs).output_text=="Both receipts arrived."
    with anthropic.Anthropic(api_key=key,base_url=s.data+"/anthropic",max_retries=0) as client:
        with client.messages.stream(model=model,max_tokens=100,messages=text,tools=[{"name":"read_note","input_schema":schema}]) as stream:
            reply=stream.get_final_message()
        calls=[p for p in reply.content if p.type=="tool_use"]
        assert [c.input for c in calls]==[{"id":12},{"id":13}]
        assembled.append([c.input for c in calls])
        results=[{"type":"tool_result","tool_use_id":c.id,"content":"ok"} for c in reversed(calls)]
        out=client.messages.create(model=model,max_tokens=100,messages=text+[
            {"role":"assistant","content":reply.content},{"role":"user","content":results}])
        assert out.content[0].text=="Both receipts arrived."
    with genai.Client(api_key=key,http_options={"base_url":s.data+"/gemini","api_version":"v1beta"}) as client:
        config={"tools":[{"function_declarations":[tool]}],"automatic_function_calling":{"disable":True}}
        reply=client.models.generate_content(model=model,contents="Notes",config=config)
        calls=reply.function_calls
        assert [c.args for c in calls]==[{"id":12},{"id":13}]
        assembled.append([c.args for c in calls])
        results=[{"function_response":{"id":c.id,"name":c.name,"response":{"result":"ok"}}} for c in reversed(calls)]
        out=client.models.generate_content(model=model,contents=[reply.candidates[0].content,{"role":"user","parts":results}])
        assert out.text=="Both receipts arrived."
    print("SDK parallel tool loops passed on Chat, Responses, Messages and GenerateContent")
    return assembled


def structured(s):
    from structured import schema, value
    import json
    key=s.keys["test"]
    text=[{"role":"user","content":"Generate"}]
    with openai.OpenAI(api_key=key,base_url=s.data+"/openai/v1",max_retries=0) as client:
        info={"name":"note","schema":schema,"strict":True}
        c=client.chat.completions.create(model="demo-a",messages=text,response_format={"type":"json_schema","json_schema":info})
        assert json.loads(c.choices[0].message.content)==value
        response=client.responses.create(model="demo-a",input="Generate",text={"format":{"type":"json_schema",**info}})
        assert json.loads(response.output_text)==value
        assert client.responses.create(model="demo-a",input="Decline").output[0].content[0].type=="refusal"
    with anthropic.Anthropic(api_key=key,base_url=s.data+"/anthropic",max_retries=0) as client:
        message=client.messages.create(model="demo-a",max_tokens=100,messages=text,
            output_config={"format":{"type":"json_schema","schema":schema}})
        assert json.loads(message.content[0].text)==value
    with genai.Client(api_key=key,http_options={"base_url":s.data+"/gemini","api_version":"v1beta"}) as client:
        result=client.models.generate_content(model="demo-a",contents="Generate",
            config={"response_mime_type":"application/json","response_json_schema":schema})
        assert json.loads(result.text)==value
    print("SDK structured replies and refusal passed")


def profile_versions(s):
    one=[{"role":"user","content":"Hello"}]
    key=s.keys["test"]
    for prefix in ["/openai/v1","/openresponses/v1"]:
        with openai.OpenAI(api_key=key,base_url=s.data+prefix,max_retries=0) as client:
            assert client.responses.create(model="demo-a",input="Hello").output_text=="Hello, local client! 🌲"
    for prefix in ["/anthropic","/anthropic-gateway"]:
        for v in ["2023-06-01","2026-10-21"]:
            with anthropic.Anthropic(api_key=key,base_url=s.data+prefix,max_retries=0) as client:
                r=client.messages.create(model="demo-a",max_tokens=128,messages=one,extra_headers={"anthropic-version":v})
                assert r.content[0].text.startswith("Hello,")
    for v in ["v1","v1beta"]:
        with genai.Client(api_key=key,http_options={"base_url":s.data+"/gemini","api_version":v}) as c:
            assert c.models.generate_content(model="demo-a",contents="Hello").text.startswith("Hello,")
    print("SDK two Responses paths, four Messages/version pairs and two Gemini versions passed")


def campaign(s):
    import time
    from server import call
    path="/control/v1/faults"
    def control():
        return call(s.control,path,s.owner)
    def set_fault(kind=None,**fields):
        current=control()["revision"]
        policy=None
        if kind:
            policy={"schema":"antigem.faults/v1","revision":current+1,"rules":[
                {"id":"test","kind":kind,"priority":1,**fields}]}
        call(s.control,path,s.owner,"POST",{"expected":current,"policy":policy})
    def send(outcome="answer"):
        return client.chat.completions.create(model="demo-a",messages=[{"role":"user","content":"Hello"}],
                extra_headers={"x-mock-force":outcome})
    with openai.OpenAI(api_key=s.keys["test"],base_url=s.data+"/openai/v1",max_retries=2,timeout=4) as client:
        set_fault("throttle",retry_after_ms=80,limit=2)
        start=time.monotonic()
        assert send().choices[0].message.content=="The scripted reply."
        assert time.monotonic()-start>=.15
        assert len(control()["history"])==2
        set_fault("overload",retry_after_ms=25)
        try:send()
        except openai.InternalServerError as err:
            assert err.status_code==503 and err.request_id==control()["history"][-1]["request_id"]
        else:raise AssertionError("retry budget was ignored")
        assert len(control()["history"])==5
        set_fault("throttle",retry_after_ms=30,retryable=False)
        try:send()
        except openai.RateLimitError:pass
        else:raise AssertionError("missing nonretryable quota")
        assert len(control()["history"])==6
        set_fault()
        assert send("refusal").choices[0].message.refusal=="Fixture refused."
        records=call(s.control,"/control/v1/requests",s.owner)["records"]
        assert len(records)==8 and sum(r["delivery"]=="faulted" for r in records)==6
        delivered=[r for r in records if r["delivery"]=="completed"]
        assert len(delivered)==2 and delivered[-1]["decision"]["draw"]["ordinal"]==1
    with anthropic.Anthropic(api_key=s.keys["test"],base_url=s.data+"/anthropic",max_retries=0) as client:
        set_fault("overload")
        try:client.messages.create(model="demo-a",max_tokens=2,messages=[{"role":"user","content":"Hello"}])
        except anthropic.APIStatusError as exc:
            assert exc.status_code==529 and exc.request_id==control()["history"][-1]["request_id"]
        else:raise AssertionError("missing overload")
    print("SDK retry hints, two failures before success, retry budgets, no retry on refusal and Claude overload passed")


def manual_delivery(s):
    from manual import Desk
    from concurrent.futures import ThreadPoolExecutor
    import json
    desk=Desk(s)
    desk.mode(wait=9000,lease=6000)
    key=s.keys["test"]
    def resolve(work,draft):
        with ThreadPoolExecutor(max_workers=1) as pool:
            waiting=pool.submit(work)
            desk.claim()
            plan=desk.actor("preview",draft=draft)
            assert plan["status"]==200
            desk.actor("play")
            result=waiting.result(6)
            desk.ended("completed")
            return result
    with openai.OpenAI(api_key=key,base_url=s.data+"/openai/v1",max_retries=0,timeout=8) as client:
        def send():
            with client.chat.completions.create(model="demo-a",stream=True,messages=[{"role":"user","content":"Go"}]) as stream:
                return "".join(chunk.choices[0].delta.content or "" for chunk in stream)
        assert resolve(send,{"parts":["moon","light"]})=="moonlight"
        def tool():
            return client.chat.completions.create(model="demo-b",messages=[{"role":"user","content":"Go"}],
                tools=[{"type":"function","function":{"name":"get_test","parameters":{"type":"object"}}}])
        reply=resolve(tool,{"calls":[{"name":"get_test","arguments":{"item":41}}]})
        assert json.loads(reply.choices[0].message.tool_calls[0].function.arguments)=={"item":41}
    with anthropic.Anthropic(api_key=key,base_url=s.data+"/anthropic",max_retries=0,timeout=8) as client:
        def message():
            with client.messages.stream(model="demo-a",max_tokens=128,messages=[{"role":"user","content":"Go"}]) as channel:
                return channel.get_final_message()
        answer=resolve(message,{"thinking":"Synthetic check","parts":["Done"],"usage":[7,3]})
        assert answer.content[0].type=="thinking" and answer.content[1].text=="Done"
    with genai.Client(api_key=key,http_options={"base_url":s.data+"/gemini","api_version":"v1beta"}) as client:
        def generate():return client.models.generate_content(model="demo-a",contents="Go").text
        assert resolve(generate,{"parts":["Handmade"]})=="Handmade"
    print("SDK manual delivery, streamed text, offered call, thinking block and Gemini response passed")


def service_socket(peer):
    import json
    from services import manage
    from websockets.sync.client import connect
    assert version("websockets")=="17.4"
    source=json.loads(Path("examples/service-sockets.json").read_text())
    checked=manage(peer,"preview",expected=0,project=source)
    manage(peer,"activate",expected=0,project=source,reviewed=checked["review"])
    url=peer.data.replace("http://","ws://")+"/services/v1/updates/events"
    with connect(url,additional_headers=peer.test,subprotocols=["shop-v1"],compression=None,
                 proxy=None,open_timeout=5,close_timeout=3) as ws:
        assert ws.subprotocol=="shop-v1"
        hello=json.loads(ws.recv(timeout=4))
        ws.send("hello")
        assert ws.recv(timeout=4)=="welcome"
        ws.send([b"ab",b"cd"])
        assert ws.recv(timeout=4)==b"abcd"
        ws.send(json.dumps(dict(op="subscribe",room="inventory")))
        assert json.loads(ws.recv(timeout=4))["room"]=="inventory"
        command=dict(op="send",service="updates",room="inventory",event="count",data={"n":4})
        receipt=manage(peer,"socket_control",expected=1,request=command)
        frame=json.loads(ws.recv(timeout=4))
        assert frame["id"]==receipt["id"] and frame["data"]=={"n":4}
        assert hello["session"]
        ws.send(json.dumps(dict(op="ack",sequence=frame["sequence"])))
        assert json.loads(ws.recv(timeout=4))["sequence"]==1
    print("M53: websockets 17.4 negotiation, text, fragments, room event and acknowledgment passed")


if __name__ == "__main__":
    with Server(str(Path(sys.argv[1]).resolve()),"--services") as local:
        service_socket(local)
        local.shutdown()
    for package, pin in (("openai","3.76.1"), ("anthropic","2.25.0"), ("google-genai","3.12.0")):
        assert version(package) == pin
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/preview.yaml").resolve())) as peer:
        discovery(peer)
        socket_client(peer)
        decisions(peer)
        chat(peer)
        responses(peer)
        profile_versions(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/messages.json").resolve())) as peer:
        messages(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/gemini.json").resolve())) as peer:
        gemini(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/reasoning.json").resolve())) as peer:
        reasoning(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/tools.yaml").resolve())) as peer:
        tool_turn(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/structured.yaml").resolve())) as peer:
        structured(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/probability.yaml").resolve())) as peer:
        campaign(peer)
        peer.shutdown()
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/preview.yaml").resolve())) as peer:
        manual_delivery(peer)
        peer.shutdown()
