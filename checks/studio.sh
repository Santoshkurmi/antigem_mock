#!/usr/bin/env bash
# CHROMIUM points to an existing local Chromium-compatible headless executable.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
env -i PATH=/usr/bin:/bin HOME="$tmp" TMPDIR="$tmp" CHROMIUM="${CHROMIUM:?path to headless browser}" \
    PACKAGE_REVIEW="${PACKAGE_REVIEW:-0}" \
    OBSERVE="${OBSERVE:-0}" SHOTS="${SHOTS:-}" unshare --user --map-root-user --net bash -ec '
      ip link set lo up
      [[ $(ip -o link | wc -l) == 1 ]]
      source checks/browser.sh
      timeout 90s node studio/test.mjs
      TEST_LAN=1 timeout 90s node studio/first-run.mjs
      if [[ "$PACKAGE_REVIEW" == 0 ]]; then timeout 60s node studio/updates.mjs; fi
      timeout 60s node studio/layout.mjs
      timeout 90s node studio/profiles.mjs
      timeout 90s node studio/manual.mjs
      timeout 90s node studio/author.mjs
      timeout 90s node studio/workflow.mjs
      timeout 90s node studio/timeline.mjs
      timeout 90s node studio/packs.mjs
      timeout 90s node studio/toolbox.mjs
      timeout 90s node studio/projects.mjs
      timeout 90s node studio/mcp.mjs
      timeout 90s node studio/team.mjs
      timeout 90s node studio/results.mjs
      timeout 90s node studio/custom.mjs
      timeout 90s node studio/services.mjs
      timeout 90s node studio/operators.mjs
      timeout 90s node studio/starters.mjs
      timeout 90s node studio/database.mjs
      timeout 90s node studio/sockets.mjs
      timeout 90s node studio/client.mjs
      timeout 90s node studio/collections.mjs
      timeout 90s node studio/exchange.mjs
      timeout 90s node studio/targets.mjs
      timeout 90s node studio/flows.mjs
      timeout 90s node studio/journeys.mjs
      timeout 90s node studio/jobs.mjs
      timeout 90s node studio/scripts.mjs
      timeout 90s node studio/actions.mjs
      timeout 90s node studio/suites.mjs
      timeout 90s node studio/traces.mjs
      timeout 90s node studio/bench.mjs
      timeout 90s node studio/socketio.mjs
      timeout 60s node studio/peers.mjs
      timeout 75s node studio/mqtt.mjs
      timeout 75s node studio/grpc.mjs
      timeout 75s node studio/documents.mjs
      timeout 90s node studio/reference.mjs
      timeout 90s node studio/sync.mjs
      timeout 90s node studio/git.mjs
      timeout 90s node studio/handoff.mjs
      timeout 90s node studio/mixed.mjs
      timeout 75s node studio/compat.mjs
      timeout 75s node studio/graphql.mjs
      timeout 60s node studio/rtc.mjs
      if [[ ${OBSERVE:-0} == 1 ]]; then timeout 180s node studio/observe.mjs; fi
    '
