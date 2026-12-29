"""Inspect syscall traces independently of application counters (Linux strace)."""
from pathlib import Path
import re
import sys

peers = 0
for line in Path(sys.argv[1]).read_text().splitlines():
    if "AF_INET" not in line:
        continue
    if re.search(r"\b(socket|socketpair)\(", line):
        continue
    # Initial replay harness has no IP peers.
    peers += 1
if peers:
    sys.exit(f"unexpected IP traffic: {peers} records")
print("isolated trace: zero IP peers")
