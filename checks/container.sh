#!/usr/bin/env bash
# Disposable Linux x86-64 runner only. Neither the image nor test data leave it.
set -euo pipefail
[[ $(uname -m) == x86_64 && $(id -u) != 0 && $# == 0 ]]
umask 077
tmp=$(mktemp -d)
cid=
image=
cleanup() {
    if [[ -n "$cid" ]]; then docker rm -f "$cid" >/dev/null; fi
    if [[ -n "$image" ]]; then docker image rm "$image" >/dev/null; fi
    rm -rf -- "$tmp"
}
trap cleanup EXIT
app="$tmp/build/rootfs/app"
mkdir -p "$app" "$tmp/build/rootfs/data" "$tmp/home"
(cd target/packages && sha256sum --check SHA256SUMS)
tar --extract --file target/packages/*-studio.tar --no-same-owner -C "$app"
(cd "$app" && sha256sum --check --quiet SHA256SUMS)
cmp "$app/bin/antigem-mock" target/review/studio
# Only the verified build is used here. Refuse an unknown or missing dependency.
ldd "$app/bin/antigem-mock" > "$tmp/libs"
! grep -q 'not found' "$tmp/libs" || exit 1
mapfile -t libs < <(awk '/=> \// {print $3} /^[[:space:]]*\// {print $1}' "$tmp/libs" | sort)
[[ ${#libs[@]} == 5 ]]
for f in "${libs[@]}"; do
    [[ "$f" == /lib/x86_64-linux-gnu/* || "$f" == /lib64/ld-linux-x86-64.so.2 ]]
    case "${f##*/}" in libc.so.6|libm.so.6|libsqlite3.so.0|libgcc_s.so.1|ld-linux-x86-64.so.2) ;; *) exit 2;; esac
    install -Dm755 "$f" "$tmp/build/rootfs$f"
done
for pkg in libc6 libgcc-s1 libsqlite3-0; do
    install -Dm644 "/usr/share/doc/$pkg/copyright" "$app/system/$pkg.txt"
done
dpkg-query -W libc6 libgcc-s1 libsqlite3-0 > "$app/system/versions.tsv"
(cd "$tmp/build/rootfs" && sha256sum "${libs[@]#/}" > app/system/libraries.sha256)
chmod -R a+rX "$tmp/build/rootfs"
cp release/Dockerfile "$tmp/build/"
docker build --network none --pull=false --iidfile "$tmp/id" "$tmp/build"
image=$(cat "$tmp/id")
settings=(--network none --read-only --cap-drop ALL --security-opt no-new-privileges --pids-limit 64 --memory 192m
          --tmpfs /data:rw,noexec,nosuid,nodev,size=16777216,uid=65532,gid=65532,mode=0700)
docker run --rm "${settings[@]}" "$image" replay /app/fixtures/turn.json > "$tmp/replay"
cmp fixtures/expected.jsonl "$tmp/replay"
cid=$(docker run -d "${settings[@]}" "$image")
for i in {1..100}; do
    docker logs "$cid" > "$tmp/ready"
    if [[ -s "$tmp/ready" ]]; then break; fi
    sleep .1
done
[[ -s "$tmp/ready" ]]
[[ $(docker inspect -f '{{.Config.User}} {{.HostConfig.NetworkMode}} {{.HostConfig.ReadonlyRootfs}} {{.State.Running}}' "$cid") == '65532:65532 none true true' ]]
pid=$(docker inspect -f '{{.State.Pid}}' "$cid")
[[ "$pid" =~ ^[1-9][0-9]+$ ]]
# docker cp cannot see this live tmpfs. Use the running container's mount
# view, with a fixed path, before dropping into the network namespace.
handoff="/proc/$pid/root/data/access.json"
[[ $(sudo /usr/bin/stat -c '%u:%g:%a:%h:%F' "$handoff") == '65532:65532:600:1:regular file' ]]
sudo /usr/bin/cat "$handoff" > "$tmp/access.json"
[[ $(stat -c %a "$tmp/access.json") == 600 ]]
echo "M48: private container handoff present with expected owner and permissions"
python3 - "$tmp" <<'PY'
import json,sys
from pathlib import Path
root=Path(sys.argv[1])
ready=json.loads((root/"ready").read_text())
assert ready["ready"] and ready["credentials"]=="/data/access.json"
(root/"request").write_text(json.dumps(ready|{"credentials":str(root/"access.json")}))
PY
# Enter only this container's private network. Drop privilege before launching
# any SDK or browser code. No published ports, mounted checkout or shared home.
export TMPDIR="$tmp"
source checks/browser.sh
sudo nsenter --target "$pid" --net -- /usr/bin/setpriv --reuid="$(id -u)" --regid="$(id -g)" --clear-groups --no-new-privs \
    /usr/bin/env -i PATH="$(dirname "$(command -v node)"):/usr/bin:/bin" HOME="$tmp/home" TMPDIR="$tmp" \
    CHROMIUM="$CHROMIUM" BROWSER_ENGINE="$BROWSER_ENGINE" /bin/bash -ec '
        [[ $(id -u) != 0 && $(ip -o link | wc -l) == 1 ]]
        ip link show lo >/dev/null
        timeout 60s node checks/sdk-client/package.mjs
    ' < "$tmp/request"
docker stop --time 5 "$cid" >/dev/null
[[ $(docker inspect -f '{{.State.ExitCode}}' "$cid") == 0 ]]
echo "M48: non-root container replay, writable private tmpfs, read-only root, loopback SDK and browser, SIGTERM passed"
