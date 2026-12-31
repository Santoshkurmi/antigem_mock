#!/usr/bin/env bash
# Only called in the disposable user, mount and network namespaces.
set -euo pipefail
[[ -n "${TMPDIR:-}" && -x "$1" ]]
volume=$(mktemp -d "$TMPDIR/boundary.XXXXXX")
mount -t tmpfs -o size=128k,mode=700,nosuid,nodev,noexec tmpfs "$volume"
trap 'umount "$volume" && rmdir "$volume"' EXIT
python3 -B checks/service_full_disk.py "$1" "$volume"
python3 -B checks/boundaries.py "$1" "$volume"
