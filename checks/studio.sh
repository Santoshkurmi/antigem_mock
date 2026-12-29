#!/usr/bin/env bash
# CHROMIUM points to an existing local Chromium-compatible headless executable.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
env -i PATH=/usr/bin:/bin HOME="$tmp" TMPDIR="$tmp" CHROMIUM="${CHROMIUM:?path to headless browser}" \
    SHOTS="${SHOTS:-}" unshare --user --map-root-user --net bash -ec '
      ip link set lo up
      [[ $(ip -o link | wc -l) == 1 ]]
      timeout 60s node studio/test.mjs
    '
