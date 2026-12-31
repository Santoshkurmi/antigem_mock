"""Disposable cross-surface checks for M46. Run inside the offline namespace."""
from contextlib import closing
import json
import os
from pathlib import Path
import random
import resource
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile

from server import Server, bearer, call
from sessions import chat, fixture

EXE = str(Path(sys.argv[1]).resolve())
CONTROL = "/control/v1/"
MARKERS = (b"private_marker", b"secret_sentinel", b"mock-owner-", b"mock-test-", b"mock-viewer-")
VIEWS = ("catalog", "requests", "keys", "sessions", "workspace", "metrics", "runner", "projects", "packs")


def clean(payload):
    raw = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
    if any(marker in raw.lower() for marker in MARKERS):
        raise AssertionError("private value in output")


def execute(*args, code=0, **opts):
    result = subprocess.run([EXE, *args], capture_output=True, timeout=12, **opts)
    clean(result.stdout + result.stderr)
    assert result.returncode == code, (args[0], result.returncode, result.stderr[:64])
    return result


def version(path):
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
        assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        return db.execute("PRAGMA user_version").fetchone()[0]


def migration(folder):
    path = folder / "state.db"
    backup = path.with_suffix(".v1-backup")
    with closing(sqlite3.connect(path)) as db:
        db.executescript("CREATE TABLE runs(id TEXT PRIMARY KEY,data BLOB NOT NULL); PRAGMA user_version=1;")
    path.chmod(0o600)
    original = path.read_bytes()

    def blocked(reason, **opts):
        result = execute("serve", "--state", path, code=2, cwd=folder, **opts)
        assert not result.stdout and result.stderr.strip() == reason
        assert path.read_bytes() == original and version(path) == 1

    path.chmod(0o644)
    blocked(b"private_file_required")
    path.chmod(0o600)
    alternate = folder / "adjacent"
    os.link(path, alternate)
    blocked(b"private_file_required")
    alternate.unlink()
    backup.symlink_to(alternate)
    blocked(b"backup_exists")
    assert backup.is_symlink() and not alternate.exists()
    backup.unlink()
    backup.write_bytes(b"existing")
    blocked(b"backup_exists")
    assert backup.read_bytes() == b"existing"
    backup.unlink()

    # Limit only this disposable subprocess. Never fill the host volume.
    def limited():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (4096, 4096))

    blocked(b"session_storage", preexec_fn=limited)
    if backup.exists():
        assert backup.stat().st_mode & 0o777 == 0o600
        backup.rename(folder / "incomplete")
    # A bounded, private tmpfs is mounted by boundaries.sh in a new mount
    # namespace. Fail closed on an unexpected volume. Never fill the host.
    assert folder.is_mount() and shutil.disk_usage(folder).total == 131072
    filler = folder / "filler"
    filler.write_bytes(bytes(shutil.disk_usage(folder).free))
    assert shutil.disk_usage(folder).free == 0
    blocked(b"session_storage")
    filler.unlink()
    if backup.exists():
        backup.rename(folder / "out-of-space")
    with Server(EXE, "--state", str(path)) as s:
        assert version(path) == 2 and version(backup) == 1
        assert backup.stat().st_mode & 0o777 == 0o600
        s.shutdown()
    # Restore to a different name and preserve the only original backup.
    old = backup.read_bytes()
    restored = folder / "restored.db"
    shutil.copy2(backup, restored)
    with Server(EXE, "--state", str(restored)) as s:
        assert version(restored) == 2 and backup.read_bytes() == old
        s.shutdown()
    return path


def reports(folder):
    suite = Path("examples/suite.json")
    recording = json.loads(Path("examples/conversation.recording.json").read_text())
    recording["turns"][0]["headers"] = {"Authorization": "Bearer SECRET_SENTINEL"}
    recording["turns"][0]["credentials"] = {"token": "PRIVATE_MARKER"}
    raw = folder / "import"
    raw.write_text(json.dumps(recording))
    pack = folder / "sealed"
    report = folder / "report"
    execute("pack", "review", raw)
    execute("pack", "seal", raw, "--reviewed", "--out", pack)
    clean(pack.read_bytes())
    assert pack.stat().st_mode & 0o777 == 0o600
    execute("pack", "rules", pack)
    execute("pack", "branch", pack, "2")
    report.write_bytes(execute("test", "run", suite, pack).stdout)
    for output in ("json", "text", "junit", "spans"):
        assert execute("test", "export", report, output).stdout
    execute("project", "run", "examples/project.json", "examples/project-steps.json", "--diff")
    invalid = json.loads(suite.read_text()) | {"title": "PRIVATE_MARKER"}
    raw.write_text(json.dumps(invalid))
    execute("test", "run", raw, pack, code=2)
    assert not list(folder.glob("*.new"))


def exercise(s, round_id):
    assert s.data.startswith("http://127.0.0.1:") and s.control.startswith("http://127.0.0.1:")
    for name in VIEWS:
        url = CONTROL + name
        for headers, status in (({}, 401), (s.test, 401), (s.owner | {"Origin":"null"}, 403),
                                (s.owner | {"Host":"example.invalid"}, 403)):
            clean(call(s.control, url, headers, expected=status))
        clean(call(s.data, url, s.test, expected=404))
    once = s.issue(ttl_seconds=100)
    call(s.data, "/openai/v1/check", bearer(once["test"]))
    call(s.control, CONTROL + "keys/" + str(once["id"]), s.owner, "DELETE")
    call(s.data, "/openai/v1/check", bearer(once["test"]), expected=401)
    chat(s, "redaction" + str(round_id), "PRIVATE_MARKER SECRET_SENTINEL")
    # Seeded permutations of non-JSON input must never mutate the catalog.
    before = call(s.control, CONTROL + "catalog", s.owner)
    rng = random.Random(137)
    for size in (1, 2, 7, 31, 256, 4095, 4096, 4097):
        data = b"!" + rng.randbytes(size - 1)
        clean(call(s.control, CONTROL + "catalog/activate", s.owner | {"Content-Type":"application/json"},
                   "POST", data, 400))
    assert call(s.control, CONTROL + "catalog", s.owner) == before
    for name in VIEWS:
        clean(call(s.control, CONTROL + name, s.owner))


def review(folder):
    for marker in MARKERS:
        try:
            clean(b"sample" + marker.upper())
        except AssertionError:
            continue
        raise AssertionError("missed privacy control")
    state = migration(Path(sys.argv[2]))
    config = folder / "flow.json"
    config.write_text(json.dumps(fixture(5)))
    args = ("--scenario", str(config), "--state", str(state))
    for i in range(2):
        with Server(EXE, *args) as s:
            if i:
                call(s.control, CONTROL + "requests", old_owner, expected=401)
                call(s.data, "/openai/v1/check", old_test, expected=401)
            exercise(s, i)
            outputs = folder / f"exports-{i}"
            outputs.mkdir(mode=0o700)
            reports(outputs)
            if not i:
                old_owner, old_test = s.owner, s.test
                s.proc.kill()
                out, err = s.proc.communicate(timeout=5)
                clean(out + err)
                assert s.proc.returncode == -signal.SIGKILL
            else:
                s.shutdown()
        assert version(state) == 2
        for path in state.parent.glob("state.*"):
            clean(path.read_bytes())
    print("M46: nine control views, exports, two identities, forced restart, quota failure, full disk and backup restoration passed")


if __name__ == "__main__":
    if not __debug__:
        sys.exit(2)
    with tempfile.TemporaryDirectory() as tmp:
        review(Path(tmp))
