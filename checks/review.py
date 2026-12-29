"""Offline integrity checks for the phase ledger and the M00 research freeze."""

import csv
import hashlib
from collections import Counter
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]


def read(name):
    return (ROOT / name).read_text(encoding="utf8")


def rows(name):
    return list(csv.DictReader(read("research/" + name + ".tsv").splitlines(), delimiter="\t"))


def audit(source_cache=None):
    ids = [f"M{i:02}" for i in range(50)]
    for after in ["M15", "M18", "M45"]:
        ids.insert(ids.index(after) + 1, after + "A")
    phases = "\n".join(p.read_text() for p in sorted((ROOT / "phases").glob("*.md")))
    assert re.findall(r"^## (M\d\dA?) · ", phases, re.M) == ids
    assert re.findall(r"^After \[([^\]]+)\]", phases, re.M) == ["planning handoff"] + ids[:-1]
    assert re.findall(r"^\| \[(M\d\dA?)\]", read("ROADMAP.md"), re.M) == ids
    tasks = re.findall(r"^- \[([ x])\] \*\*(M\d\dA?\.[123TE])\*\*", phases, re.M)
    assert [k for _, k in tasks] == [p + "." + n for p in ids for n in "123TE"]
    progress = read("progress.md")
    for label, suffix in [("Numbered work items", "123"), ("Phase test gates", "T"),
                          ("Exit reviews", "E"), ("Accepted phases", "E")]:
        n = sum(mark == "x" and k[-1] in suffix for mark, k in tasks)
        assert f"| {label} | {n} | {len(ids)*len(suffix)} |" in progress, label
    pages = [ROOT / p for p in ("README.md", "ROADMAP.md", "progress.md", "AGENTS.md",
                                "DECISIONS.md", "evidence.md")]
    for folder in ("phases", "research", "docs"):
        pages.extend((ROOT / folder).glob("*.md"))
    for page in pages:
        content = page.read_text()
        assert content.count("```") % 2 == 0, page
        for link in re.findall(r"\[[^]\n]*\]\(([^)\n]+)\)", content):
            if link.startswith("https://"):
                continue
            name, _, anchor = link.partition("#")
            path = (page.parent / name).resolve() if name else page
            assert path.is_relative_to(ROOT) and path.is_file(), (page, link)
            if anchor:
                src = path.read_text()
                headings = [re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-")
                            for h in re.findall(r"^#+ (.+)$", src, re.M)]
                assert anchor in headings or f'id="{anchor}"' in src, (page, link)
    records = rows("providers")
    assert len(records) == len({r["id"] for r in records}) == 338
    assert Counter(r["feeds"] for r in records) == {"both": 328, "v1": 2, "v2": 8}
    assert sum(int(r["chat_records_v2"]) for r in records if r["feeds"] != "v1") == 10508
    assert all(r["review"] != "unreviewed" and r["owner"] in ids and r["gap"] and r["evidence"]
               for r in records)
    matrix = re.findall(r"^\| `([^`]+)` \| (\d+) \| (M\d\d) \| [^(]+\((https://[^)]+)\)",
                        read("research/providers.md"), re.M)
    counts = Counter(op for r in records for op in r["route_labels_v2"].split(",") if op != "-")
    assert len(matrix) == len(counts) == 29 and sum(counts.values()) == 762
    pins = rows("references")
    refs = {p["reference"]: p for p in pins}
    assert len(refs) == len(pins) == 57
    for op, count, phase, url in matrix:
        assert counts[op] == int(count) and phase in ids
        assert refs["route-" + op]["source"] == url
    assert set(re.findall(r"^\| ([a-z]+-[a-z]+) \| ", read("research/first-target.md"), re.M)) == {
        "openai-list", "openai-get", "anthropic-list", "anthropic-get", "google-list",
        "google-get", "openai-chat"}
    for key, r in refs.items():
        url = urlsplit(r["source"])
        assert url.scheme == "https" and not url.username and not url.query
        if "/" in key:
            assert re.fullmatch("[0-9a-f]{40}", r["pin"])
            assert r["source"] == f'https://github.com/{key}/tree/{r["pin"]}'
        else:
            assert re.fullmatch("[0-9a-f]{64}", r["pin"])
            if source_cache:
                assert hashlib.sha256((source_cache / key).read_bytes()).hexdigest() == r["pin"]
    assert "MIT License" in read("LICENSE") and "2025 models.dev" in read("research/models-dev-LICENSE.txt")
    assert "Never use React" in read("AGENTS.md") and "SolidJS" in read("DECISIONS.md")
    print(f"{len(pages)} pages, {len(ids)} phases, {len(records)} IDs, {len(counts)} routes, "
          f"{len(pins)} source pins, 7 first operations verified")


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without optimization so assertions are active")
    audit(Path(sys.argv[1]) if len(sys.argv) > 1 else None)
