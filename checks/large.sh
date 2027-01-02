#!/usr/bin/env bash
# Run after building the release binary. Separate cost from syscall evidence.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tracer=$(command -v strace)
env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$tmp" TMPDIR="$tmp" TRACE="$tracer" \
    unshare --user --map-root-user --net bash -ec '
      ip link set lo up
      [[ $(ip -o link | wc -l) == 1 ]]
      python3 -B -c "import json,shutil,os,hashlib
min_mib=json.load(open(\"checks/qualification.json\"))[\"target\"][\"min_free_mib\"]
assert shutil.disk_usage(os.environ[\"TMPDIR\"]).free >= min_mib << 20
for name in [\"target/release/antigem-mock\",\"checks/qualification.json\"]:
    with open(name, \"rb\") as f:
        print(hashlib.file_digest(f, \"sha256\").hexdigest(),name)"
      echo "Measurement without syscall tracing"
      python3 -Bu checks/large.py target/release/antigem-mock full
      echo "Independent network audit"
      "$TRACE" -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" python3 -Bu checks/large.py target/release/antigem-mock full
      python3 -B checks/network.py "$TMPDIR/trace" --loopback
    '
