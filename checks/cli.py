"""User-facing CLI checks, including fixture rejection and content-safe failures."""
from pathlib import Path
import json
import os
import subprocess
import sys

exe, mode = sys.argv[1:]
assert mode in {"--no-default-features", "--all-features", "distribution"}
server = mode != "--no-default-features"
root = Path.cwd()
work = Path(os.environ["TMPDIR"]) / "work"
fixtures = root / "fixtures"


def run(op, path, status):
    result = subprocess.run([exe, op, path], cwd=work, capture_output=True, timeout=5)
    assert result.returncode == status, (status, result.returncode, result.stderr[:100])
    assert b"PRIVATE_MARKER" not in result.stderr
    if status == 2:
        assert not result.stdout
    return result


# The minimal binary lacks effects. In the nested offline test namespace
# even a full build cannot authenticate system runtime ownership.
workspace=subprocess.run([exe,"workspace","probe"],cwd=work,capture_output=True,timeout=12)
v=json.loads(workspace.stdout)
assert workspace.returncode==2 and v["mode"]=="virtual" and not v["available"]
assert v["reason"]==("workspace_isolation_unavailable" if mode=="--all-features" else "effects_feature_or_target_unavailable")
source = fixtures / "turn.json"
rules = root / "examples" / "hello.json"
assert run("validate", rules, 0).stdout == b"valid\n"
why = subprocess.run([exe,"explain",rules,"--request", fixtures / "hello-request.json"],
                     capture_output=True,timeout=5,check=True)
assert json.loads(why.stdout)["winner"]=="greet" and b"Hello" not in why.stdout
help_result = subprocess.run([exe, "--help"], capture_output=True, check=True)
assert b"replay" in help_result.stdout
assert (b"serve" in help_result.stdout) == server
assert run("validate", source, 0).stdout == b"valid\n"
expected = (fixtures / "expected.jsonl").read_bytes()
for _ in range(2):
    assert run("replay", source, 0).stdout == expected
yaml = fixtures / "turn.yaml"
if server:
    assert run("replay", yaml, 0).stdout == expected
else:
    assert run("replay", yaml, 2).stderr == b"yaml_disabled\n"
bad = work / "bad.json"
bad.write_bytes(b'{"PRIVATE_MARKER":1,"PRIVATE_MARKER":2}')
assert run("validate", bad, 2).stderr == b"duplicate_key\n"
bad.write_bytes(b"x" * (2**20 + 1))
assert run("replay", bad, 2).stderr == b"input_limit\n"
data = json.loads(source.read_text())
data["requires"].append("fault")
data["actions"][-1] = {"type": "fail", "fault": "interrupted"}
bad.write_text(json.dumps(data))
assert json.loads(run("replay", bad, 1).stdout.splitlines()[-1])["outcome"] == "interrupted"
data["schema"] = "antigem.mock/v99"
bad.write_text(json.dumps(data))
assert run("replay", bad, 2).stderr == b"invalid_contract\n"
bad.unlink()
assert not list(work.iterdir())
print("CLI regression passed", mode)
