"""Independent observer of the reviewed, private Linux workspace profile."""
from copy import deepcopy
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time

exe=Path(sys.argv[1]).resolve()
source=Path("examples/workspace.json").resolve()
job=json.loads(source.read_text())
work=Path(os.environ["TMPDIR"])
script=work/"review.json"
tracer=os.environ["TRACE"]
target="src/price.ts"


def invoke(*args,code=0,inspect=False):
    argv=[exe,"workspace",*args]
    if inspect:
        argv=[tracer,"-f","-qq","-s","160","-e","trace=network,%file,seccomp,prlimit64,kill","-o",work/"observe",*argv]
    p=subprocess.run(argv,timeout=25,cwd=work,capture_output=True)
    assert p.returncode==code,(args[0],p.returncode,p.stderr[:64])
    assert b"PRIVATE_MARKER" not in p.stdout+p.stderr and b"SECRET_SENTINEL" not in p.stdout+p.stderr
    if p.stdout:return json.loads(p.stdout)


def plan(v):
    script.write_text(json.dumps(v))
    data=invoke("preview",script)
    assert data["preview"] and data["effects"]==0 and len(data["review_digest"])==64
    return data["review_digest"]


def h(s):
    return hashlib.sha256(s.encode()).hexdigest()


def document(fault="none"):
    v=deepcopy(job)
    v["steps"]=v["steps"][:1]
    v["steps"][0]["fault"]=fault
    return v


def test_normal():
    probe=invoke("probe")
    assert probe["available"] and probe["jobs_created"]==0 and not probe["host_mounts_writable"]
    for party in ("worker","client"):
        assert probe[party]["seccomp"] and not probe[party]["capabilities"]
    grant=plan(job)
    assert grant=="ae3decd8b5dcf46872e2b2fc301c5b5b3a7735ccb69bf0e4d4597314a86021fd"
    out=invoke("run",script,"--grant",grant,inspect=True)
    assert out["client_accepted"] and out["complete"] and out["workspace_closed"]
    assert out["mode"]=="disposable" and out["revision"]==3
    assert out["worker_boundary"]["seccomp"] and out["client_boundary"]["seccomp"]
    assert out["actor"]=="developer" and len(out["reports"])==3
    original=h(job["files"][target])
    edited=h(job["steps"][0]["text"])
    seen=set()
    for r,pair,operation in zip(out["reports"],[(original,edited),(edited,edited),(edited,original)],job["steps"],strict=True):
        receipt=r["receipt"]
        assert receipt["real_file"] and receipt["id"]==operation["id"] and receipt["path"]==target
        assert receipt["run"]==out["run"] and r["verified"] and r["attempts"]==1 and not r["recovered"]
        assert (receipt["before"],receipt["after"])==pair
        assert (receipt["target"]==receipt["postimage"])==(receipt["action"]=="assert_text")
        seen.add(receipt["grant"])
    assert len(seen)==3 and all(v["before"]==v["after"]for v in out["files"])
    # The observer must see both exchanges and their surrounding journal records.
    raw=(work/"observe").read_text()
    assert "PRIVATE_MARKER" not in raw
    assert len(re.findall('renameat2.+RENAME_EXCHANGE',raw))==2
    assert len(re.findall('seccomp\\(SECCOMP_SET_MODE_FILTER',raw))>=7
    assert "RESOLVE_BENEATH" in raw and "RESOLVE_NO_SYMLINKS" in raw and "RESOLVE_NO_XDEV" in raw
    assert "socket(AF_UNIX" in raw and "EPERM" in raw
    assert not re.search(r"socket\(AF_INET6?",raw)
    assert "RLIMIT_NPROC, {rlim_cur=0, rlim_max=0}" in raw
    for n in ("00","02"):
        intent=raw.index('"'+n+'.intent", RENAME_NOREPLACE')
        delivery=raw.index("RENAME_EXCHANGE",intent)
        result=raw.index('"'+n+'.result", RENAME_NOREPLACE')
        assert intent<delivery<result
    for line in raw.splitlines():
        if "O_CREAT" in line or "RENAME_EXCHANGE" in line:
            # Only private relative files and read-only runtime mount points.
            paths=re.findall(r'"([^"]*)"',line)
            assert all(not value.startswith("/") and ".." not in value.split("/") for value in paths)
            assert all(value in {"sim","libc.so.6","libm.so.6","libgcc_s.so.1","libsqlite3.so.0","ld-linux-x86-64.so.2",
                                  "src/price.ts","price.ts","README.md",".workspace.new",".pending"}
                       or re.fullmatch(r"\.0[012]\.(?:intent|result|grant|ready)\.new",value) for value in paths),paths
    repeat=invoke("run",script,"--grant",grant,"--cancel-before","check",code=1)
    assert repeat["run"]!=out["run"] and repeat["outcome"]=="canceled" and len(repeat["reports"])==1
    assert repeat["reports"][0]["receipt"]["grant"] not in seen
    mutated=deepcopy(job)
    mutated["steps"][0]["text"]="another change"
    script.write_text(json.dumps(mutated))
    assert invoke("run",script,"--grant",grant,code=2)is None
    for key,value in [("path","../other"),("path","/tmp/x"),("path","x/../../outside"),("path","x\\y"),
                      ("action","shell"),("text","SECRET_SENTINEL"),("expected",2),("before","stale")]:
        v=document()
        v["steps"][0][key]=value
        script.write_text(json.dumps(v))
        rejected=invoke("preview",script,code=2)
        assert rejected is None or rejected["available"] is False and rejected["reason"]=="invalid_workspace_job"
    # The private entry point cannot create a workspace when called on the host.
    assert invoke("_inside","supervisor",code=2)is None


