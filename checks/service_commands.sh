#!/usr/bin/env bash
# Runtime ownership is verified on the host. Each tool runs in a nested
# network namespace. Observe both the loopback API and confined processes.
set -euo pipefail
exe=$(realpath "${1:-target/release/antigem-mock}")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/home"
env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$tmp/home" TMPDIR="$tmp" PRIVATE_MARKER=PRIVATE_MARKER \
    timeout -k 5 90 "$(command -v strace)" -f -qq -s 0 -o "$tmp/trace" \
    -e trace=network,execve,prlimit64,seccomp,openat,landlock_restrict_self,clone,clone3,kill \
    python3 -B checks/service_commands.py "$exe" "${2:-enabled}"
python3 -B checks/network.py "$tmp/trace" --loopback
