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


if __name__ == "__main__":
    for package, pin in (("openai","3.76.1"), ("anthropic","2.25.0"), ("google-genai","3.12.0")):
        assert version(package) == pin
    with Server(str(Path(sys.argv[1]).resolve()),"--scenario",str(Path("examples/preview.yaml").resolve())) as peer:
        discovery(peer)
        chat(peer)
        responses(peer)
        peer.shutdown()
