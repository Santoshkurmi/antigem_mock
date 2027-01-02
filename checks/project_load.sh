#!/usr/bin/env bash
# One frozen schedule and four fresh process groups, including the smaller server.
set -euo pipefail
umask 077
full=$(realpath "${1:-target/release/antigem-mock}")
server=$(realpath "${2:-target/release/antigem-mock-server}")
[[ -x "$full" && -x "$server" && "$full" != "$server" ]]
tmp=$(mktemp -d "$PWD/target/project-qualification.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
for profile in full server; do
    exe=$full
    if [[ $profile == server ]]; then exe=$server; fi
    for pass in baseline observed; do
        folder="$tmp/$profile-$pass"
        mkdir "$folder"
        env -i ANTIGEM_CI_CPU="${ANTIGEM_CI_CPU:-}" PATH=/usr/bin:/bin HOME="$folder" TMPDIR="$folder" \
            TRACE="$(command -v strace)" ANTIGEM_NO_UPDATE=1 unshare --user --map-root-user --net bash -euc '
            ip link set lo up
            [[ $(ip -o link | wc -l) == 1 ]]
            run=(timeout -k 5 135 python3 -Bu checks/project_load.py "$1" "$2" "$3" "$4.json")
            if [[ $2 == observed ]]; then
                trace() {
                    "$TRACE" --seccomp-bpf -qq -f -s 0 -e trace=network -o "$TMPDIR/trace" "$@"
                }
                trace python3 -B -c "import socket
with socket.socket() as s: assert s.connect_ex((\"192.0.2.1\",9))!=0"
                grep -q 192.0.2.1 "$TMPDIR/trace"
                if python3 -B checks/network.py "$TMPDIR/trace" --loopback >/dev/null 2>&1; then exit 1; fi
                trace "${run[@]}"
                python3 -B checks/network.py "$TMPDIR/trace" --loopback
                rm "$TMPDIR/trace"
            else
                "${run[@]}"
            fi
            [[ -z $(find "$TMPDIR" -mindepth 1 -print -quit) ]]
        ' bash "$exe" "$pass" "$profile" "$folder"
    done
done
python3 -B checks/project_load.py "$full" compare "$tmp" "$server"
