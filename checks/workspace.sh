#!/usr/bin/env bash
# Run directly as an ordinary account on the supported Linux target. The
# launcher must see real root ownership to authenticate the system runtime.
set -euo pipefail
exe=$(realpath "${1:-target/release/antigem-mock}")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/home"
env -i PATH=/usr/bin:/bin HOME="$tmp/home" TMPDIR="$tmp" TRACE="$(command -v strace)" \
    PRIVATE_MARKER=PRIVATE_MARKER timeout 90s python3 -B checks/workspace.py "$exe"
python3 -B checks/network.py "$tmp/observe"
