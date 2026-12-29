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


if __name__ == "__main__":
    for package, pin in (("openai","3.76.1"), ("anthropic","2.25.0"), ("google-genai","3.12.0")):
        assert version(package) == pin
    with Server(str(Path(sys.argv[1]).resolve())) as peer:
        discovery(peer)
        peer.shutdown()
