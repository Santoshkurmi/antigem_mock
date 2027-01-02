#!/usr/bin/env bash
# Redirect stdout to save a portable synthetic comparison and replay in a new file.
set -euo pipefail
[[ $# == 1 && -f "$1" && ! -L "$1" ]]
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$tmp" TMPDIR="$tmp" TRACE="$(command -v strace)" \
    unshare --user --map-root-user --net bash -ec '
        ip link set lo up
        [[ $(ip -o link | wc -l) == 1 ]]
        "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" \
            timeout -k 3 180 python3 -B checks/reduce.py target/release/antigem-mock "$1" >"$TMPDIR/case"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback >&2
        cat "$TMPDIR/case"
    ' bash "$1"
