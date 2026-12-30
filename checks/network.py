"""Audit strace network syscalls separately from application counters."""
from pathlib import Path
import re
import sys

local = sys.argv[2:] == ["--loopback"]
listening = set()
connections = 0
pending = {}
# Multi-day traces may exceed available RAM. Keep only live unfinished calls
# and the bounded set of listener ports, never the complete syscall log.
for line in Path(sys.argv[1]).open(encoding="utf-8"):
    pid, _, op = line.partition(" ")
    op = op.strip()
    if op.endswith("<unfinished ...>"):
        pending[pid] = op.split("<unfinished", 1)[0]
        continue
    if op.startswith("<... "):
        op = pending.pop(pid, "") + op.partition("resumed>")[2].strip()
    if "AF_INET" not in op or op.startswith(("socket(", "socketpair(")):
        continue
    target = re.search(r'sin_port=htons\((\d+)\), sin_addr=inet_addr\("127\.0\.0\.1"\)', op)
    if not local or not target:
        sys.exit("unexpected IP address in " + op.split("(")[0])
    port = int(target[1])
    if op.startswith("getsockname("):
        listening.add(port)
    if op.startswith(("connect(", "sendto(", "sendmsg(", "sendmmsg(")):
        if port not in listening:
            sys.exit("unexpected loopback peer")
        connections += 1

if any("AF_INET" in partial for partial in pending.values()):
    sys.exit("incomplete IP trace")
if local and connections == 0:
    sys.exit("missing loopback traffic")
print(f"isolated trace: {connections} scoped connections, zero outside attempts")
