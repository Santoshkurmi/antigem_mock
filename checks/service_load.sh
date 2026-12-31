#!/usr/bin/env bash
# Two separate fresh homes and loopback networks. There is no URL argument.
set -euo pipefail
exe=$(realpath "${1:-target/release/antigem-mock}")
mkdir -p target
tmp=$(mktemp -d "$PWD/target/service-benchmark.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
for pass in baseline observed; do
    mkdir "$tmp/$pass"
    env -i PATH=/usr/bin:/bin HOME="$tmp/$pass" TMPDIR="$tmp/$pass" TRACE="$(command -v strace)" \
        ANTIGEM_NO_UPDATE=1 unshare --user --map-root-user --net bash -eu -c '
        ip link set lo up
        [[ $(ip -o link|wc -l) == 1 ]]
        run=(timeout -k 5 175 python3 -Bu checks/service_load.py "$1" "$2")
        if [[ "$2" == baseline ]];then
            "${run[@]}"
        else
            trace() {
                "$TRACE" --seccomp-bpf -qq -f -s 0 -e trace=network -o "$TMPDIR/trace" "$@"
            }
            trace python3 -B -c "import socket
with socket.socket() as s: assert s.connect_ex((\"192.0.2.1\",9))!=0"
            grep -q 192.0.2.1 "$TMPDIR/trace"
            if python3 -B checks/network.py "$TMPDIR/trace" >/dev/null 2>&1; then exit 1;fi
            trace "${run[@]}"
            python3 -B checks/network.py "$TMPDIR/trace" --loopback
            rm "$TMPDIR/trace"
        fi
        [[ -z $(find "$TMPDIR" -mindepth 1 -print -quit) ]]
    ' bash "$exe" "$pass" |tee "$tmp/$pass.log"
done
python3 -B checks/service_load.py "$exe" compare "$tmp"
