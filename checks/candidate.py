"""Verify the frozen Linux inputs and rehearse maintenance on the unpacked pair."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from packages import hashfile, run, unpack
from server import Server

PIN = Path("release/candidate.json")
REVIEW = Path("release/reviews/m48.json")
ARCHIVES = Path("target/packages")
EXE = Path("target/release/antigem-mock")
GROUPS = {
    "source": ["Cargo.toml", "crates", "studio", "LICENSE"],
    "fixtures": ["examples", "fixtures", "schemas", "research/providers.tsv"],
    "dependencies": ["Cargo.lock", "studio/pnpm-lock.yaml", "release/dependencies.tsv",
                     "checks/sdk-requirements.txt", "checks/sdk-client/pnpm-lock.yaml",
                     "checks/mcp-client/pnpm-lock.yaml"],
    "packaging": ["release/package.py", "release/inputs.sha256", "release/Dockerfile",
                  "release/PACKAGE.md", "release/manifest.json", str(REVIEW)],
    "tests": ["checks"],
    "scope": ["docs/clients.md", "docs/boundary-review.md", "docs/safety.md", "docs/long-runs.md"]
}


def canonical(value):
    return json.dumps(value,sort_keys=True,ensure_ascii=False,separators=(",",":")).encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def normalized(path):
    data=path.read_bytes()
    # The runner records its CPU model before measuring. Freeze every limit,
    # architecture, repetition and CPU count. The drivers check the live host.
    if str(path) in ("checks/load.json","checks/qualification.json"):
        plan=json.loads(data)
        assert plan["target"]["cpu"]
        plan["target"]["cpu"]="<host>"
        return canonical(plan)
    if path.parent==Path("checks") and path.suffix==".sh":
        # CI prepends only its pinned tool directory to the isolated PATH.
        tools=str(Path(shutil.which("node")).parent)
        data=data.replace((tools+":/usr/bin:/bin").encode(),b"/usr/bin:/bin")
    return data


def inventory():
    result={}
    for name,paths in GROUPS.items():
        listed=subprocess.check_output(["git","ls-files","-z","--",*paths]).decode().split("\0")[:-1]
        assert listed
        entries={}
        for item in listed:
            path=Path(item)
            assert path.is_file() and not path.is_symlink()
            entries[item]=sha(normalized(path))
        result[name]=sha(canonical(entries))
    return result


def validate(pin,groups,packages):
    if pin["groups"]!=groups or pin["packages"]!=packages:
        raise ValueError("frozen candidate changed")


def verify(stage):
    pin=json.loads(PIN.read_bytes())
    review=json.loads(REVIEW.read_bytes())
    policy=json.loads(Path("release/manifest.json").read_bytes())
    assert pin["schema"]=="antigem.candidate/v1" and pin["version"]==review["version"]=="0.1.0"
    assert pin["target"]==review["candidate"]["target"]==policy["target"]=="x86_64-unknown-linux-gnu"
    assert policy["policy"]=="offline" and not policy["release"] and not review["release"]
    for path in ("crates","examples","fixtures","studio"):
        tree=subprocess.check_output(["git","rev-parse","HEAD:"+path],text=True).strip()
        assert tree==review["trees"][path]
    assert review["inputs"]==hashfile(Path("release/inputs.sha256"))
    groups=inventory()
    packages=review["candidate"]["packages"]
    validate(pin,groups,packages)
    for attr in ("groups","packages"):
        try:
            validate(pin|{attr:{}},groups,packages)
        except ValueError:
            continue
        raise AssertionError("accepted changed "+attr)
    assert set(packages)=={"studio","minimal"} and set(policy["profiles"])==set(packages)
    assert {p.name for p in ARCHIVES.iterdir()}=={"SHA256SUMS"}|{p["tar"] for p in packages.values()}
    for profile,record in packages.items():
        archive=ARCHIVES/record["tar"]
        binary=EXE if profile=="studio" else EXE.with_name("antigem-mock-minimal")
        assert archive.stat().st_size==record["bytes"] and hashfile(archive)==record["sha256"]
        assert hashfile(binary)==record["executable"]==hashfile(Path("target/review")/profile)
    if stage=="performance":
        rows=Path("target/load.log").read_text().splitlines()
        samples=[json.loads(line) for line in rows if line.startswith("{")]
        hosts=[row for row in samples if "binary" in row]
        assert [row["mode"] for row in hosts]==["--measure","--audit"]
        assert all(row["binary"]==packages["studio"]["executable"] for row in hosts)
        small=[row for row in samples if row.get("id")=="minimal"]
        assert len(small)==6 and all(row["sha256"]==packages["minimal"]["executable"] for row in small)
    if stage=="long":
        long=json.loads(Path("target/long/report.json").read_text())
        assert long["binary"]==packages["studio"]["executable"]
        assert long["passed"]==[f"L{i:02d}" for i in range(1,9)]
    identity=dict(revision=pin["revision"],pin=hashfile(PIN),groups=groups,
                  archives={k:v["sha256"] for k,v in packages.items()})
    print("M49 verified",stage,canonical(identity).decode())


def retirement(exe,work):
    root=exe.parents[1]
    pack=root/"examples/conversation.pack.json"
    source=root/"examples/conversation.recording.json"
    old=work/"retired.pack.json"
    new=work/"replacement.pack.json"
    data=json.loads(pack.read_bytes())
    assert data["manifest"]["dependencies"]["adapter"]=="text-v1"
    data["manifest"]["dependencies"]["adapter"]="text-v0"
    data["checksum"]=sha(canonical(data["manifest"]))
    old.write_bytes(canonical(data))
    preserved=hashfile(old)
    info=json.loads(run(exe,"pack","inspect",old))
    assert info["read_only"] and info["missing"]==["version_pins"]
    for op in ("run","rules"):
        run(exe,"pack",op,old,status=2)
    assert json.loads(run(exe,"pack","review",source))["exportable"]
    run(exe,"pack","seal",source,"--reviewed","--out",new)
    assert new.read_bytes()==pack.read_bytes() and hashfile(old)==preserved
    result=json.loads(run(exe,"pack","run",new))
    assert result["pass"] and not result["network"] and result["effects"]==0
    assert result["digest"]=="9ca04763c02b260455c60f5b15350f716628ee3e46aaedbf214f7f2ab8eec552"


def examples(exe):
    root=exe.parents[1]
    # Match the written recipe before running its fixed command list. Never
    # evaluate arbitrary shell code extracted from a guide.
    lines=(root/"README.md").read_text().split("```sh\n",1)[1].split("```",1)[0]
    commands="""umask 077
