#!/usr/bin/env bash
# Run after building the release binary. Exercise the full protocol workload twice.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tracer=$(command -v strace)
env -i PATH=/usr/bin:/bin HOME="$tmp" TMPDIR="$tmp" TRACE="$tracer" \
    unshare --user --map-root-user --net bash -ec '
      ip link set lo up
      [[ $(ip -o link | wc -l) == 1 ]]
      echo "Measurement without syscall tracing"
      python3 -Bu checks/conversations.py target/release/antigem-mock full
      echo "Independent network audit"
      "$TRACE" -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" python3 -Bu checks/conversations.py target/release/antigem-mock full
      python3 -B checks/network.py "$TMPDIR/trace" --loopback
    '
