"""Join the frozen inventory and evidence without changing the research snapshot."""
import csv
import hashlib
import json
from pathlib import Path
import re
import sys

primary={("openai","chat-completions"):"M06",("openai","responses"):"M07",
         ("anthropic","messages"):"M08",("google","generate-content"):"M09",("google","interactions"):"M09"}


primary.update({pair:"M37" for pair in [
    ("amazon-bedrock","converse"),("amazon-bedrock","invoke-model"),("amazon-bedrock","start-async-invoke"),
    ("azure","chat-completions"),("google-vertex","generate-content"),
    ("cloudflare-workers-ai","workers-ai-run"),("cloudflare-ai-gateway","chat-completions"),
    ("cohere","cohere-chat"),("mistral","fim")]})


primary[("lmstudio","chat-completions")]="M38"


primary.update({pair:"M39" for pair in [
    ("openai","decisions"),("openai","embeddings"),("openai","moderations"),
    ("google","embed-content"),("google","gemini-decisions"),("google-vertex","gemini-decisions"),
    ("perplexity-agent","contextualized-embeddings"),("mistral","ocr")]})


primary.update({("openai",op):"M40" for op in ["images","speech","transcriptions"]})


primary.update({pair:"M41" for pair in [
    ("openai","realtime"),("openai","live"),("google","bidi-generate-content"),
    ("google","live-interactions"),("amazon-bedrock","invoke-model-with-bidirectional-stream")]})


def matrix():
    source=Path("research/providers.tsv")
    doc=json.loads(Path("examples/presets.json").read_text())
    assert doc["source_sha256"]==hashlib.sha256(source.read_bytes()).hexdigest()
    assert doc["attribution"]=="models.dev MIT"
    presets={p["id"] for p in doc["profiles"]}
    assert len(presets)==len(doc["profiles"])==14
    with Path("research/preset-coverage.tsv").open() as f:
        claims=list(csv.DictReader(f,delimiter="\t"))
    assert len(claims)==56
    for profile in doc["profiles"]:
        base="/compatible/"+profile["id"]+"/"+profile["prefix"]
        rows=[c for c in claims if c["provider"]==profile["id"]]
        assert {(r["method"],r["path"],r["format"]) for r in rows}=={
            ("GET",base+"models","json"),("GET",base+"models/{alias}","json"),
            ("POST",base+"chat/completions","json"),("POST",base+"chat/completions","sse")}
        for r in rows:
            assert r["reviewed"]==profile["reviewed_on"] and r["rev"]==str(profile["version"])
            assert r["auth"]=="bearer" and r["reference"].startswith("https://") and r["evidence"]=="RUN-M36"
            ordinary=r["format"]=="json" and r["method"]=="POST"
            assert r["extra"]==(profile["extra"] if ordinary else "none")
            assert (r["tools"]=="tested")==("tools" in profile["parameters"] and ordinary)
    owners=dict(re.findall(r"^\| `([^\x60]+)` \| \d+ \| (M\d\d) \|", Path("research/providers.md").read_text(),re.M))
    assert len(owners)==29
    with source.open() as f:
        providers=list(csv.DictReader(f,delimiter="\t"))
    assert len({row["id"] for row in providers})==len(providers)==338
    out=[]
    for row in providers:
        name=row["id"]
        ops=row["route_labels_v2"].split(",")
        assert len(ops)==len(set(ops))
        for op in ops:
            status="deferred"
            owner=row["owner"] if op in ["-","chat-completions"] else owners[op]
            evidence="none"
            if row["review"]=="excluded":
                status="excluded-login"
            elif op=="-":
                status="unresolved-alias"
            elif (name,op) in primary:
                status="native-subset"
                owner=primary[(name,op)]
                evidence="RUN-"+owner
            elif name in presets and op=="chat-completions":
                status="compatible-subset"
                owner="M36"
                evidence="RUN-M36"
            out.append(dict(provider=name,operation=op,disposition=status,owner=owner,evidence=evidence))
    assert sum(x["operation"]!="-" for x in out)==762
    assert {x["provider"] for x in out if x["disposition"]=="compatible-subset"}==presets
    assert {x["provider"] for x in out if x["disposition"]=="excluded-login"}=={"openai-chatgpt","openai-codex"}
    assert set(primary).issubset({(x["provider"],x["operation"]) for x in out})
    return out


if __name__=="__main__":
    if not __debug__:
        sys.exit("Enable assertions")
    rows=matrix()
    writer=csv.DictWriter(sys.stdout,fieldnames=list(rows[0]),delimiter="\t",lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
