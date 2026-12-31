"""Validate a stable version change and assemble exactly the supported downloads."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

TARGETS = ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
           "x86_64-apple-darwin", "aarch64-apple-darwin",
           "x86_64-pc-windows-msvc.exe", "aarch64-linux-android")


def number(version):
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,9})(?:\.(?:0|[1-9][0-9]{0,9})){2}", version):
        raise ValueError("Expected a stable major.minor.patch version")
    parts = tuple(map(int, version.split(".")))
    if max(parts) >= 2**32:
        raise ValueError("Version component too large")
    return parts


def plan(current, previous):
    version = current["version"]
    parts = number(version)
    notes = current["changes"]
    if not isinstance(notes, list) or not notes or any(
        not isinstance(line, str) or not line.strip() or len(line) > 600 or
        any(ord(c) < 32 for c in line) for line in notes
    ):
        raise ValueError("Provide short, nonempty release notes")
    if previous is not None and parts <= number(previous["version"]):
        raise ValueError("Increase version.json to create a new release")
    return "v" + version, previous is not None


def prepare():
    current = json.loads(Path("version.json").read_bytes())
    previous = None
    before = os.environ.get("BEFORE", "")
    if before and before != "0"*40:
        if not re.fullmatch("[a-f0-9]{40}", before):
            raise ValueError("Invalid push base")
        if subprocess.check_output(["git","ls-tree",before,"--","version.json"]):
            previous = json.loads(subprocess.check_output(["git","show",before+":version.json"]))
    tag, publish = plan(current, previous)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
        print(f"tag={tag}", f"publish={str(publish).lower()}", sep="\n", file=f)
    print("Validated", tag, "for publication" if publish else "for a build-only rehearsal")


def assemble(folder):
    names = {"antigem-mock-" + t for t in TARGETS} | {"NOTICES.txt"}
    if names != {p.name for p in folder.iterdir()}:
        raise ValueError("Missing or unexpected assets")
    lines = []
    for name in sorted(names):
        path = folder/name
        if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= 96 << 20:
            raise ValueError("Invalid artifact " + name)
        lines.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {name}\n")
    (folder/"SHA256SUMS").write_text("".join(lines), encoding="utf-8")
    current = json.loads(Path("version.json").read_bytes())
    plan(current, None)
    Path("notes.md").write_text("\n".join("- " + line for line in current["changes"]) +
        "\n\n[Quick start](https://github.com/Santoshkurmi/antigem_mock/blob/v" +
        current["version"] + "/docs/quick_start.md) · Verify the download with `SHA256SUMS`. "
        "Unsigned binaries. Android ARM64 is experimental.\n", encoding="utf-8")


if __name__ == "__main__":
    if sys.argv[1:] == ["prepare"]:
        prepare()
    elif sys.argv[1:] == ["assemble"]:
        assemble(Path("downloads"))
    elif sys.argv[1:] == ["notices"]:
        from package import notices, frontend
        Path("dist/NOTICES.txt").write_bytes(Path("LICENSE").read_bytes()+b"\n"+notices()+frontend())
    else:
        raise SystemExit("Expected prepare, assemble or notices")
