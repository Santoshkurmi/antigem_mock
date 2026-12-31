#!/usr/bin/env bash
# Run from the repository root on Linux. The two shards share no live runs.
set -euo pipefail
exe=$(realpath "${1:-target/release/antigem-mock}")
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
mkdir "$dir/home" "$dir/projects"
env -i PATH=/usr/bin:/bin ANTIGEM_NO_UPDATE=1 HOME="$dir/home" TMPDIR="$dir" \
    unshare --user --map-root-user --net bash -eu -c '
        ip link set lo up
        exe=$1
        ready="$TMPDIR/instance.json"
        "$exe" services "$TMPDIR/projects" exec - <<EOF >/dev/null
{"action":"project_create","slot":"ci","project":$("$exe" example service-flow.json)}
EOF
        "$exe" serve --services --service-storage memory --service-root "$TMPDIR/projects" --service-project ci --ready "$ready" >"$TMPDIR/service" &
        pid=$!
        trap "kill $pid 2>/dev/null || true" EXIT
        for i in {1..200}; do [[ ! -s "$ready" ]] || break; sleep .02; done
        "$exe" example service-suite.json >"$TMPDIR/suite.json"
        "$exe" suite "$ready" "$TMPDIR/suite.json" --expected 1 --shard 1/2 --format junit >"$TMPDIR/first.xml"
        "$exe" suite "$ready" "$TMPDIR/suite.json" --expected 1 --shard 2/2 --format junit >"$TMPDIR/second.xml"
        "$exe" suite "$ready" "$TMPDIR/suite.json" --only wrong-0
        "$exe" api "$ready" POST /control/v1/shutdown "{}" >/dev/null
        wait "$pid"
        trap - EXIT
    ' bash "$exe"
python3 -B - "$dir" <<'PY'
import sys
from pathlib import Path
from xml.etree import ElementTree
cases=[]
for name in ["first","second"]:
    report=ElementTree.parse(Path(sys.argv[1],name+".xml"))
    assert report.getroot().get("errors")=="0" and report.getroot().get("failures")=="0"
    cases.extend(row.get("name") for row in report.findall("testcase"))
assert sorted(cases)==["purchase-0","stock-0","stock-1","wrong-0"]
print("M56: clean offline CI shards and isolated negative control passed")
PY
