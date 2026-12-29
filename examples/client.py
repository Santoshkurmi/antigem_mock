"""Minimal local-only caller. Give it the readiness JSON printed by serve."""
import argparse
import http.client
import json
from pathlib import Path
from urllib.parse import urlsplit

parser=argparse.ArgumentParser(description="Stream the synthetic Hello example over loopback.")
parser.add_argument("--manual",action="store_true",help="Allow up to 55 seconds for an owner response")
parser.add_argument("--synthetic",action="store_true",help="Mark this fixed example text as eligible for owner inspection")
args=parser.parse_args()
ready = json.loads(input("Paste the server's readiness JSON (no keys): "))
target = urlsplit(ready["data"])
if target.scheme != "http" or target.hostname != "127.0.0.1" or not target.port:
    raise SystemExit("Expected a numeric loopback data URL")
keys = json.loads(Path(ready["credentials"]).read_text())
if keys["instance"] != ready["instance"]:
    raise SystemExit("Wrong instance")
http = http.client.HTTPConnection("127.0.0.1", target.port, timeout=55 if args.manual else 10)
try:
    http.request("POST", "/openai/v1/chat/completions",
                 json.dumps({"model":"demo-a","messages":[{"role":"user","content":"Hello"}],
                             "stream":True,"stream_options":{"include_usage":True}}),
                 {"Authorization":"Bearer "+keys["test"],"Content-Type":"application/json"} |
                 ({"x-mock-synthetic":"true"} if args.synthetic else {}))
    response = http.getresponse()
    if response.status != 200:
        raise SystemExit(f"HTTP {response.status}")
    for line in response:
        if not line.startswith(b"data: "):
            continue
        if line.strip() == b"data: [DONE]":
            print()
            break
        for item in json.loads(line[6:])["choices"]:
            print(item["delta"].get("content",""), end="", flush=True)
    else:
        raise SystemExit("Incomplete stream")
finally:
    http.close()
