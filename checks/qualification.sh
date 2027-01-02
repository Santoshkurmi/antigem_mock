#!/usr/bin/env bash
# Two independent passes. The trace goes on disk, the private journals use TMPDIR.
set -euo pipefail
case "$1" in days|wall) job=$1;; *) exit 2;; esac
case "${2:-full}" in rehearsal|full) size=${2:-full};; *) exit 2;; esac
[[ $# -le 2 && -x target/release/antigem-mock ]]
tmp=$(mktemp -d)
audit=$(mktemp -d "$PWD/target/qualification.XXXXXXXX")
trap 'rm -rf -- "$tmp" "$audit"' EXIT
for pass in measurement network; do
    mkdir "$tmp/$pass"
    env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$tmp/$pass" TMPDIR="$tmp/$pass" TRACE="$(command -v strace)" \
        AUDIT="$audit" unshare --user --map-root-user --net bash -ec '
          ip link set lo up
          [[ $(ip -o link | wc -l) == 1 ]]
          python3 -B -c "import shutil,os,json
p=json.load(open(\"checks/qualification.json\"))
assert shutil.disk_usage(os.environ[\"AUDIT\"]).free >= p[\"trace_free_mib\"] << 20"
          run=(python3 -Bu "checks/$1.py" target/release/antigem-mock "$2" "$3")
          if [[ $2 == measurement ]]; then
              timeout -k 10 7800 "${run[@]}"
          else
              trace() {
                  "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$AUDIT/syscalls" "$@"
              }
              trace python3 -B -c "import socket
with socket.socket() as s:
    assert s.connect_ex((\"192.0.2.1\", 9)) != 0"
              grep -q "192.0.2.1" "$AUDIT/syscalls"
              if python3 -B checks/network.py "$AUDIT/syscalls" >/dev/null 2>&1; then exit 1; fi
              trace timeout -k 10 7800 "${run[@]}"
              python3 -B checks/network.py "$AUDIT/syscalls" --loopback
          fi
          [[ -z $(find "$TMPDIR" -mindepth 1 -print -quit) ]]
        ' bash "$job" "$pass" "$size" | tee "$audit/$pass"
done
python3 -B checks/compare_long.py "$job" "$size" "$audit"