sha256sum -c SHA256SUMS
bin/antigem-mock --help
bin/antigem-mock validate fixtures/turn.json
bin/antigem-mock replay fixtures/turn.json > actual.jsonl
cmp actual.jsonl fixtures/expected.jsonl
bin/antigem-mock pack run examples/conversation.pack.json
"""
    assert lines==commands
    result=subprocess.run(["bash","-euc",commands],cwd=root,capture_output=True,timeout=15,check=True)
    assert b"valid\n" in result.stdout and json.loads(result.stdout.splitlines()[-1])["pass"]


def rehearsal(work,packages):
    paths={}
    for profile in ("minimal","studio"):
        package=packages[profile]
        exe=unpack(ARCHIVES/package["tar"],package["sha256"],profile,work/profile)
        paths[profile]=exe
        examples(exe)
        retirement(exe,exe.parents[1])
    with Server(str(paths["studio"]),"--scenario",str(work/"studio/examples/preview.yaml")) as server:
        assert "python3 -B examples/client.py" in Path("docs/preview.md").read_text()
        ready=json.dumps(server.info|{"credentials":str(server.path)})
        client=subprocess.run(["python3","-B","examples/client.py"],input=ready+"\n",
                              capture_output=True,text=True,timeout=15,check=True)
        assert client.stdout.endswith("Hello, local client! 🌲\n") and not client.stderr
        assert not any(v in client.stdout for v in (server.keys["test"],server.keys["owner"]))
        server.shutdown()
    print("M49: both written replay recipes, streamed example, read-only retired pin and resealed recovery passed")


if __name__=="__main__":
    if not __debug__ or len(sys.argv)!=2:
        sys.exit(2)
    stage=sys.argv[1]
    if stage=="inventory":
        print(json.dumps(inventory(),indent=2))
    elif stage=="rehearsal":
        with tempfile.TemporaryDirectory() as temp:
            rehearsal(Path(temp), json.loads(PIN.read_bytes())["packages"])
    elif stage in {"start","offline","performance","long"}:
        verify(stage)
    else:
        sys.exit(2)
