"""Build a candidate from reviewed *local* model mappings. Never activate or fetch."""
from pathlib import Path
import hashlib
import json
import re
import sys


def unique(pairs):
    doc = dict(pairs)
    if len(doc) != len(pairs):
        raise ValueError
    return doc


def identifier(value):
    return (isinstance(value,str) and re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}",value)
            and not value.lower().startswith(("mock-","sk-","ghp_","akia"))
            and not any(s in value.lower() for s in ["secret_sentinel","private_marker","api_key","access_token"]))


def build(path, approved):
    with path.open("rb") as f:
        raw = f.read(1048577)
    if len(raw)>1048576 or approved != hashlib.sha256(raw).hexdigest():
        raise ValueError
    source = json.loads(raw,object_pairs_hook=unique)
    if set(source)!={"schema","attribution","providers"} or source["schema"]!="antigem.offline-models/v1":
        raise ValueError
    base = json.loads(Path(__file__).with_name("presets.json").read_text())
    if source["attribution"]!=base["attribution"]:
        raise ValueError
    index = {p["id"]:p for p in base["profiles"]}
    if not isinstance(source["providers"],dict) or not source["providers"]:
        raise ValueError
    for provider, models in source["providers"].items():
        if provider not in index or not isinstance(models,dict) or not 1<=len(models)<=64:
            raise ValueError
        if not all(identifier(k) and identifier(v) for k,v in models.items()):
            raise ValueError
        index[provider]["models"] = models
    base["source_sha256"] = approved
    return base


if __name__=="__main__":
    try:
        if len(sys.argv)!=4 or sys.argv[2]!="--reviewed":
            raise ValueError
        print(json.dumps(build(Path(sys.argv[1]),sys.argv[3]),sort_keys=True))
    except (ValueError,TypeError,KeyError,OSError,RecursionError):
        sys.exit("Invalid or unreviewed local model projection")
