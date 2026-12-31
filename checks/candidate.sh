#!/usr/bin/env bash
# Rehearse the operator instructions and provider update on a disposable pair.
set -euo pipefail
umask 077
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/home"
env -i PATH=/usr/bin:/bin HOME="$tmp/home" TMPDIR="$tmp" TRACE="$(command -v strace)" \
    LC_ALL=C.UTF-8 unshare --user --map-root-user --net bash -euc '
        ip link set lo up
        [[ $(ip -o link | wc -l) == 1 ]]
        for suite in "candidate.py rehearsal" "presets.py target/release/antigem-mock"; do
            read -r script arg <<<"$suite"
            "$TRACE" --seccomp-bpf -qq -f -s 0 -e trace=network -o "$TMPDIR/trace" \
                timeout 60s python3 -B "checks/$script" "$arg"
            python3 -B checks/network.py "$TMPDIR/trace" --loopback
        done
    '
