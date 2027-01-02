"""Validate artifacts and rehearse upgrades without touching any user installation."""
from contextlib import closing, redirect_stdout
from hashlib import sha256
import http.client
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
from unittest.mock import patch
from urllib.parse import urlsplit

from server import Server, call
from sessions import all_runs, chat, fixture, manage

ROOT = Path.cwd()
FILES = {"release/documents.txt", "release/examples.txt", "docs/portable-review.md",
         "docs/database-studio.md", "docs/service-git.md", "docs/service-boundaries.md",
         "bin/antigem-mock","README.md","LICENSE","HELP.txt","RUST.tsv","NOTICES.txt",
         "PACKAGE.json","SHA256SUMS","Cargo.lock","schemas/v1.json","fixtures/turn.json",
         "fixtures/expected.jsonl","fixtures/hello-request.json","fixtures/catalog.json",
         "examples/hello.json","examples/project.json","examples/project-steps.json",
         "examples/conversation.pack.json","examples/conversation.recording.json","examples/suite.json"}
STUDIO = {"UI.lock","UI-NOTICES.txt","examples/preview.yaml","examples/service-data.json"}
STUDIO.update("examples/starters/"+name+".json" for name in
              ["inventory", "shop", "chat", "media", "saas", "ledger", "telemetry"])


def require(ok):
    if not ok:
        raise ValueError("archive verification failed")


def hashfile(path):
    with path.open("rb") as f:
        return sha256(f.read()).hexdigest()


def read_index(text):
    rows=[line.split("  ") for line in text.splitlines()]
    mapping={name:checksum for checksum,name in rows}
    require(len(rows)==len(mapping))
    return mapping


def unpack(archive, expected, profile, target):
    require(hashfile(archive)==expected)
    allowed=FILES | (STUDIO if profile=="studio" else set())
    with tarfile.open(archive,mode="r:") as tar:
        entries=tar.getmembers()
        require({e.name for e in entries}==allowed and len(entries)==len(allowed))
        for e in entries:
            require(e.isfile() and e.uid==e.gid==e.mtime==0 and not e.uname and not e.gname)
            require(e.mode==(0o755 if e.name=="bin/antigem-mock" else 0o644))
        contents={e.name:tar.extractfile(e).read() for e in entries}
    checksums=read_index(contents["SHA256SUMS"].decode())
    require(set(checksums)==allowed-{"SHA256SUMS"})
    for name,checksum in checksums.items():
        require(sha256(contents[name]).hexdigest()==checksum)
    manifest=json.loads(contents["PACKAGE.json"])
    require(manifest["schema"]=="antigem.package/v1" and manifest["version"]==json.loads((ROOT/"version.json").read_bytes())["version"])
    require(manifest["profile"]==profile and not manifest["worker"] and not manifest["release"])
    require(manifest["target"]==os.uname().machine+"-unknown-linux-gnu")
    features = [] if profile=="minimal" else [
        "distribution", "yaml", "server", "studio", "realtime", "extensions",
        "development", "scripting", "commands", "updates"]
    require(manifest["features"] == features)
    require(manifest.get("sqlite") == ("bundled" if profile=="studio" else None))
    for kind in ("documents", "examples"):
        name = "release/"+kind+".txt"
        require(manifest["embedded"][kind] == checksums[name] == hashfile(ROOT/name))
    for name in allowed:
        if name.startswith(("docs/", "schemas/", "examples/", "fixtures/")):
            require(contents[name] == (ROOT/name).read_bytes())
    require(manifest["inputs"]==hashfile(ROOT/"release/inputs.sha256"))
    require(manifest["sha256"]==checksums["bin/antigem-mock"]==hashfile(ROOT/"target/review"/profile))
    require(contents["RUST.tsv"] == (ROOT/"release/dependencies.tsv").read_bytes() and b"Apache License" in contents["NOTICES.txt"])
    if profile=="studio":
        require(set(manifest["frontend"])=={"solid-js","csstype","seroval","seroval-plugins"})
        require(b"solid-js 1.9.21" in contents["UI-NOTICES.txt"])
        require(not any(bad in contents["UI.lock"].lower() for bad in (b"react-dom@",b"/react@",b"preact@")))
        require(manifest["assets"]=={p.name:hashfile(p) for p in (ROOT/"studio/dist").iterdir()})
    target.mkdir(mode=0o700)
    for name,body in contents.items():
        p=target/name
        p.parent.mkdir(exist_ok=True)
        with p.open("xb") as f:
            f.write(body)
        p.chmod(0o755 if name.startswith("bin/") else 0o644)
    return target/"bin/antigem-mock"


def run(exe,*args,status=0):
    out=subprocess.run([exe,*args],cwd=exe.parents[1],capture_output=True,timeout=10)
    assert out.returncode==status,(args[0],out.returncode,out.stderr[:70])
    assert not any(term in out.stdout+out.stderr for term in (b"SECRET_SENTINEL",b"PRIVATE_MARKER",b"mock-owner-"))
    return out.stdout