def test_faults():
    expected={"swap_directory":"stale_target","swap_file":"stale_target","link":"link_refused","hard_link":"link_refused",
              "read_only":"permission_changed","disk_full":"disk_full","cancel":"canceled","expire":"expired",
              "revoke":"revoked","interrupt":"interrupted_before_commit","ambiguous":"ambiguous_delivery",
              "lost_ack":"completed","lost_receipt":"completed"}
    for fault,status in expected.items():
        grant=plan(document(fault))
        ok=status=="completed"
        result=invoke("run",script,"--grant",grant,code=0 if ok else 1)
        assert result["outcome"]==status,(fault,result["outcome"])
        assert result["client_accepted"]==ok and result["workspace_closed"] and result["reexecutions"]==0
        assert result["files"][0]["path"]=="README.md"
        assert result["files"][0]["before"]==result["files"][0]["after"]
        if ok:
            row=result["reports"][0]
            assert row["recovered"] and row["attempts"]==1 and row["verified"]
            assert row["evidence"]==("journal" if fault=="lost_ack"else "postimage")
            assert row["receipt"]["after"]==h(job["steps"][0]["text"])
        else:
            assert not result["reports"] and result["revision"]==1
            if fault in ["cancel","expire","revoke","interrupt","disk_full","swap_file"]:
                assert result["files"][1]["before"]==result["files"][1]["after"]
    v=document()
    v["steps"][0].update(action="assert_text",text="deliberately wrong")
    assert invoke("run",script,"--grant",plan(v),code=1)["outcome"]=="assertion_failed"

def descendants(pid):
    try:
        yield str(pid)
        for child in Path(f"/proc/{pid}/task/{pid}/children").read_text().split():
            yield from descendants(child)
    except (FileNotFoundError,ProcessLookupError):
        pass


def test_kill():
    grant=plan(document("hold"))
    with subprocess.Popen([exe,"workspace","run",script,"--grant",grant],cwd=work,
                          stdout=subprocess.PIPE,stderr=subprocess.PIPE) as launcher:
        try:
            end=time.monotonic()+6
            worker=None
            while time.monotonic()<end and launcher.poll()is None:
                ids=list(descendants(launcher.pid))
                for pid in ids:
                    proc=Path("/proc")/pid
                    try:
                        argv=(proc/"cmdline").read_bytes().split(b"\0")
                        if argv[:4]==[b"/sim",b"workspace",b"_inside",b"perform"] and (proc/"root/work/ledger/00.intent").exists():
                            worker=proc
                            break
                    except (FileNotFoundError,ProcessLookupError):pass
                if worker:break
                time.sleep(.008)
            assert worker and len(ids)<=6
            # Independent live read of the test process's namespace only.
            root=worker/"root"
            assert (root/"work/tree"/target).read_text()==job["files"][target]
            assert (root/"work/tree/README.md").read_text()==job["files"]["README.md"]
            assert (root/"work/ledger/00.intent").exists() and not (root/"work/ledger/00.result").exists()
            assert not (root/"home").exists() and not (root/"etc").exists()
            assert b"PRIVATE_MARKER"not in (worker/"environ").read_bytes()
            for ns in ["mnt","net","pid","user","ipc","uts","cgroup"]:
                assert (worker/"ns"/ns).readlink()!=Path("/proc/self/ns",ns).readlink()
            status=(worker/"status").read_text()
            assert "NoNewPrivs:\t1" in status and "Seccomp:\t2" in status and "CapEff:\t0000000000000000"in status
            links=(worker/"net/dev").read_text().splitlines()[2:]
            assert [x.split(":")[0].strip()for x in links]==["lo"]
            limits=(worker/"limits").read_text()
            assert re.search(r"Max processes\s+0\s+0",limits)
            assert re.search(r"Max open files\s+32\s+32",limits)
            for mount in (worker/"mountinfo").read_text().splitlines():
                m=mount.split()
                if m[4]=="/work":
                    assert " - tmpfs " in mount and "size=1024k" in mount
                else:
                    assert "ro" in m[5].split(",")
                    assert m[4] in {"/","/proc","/sim","/lib64/ld-linux-x86-64.so.2","/usr/lib/libc.so.6",
                                    "/usr/lib/libsqlite3.so.0","/usr/lib/libm.so.6","/usr/lib/libgcc_s.so.1"}
            assert not any((worker/"fd"/fd.name).readlink().as_posix().startswith("socket:")for fd in (worker/"fd").iterdir())
        finally:
            if launcher.poll()is None:launcher.kill()
            launcher.wait(timeout=4)
        assert launcher.returncode==-signal.SIGKILL
        end=time.monotonic()+4
        while any(Path("/proc",pid).exists() for pid in ids)and time.monotonic()<end:time.sleep(.02)
        assert not any(Path("/proc",pid).exists()for pid in ids)


def run():
    # Check a sentinel next to a plausible but unmounted target before and
    # after every phase. A failed sandbox must never fall back to the cwd.
    adjacent=work/"src"
    adjacent.mkdir()
    fence=work/target
    fence.write_text("PRIVATE_MARKER")
    check=(fence.stat().st_ino,fence.stat().st_mtime_ns,fence.read_bytes())
    test_normal()
    test_faults()
    test_kill()
    assert (fence.stat().st_ino,fence.stat().st_mtime_ns,fence.read_bytes())==check
    assert set(adjacent.iterdir())=={fence} and not (work/"ledger").exists() and not (work/"tree").exists()
    assert not any((work/"home").iterdir())
    print("M30: two isolated peers, independent mount, file, syscall, process and grant checks, 13 fault outcomes, kill cleanup and zero off-target writes passed")


run()
