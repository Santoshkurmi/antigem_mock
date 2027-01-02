#!/usr/bin/env bash
# Run after checks/offline.sh. Only a pair of locally built independent children can be used.
set -euo pipefail
[[ $# == 0 && -x target/release/antigem-mock-minimal && -x target/release/antigem-mock ]]
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$tmp" TMPDIR="$tmp" TRACE="$(command -v strace)" \
    CHROMIUM="${CHROMIUM:?path to headless browser}" \
    unshare --user --map-root-user --net bash -ec '
      ip link set lo up
      [[ $(ip -o link | wc -l) == 1 ]]
      run=(python3 -Bu checks/load.py target/release/antigem-mock)
      trace() {
          "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" "$@"
      }
      trace python3 -B -c "import socket
with socket.socket() as s:
    assert s.connect_ex((\"192.0.2.1\", 9)) != 0"
      grep -q "192.0.2.1" "$TMPDIR/trace"
      if python3 -B checks/network.py "$TMPDIR/trace" >/dev/null 2>&1; then exit 1; fi
      # A real stop switch against an independent run. Require graceful interruption.
      "${run[@]}" --smoke >"$TMPDIR/stop" &
      pid=$!
      for i in {1..200}; do
          if grep -q "\"id\":\"burst\"" "$TMPDIR/stop"; then break; fi
          sleep .05
      done
      grep -q "\"id\":\"burst\"" "$TMPDIR/stop"
      kill -TERM "$pid"
      status=0
      wait "$pid" || status=$?
      [[ $status == 130 ]]
      grep -q "\"status\":\"interrupted\"" "$TMPDIR/stop"
      [[ -z $(find "$TMPDIR" -mindepth 1 ! -name trace ! -name stop -print -quit) ]]
      source checks/browser.sh
      timeout -k 10 600 "${run[@]}" --measure
      trace timeout -k 10 600 "${run[@]}" --audit
      python3 -B checks/network.py "$TMPDIR/trace" --loopback
    '