def offline(exe):
    root=exe.parents[1]
    help_text = run(exe,"--help")
    assert help_text == (root/"HELP.txt").read_bytes()
    profile = json.loads((root/"PACKAGE.json").read_text())["profile"]
    assert (b"ui [--services]" in help_text) == (profile == "studio")
    assert (b"SCRIPT.yaml" in help_text) == (profile == "studio")
    assert b"workspace probe|preview" not in help_text
    if profile == "studio":
        assert b"--services" in run(exe, "ui", "--help")
    pages = (root/"release/documents.txt").read_text().splitlines()
    examples = (root/"release/examples.txt").read_text().splitlines()
    assert [page["path"] for page in json.loads(run(exe,"docs","list","--json"))["pages"]] == pages
    assert run(exe, "example").decode().splitlines() == examples
    for name in pages:
        assert run(exe,"docs","get",name) == (ROOT/name).read_bytes(), name
    for name in examples:
        assert run(exe,"example",name) == (ROOT/name).read_bytes(), name
    assert run(exe,"validate","fixtures/turn.json")==b"valid\n"
    assert run(exe,"replay","fixtures/turn.json")== (root/"fixtures/expected.jsonl").read_bytes()
    report=json.loads(run(exe,"pack","run","examples/conversation.pack.json"))
    assert report["pass"] and len(report["cases"])==3 and not report["network"] and not report["effects"]
    assert not json.loads(run(exe,"workspace","probe",status=2))["available"]
    run(exe,"validate","examples/hello.json")
    return run(exe,"project","run","examples/project.json","examples/project-steps.json","--diff")


def storage(exe,work):
    def snapshot(path,version):
        with closing(sqlite3.connect(path.as_uri()+"?mode=ro",uri=True)) as db:
            assert db.execute("PRAGMA integrity_check").fetchone()==("ok",)
            assert db.execute("PRAGMA user_version").fetchone()==(version,)
            return db.execute("SELECT id,data FROM runs ORDER BY id").fetchall()

    scenario=work/"scenario.json"
    scenario.write_text(json.dumps(fixture(5)))
    def serve(path):
        return Server(str(exe),"--scenario",str(scenario),"--state",str(path))
    initial=work/"initial.db"
    with serve(initial) as s:
        for label in ("alpha","beta"):
            chat(s,label,"PRIVATE_MARKER")
        s.shutdown()
    before=snapshot(initial,2)
    assert len(before)==2 and b"PRIVATE_MARKER" not in initial.read_bytes()
    path=work/"legacy.db"
    path.touch(mode=0o600)
    with closing(sqlite3.connect(path)) as db:
        db.executescript("CREATE TABLE runs(id TEXT PRIMARY KEY,data BLOB NOT NULL); PRAGMA user_version=1;")
        db.executemany("INSERT INTO runs VALUES (?,?)",before)
        db.commit()
    backup=path.with_suffix(".v1-backup")
    for copy in (path,work/"restored.db"):
        if copy!=path:
            shutil.copy2(backup,copy)
        assert snapshot(copy,1)==before
        with serve(copy) as s:
            previous=all_runs(s)
            assert sorted(r["run"] for r in previous)==["alpha","beta"]
            assert all(r["detached"] and r["key_id"] is None for r in previous)
            assert snapshot(copy.with_suffix(".v1-backup"),1)==before
            for r in previous:
                manage(s,r,"attach",key_id=1)
                assert chat(s,r["run"])["choices"][0]["message"]["content"]=="continue"
            s.shutdown()
        assert [json.loads(b)["turn"] for _,b in snapshot(copy,2)]==[2,2]
        assert snapshot(backup,1)==before
    with closing(sqlite3.connect(initial)) as db:
        db.execute("PRAGMA user_version=99")
    old=hashfile(initial)
    run(exe,"serve","--state",initial,status=2)
    assert hashfile(initial)==old


def upgrade(minimal,studio,work):
    old=work/"original"
    old.mkdir()
    source=minimal.parents[1]/"examples"
    for name in ("hello.json","project.json","project-steps.json","conversation.recording.json"):
        shutil.copy2(source/name,old/name)
    hashes={p.name:hashfile(p) for p in old.iterdir()}
    backup=work/"backup"
    shutil.copytree(old,backup)
    def check(exe,directory):
        run(exe,"validate",directory/"hello.json")
        return run(exe,"project","run",directory/"project.json",directory/"project-steps.json","--diff")
    diff=check(minimal,old)
    draft=work/"upgrade"
    shutil.copytree(backup,draft)
    assert check(studio,draft)==diff
    recording=json.loads((draft/"conversation.recording.json").read_text())
    legacy=dict(schema="antigem.recording/v0",requests=recording["turns"],artifacts=recording["artifacts"])
    raw=draft/"v0.json"
    raw.write_text(json.dumps(legacy))
    assert json.loads(run(studio,"pack","review",raw))["exportable"]
    sealed=draft/"new.pack"
    run(studio,"pack","seal",raw,"--reviewed","--out",sealed)
    assert json.loads(run(studio,"pack","run",sealed))["pass"]
    future=json.loads((draft/"hello.json").read_text())|{"schema":"antigem.rules/v99"}
    (draft/"hello.json").write_text(json.dumps(future))
    run(studio,"validate",draft/"hello.json",status=2)
    assert {p.name:hashfile(p) for p in old.iterdir()}==hashes
    restored=work/"rollback"
    shutil.copytree(backup,restored)
    assert {p.name:hashfile(p) for p in restored.iterdir()}==hashes
    assert check(minimal,restored)==diff
    assert check(studio,restored)==diff
    storage(studio,work)


