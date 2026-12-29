"""Report untraced resource usage of the small replay in an isolated parent."""
from pathlib import Path
import resource
import json
import subprocess
import sys

exe, mode = sys.argv[1:]
resource.setrlimit(resource.RLIMIT_AS, (64 << 20, 64 << 20))
run = subprocess.run([exe, "replay", "fixtures/turn.json", "--metrics"], timeout=5,
                     check=True, capture_output=True)
assert run.stdout == Path("fixtures/expected.jsonl").read_bytes()
rss = json.loads(run.stderr)["peak_rss_kib"]
print(f"{mode} release {Path(exe).stat().st_size} bytes, Linux VmHWM {rss} KiB")
assert 0 < rss <= 65536
