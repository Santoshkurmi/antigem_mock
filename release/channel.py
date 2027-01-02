"""Validate a stable version change and assemble exactly the supported downloads."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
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


LINUX = "antigem-mock-x86_64-unknown-linux-gnu"


def decision(version):
    number(version)
    path = Path("release/reviews") / f"portable-{version}.json"
    if not path.is_file():
        return None
    record = json.loads(path.read_bytes())
    if (record["schema"] != "antigem.portable-review/v1" or record["version"] != version
            or record["decision"] != "release" or set(record["downloads"]) !=
            {"antigem-mock-" + t for t in TARGETS} | {"NOTICES.txt"}):
        raise ValueError("Incomplete release decision")
    if any(not re.fullmatch("[a-f0-9]{64}", value) for value in record["downloads"].values()):
        raise ValueError("Invalid download digest")
    for group in ("matrix", "linux"):
        if (type(record[group]["run"]) is not int or record[group]["run"] <= 0
                or not re.fullmatch("[a-f0-9]{40}", record[group]["commit"])):
            raise ValueError("Invalid workflow identity")
    return record


def promote(matrix, linux, output):
    # Only copy the reviewed allowlist. Generate checksums and release notes
    # from the actual downloads and local version file, never an artifact script.
    record = decision(json.loads(Path("version.json").read_bytes())["version"])
    if record is None:
        raise ValueError("Missing review")
    output.mkdir(mode=0o700)
    for name, expected in record["downloads"].items():
        source = (linux if name == LINUX else matrix) / name
        if source.is_symlink() or not source.is_file() or not 0 < source.stat().st_size <= 96 << 20:
            raise ValueError("Unexpected artifact " + name)
        dest = output/name
        shutil.copyfile(source, dest)
        if hashlib.sha256(dest.read_bytes()).hexdigest() != expected:
            raise ValueError("Unreviewed bytes for " + name)
    assemble(output)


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
        record = decision(current["version"]) if publish else None
        if record:
            if hashlib.sha256(Path("version.json").read_bytes()).hexdigest() != record["metadata_sha256"]:
                raise ValueError("The reviewed version and release notes changed")
            print("digest=" + record["downloads"][LINUX], file=f)
            print("source=" + record["linux"]["commit"], file=f)
            print("linux=" + str(record["linux"]["run"]), file=f)
            print("matrix=" + str(record["matrix"]["run"]), file=f)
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
        "\n\n[Quick start](https://github.com/antigem/antigem_api_mock/blob/v" +
        current["version"] + "/docs/quick_start.md) · Verify the download with `SHA256SUMS`. "
        "Unsigned binaries. Android ARM64 is experimental.\n", encoding="utf-8")


if __name__ == "__main__":
    if sys.argv[1:] == ["prepare"]:
        prepare()
    elif sys.argv[1:] == ["assemble"]:
        assemble(Path("downloads"))
    elif sys.argv[1:] == ["promote"]:
        promote(Path("matrix/downloads"), Path("linux"), Path("downloads"))
    elif sys.argv[1:] == ["notices"]:
        from package import notices, frontend
        Path("dist/NOTICES.txt").write_bytes(Path("LICENSE").read_bytes()+b"\n"+notices()+frontend())
    else:
        raise SystemExit("Expected prepare, assemble, promote or notices")
