#!/usr/bin/env bash
# Argument is a directory of extracted, reviewed test wheels.
set -euo pipefail
deps=$(realpath "${1:?expected SDK module directory}")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tracer=$(command -v strace)
mkdir -p "$tmp/home"
env -i ANTIGEM_NO_UPDATE=1 HOME="$tmp/home" TMPDIR="$tmp" PATH=/usr/bin:/bin PYTHONPATH="$deps" \
    unshare --user --map-root-user --net bash -ec '
        ip link set lo up
        [[ $(ip -o link | wc -l) == 1 ]]
        "$1" -f -qq -s 0 -e trace=network -o "$TMPDIR/trace" python3 -B checks/sdk.py target/release/antigem-mock
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        node checks/sdk-client/audit.mjs
        checks/sdk-client/node_modules/.bin/tsc -p checks/sdk-client
        "$1" -f -qq -s 0 -e trace=network -o "$TMPDIR/trace" timeout 300s python3 -B checks/clients.py target/release/antigem-mock
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
    ' bash "$tracer"