def interrupted(archive,work):
    # Interrupt an actual staged copy while the prior installation is active.
    dest=work/"incoming"
    with subprocess.Popen([sys.executable,"-B","-c", """
import os,sys,time
with open(sys.argv[1],"rb") as src, open(sys.argv[2],"xb") as out:
    out.write(src.read(4096))
    out.flush()
    os.fsync(out.fileno())
    print("staged",flush=True)
    time.sleep(30)
""",archive,dest],stdout=subprocess.PIPE) as proc:
        assert proc.stdout.readline()==b"staged\n"
        proc.kill()
        assert proc.wait(timeout=5)==-signal.SIGKILL
    assert dest.stat().st_size==4096
    # Also corrupt a member in an otherwise readable archive. Even when its
    # outer checksum is recomputed the inner file inventory must reject it.
    bad = work / "damaged.tar"
    shutil.copyfile(archive, bad)
    with tarfile.open(bad, mode="r:") as tar:
        offset = tar.getmember("fixtures/turn.json").offset_data
    with bad.open("r+b") as f:
        f.seek(offset)
        f.write(b"!")
    for path,signature in ((dest,hashfile(archive)),(archive,"0"*64),(bad,hashfile(bad))):
        try:
            unpack(path,signature,"studio",work/"invalid")
        except ValueError:
            pass
        else:
            raise AssertionError("damaged or mismatched archive accepted")
        assert not (work/"invalid").exists()


def failed_build(work):
    # Fail between archives. The caller must never see a partial output set.
    sys.path.insert(0,str(ROOT/"release"))
    try:
        import package
    finally:
        sys.path.pop(0)
    parent=work/"assembly"
    parent.mkdir()
    out=parent/"draft"
    original=package.payload
    def fail(profile,binary,*args):
        if profile=="studio":
            assert len(list(parent.rglob("*.tar")))==1 and not out.exists()
            raise OSError("test failure between packages")
        return original(profile,binary,*args)
    with patch.object(package,"payload",fail), redirect_stdout(None):
        try:
            package.prepare(out)
        except OSError as exc:
            assert str(exc)=="test failure between packages"
        else:
            raise AssertionError("accepted incomplete build")
    assert not list(parent.iterdir())
    out.mkdir()
    link=parent/"link"
    link.symlink_to(out)
    for path in (out,link):
        try:
            package.prepare(path)
        except ValueError:
            pass
        else:
            raise AssertionError("replaced existing output")
    assert link.is_symlink() and not list(out.iterdir())
    print("M48: interrupted assembly cleaned up and existing outputs refused",flush=True)


def artifacts(folder,work):
    mapping=read_index((folder/"SHA256SUMS").read_text())
    assert len(mapping)==2
    paths={}
    for profile in ("minimal","studio"):
        archive,=folder.glob("*-"+profile+".tar")
        if profile=="studio":
            interrupted(archive,work)
        paths[profile]=unpack(archive,mapping[archive.name],profile,work/profile)
    small,full=paths["minimal"],paths["studio"]
    assert offline(small)==offline(full)
    run(small,"serve",status=2)
    run(small,"validate",full.parents[1]/"examples/preview.yaml",status=2)
    upgrade(small,full,work)
    print("M48: archive inventory, damaged copy, refusal, v0 recording, two v1 sessions, v2 restore and workspace rollback passed",flush=True)
    return full


def assets(s,base):
    for name,expected in json.loads((base/"PACKAGE.json").read_text())["assets"].items():
        client=http.client.HTTPConnection("127.0.0.1",urlsplit(s.control).port,timeout=5)
        try:
            client.request("GET","/" if name=="index.html" else "/"+name)
            response=client.getresponse()
            assert response.status==200 and sha256(response.read()).hexdigest()==expected
        finally:
            client.close()


def serve(exe):
    base=exe.parents[1]
    with Server(str(exe),"--require-key","--scenario",str(base/"examples/preview.yaml")) as s:
        assets(s,base)
        browser(s.info|{"credentials":str(s.path)})
        s.shutdown()


def browser(record):
    subprocess.run(["node","checks/sdk-client/package.mjs"],input=json.dumps(record).encode(),timeout=45,check=True)


if __name__=="__main__":
    if not __debug__:
        sys.exit(2)
    with tempfile.TemporaryDirectory() as tmp:
        failed_build(Path(tmp))
        serve(artifacts(Path(sys.argv[1]).resolve(),Path(tmp)))
