#!/usr/bin/env bash
# Run from the workspace root. A fresh network namespace is mandatory on this host.
set -euo pipefail
if [[ ${1:-} != --inside ]]; then
    root=$(pwd -P)
    [[ -f checks/rustc.version && -f Cargo.lock ]]
    [[ $(rustc --version) == "$(cat checks/rustc.version)" ]]
    compiler=$(dirname "$(rustup which cargo)")
    tracer=$(command -v strace)
    tmp=$(mktemp -d)
    trap 'rm -rf -- "$tmp"' EXIT
    mkdir -p "$tmp"/{home,cargo,work,cache,vault,out}
    # Give Cargo a stable registry path for incremental builds without loading
    # the developer's Cargo config or credentials. Only the package cache is shared.
    registry="${CARGO_HOME:-$HOME/.cargo}/registry"
    case ${1:-} in
        --clean) target="$tmp/target" ;;
        ''|--ci-linux) target="$root/target" ;;
        *) exit 2 ;;
    esac
    cache="$target/check-cargo"
    mkdir -p "$cache"
    [[ ! -e "$cache/config" && ! -e "$cache/config.toml" && ! -e "$cache/credentials" && ! -e "$cache/credentials.toml" ]]
    if [[ ! -e "$cache/registry" ]]; then ln -s "$registry" "$cache/registry"; fi
    [[ "$cache/registry" -ef "$registry" ]]
    env -i PATH="$compiler:/usr/bin:/bin" HOME="$tmp/home" LC_ALL=C.UTF-8 \
        CARGO_HOME="$cache" CARGO_TARGET_DIR="$target" CARGO_NET_OFFLINE=true \
        TMPDIR="$tmp" XDG_CACHE_HOME="$tmp/cache" XDG_CONFIG_HOME="$tmp/home/config" \
        ANTIGEM_NO_UPDATE=1 TRACE="$tracer" unshare --user --map-root-user --net bash checks/offline.sh --inside
    env -i PATH=/usr/bin:/bin HOME="$tmp/home" TMPDIR="$tmp" ANTIGEM_NO_UPDATE=1 \
        unshare --user --map-root-user --net bash -ec 'ip link set lo up; timeout 30s python3 -B checks/lan.py "$1" "$2"' \
        bash "$target/release/antigem-mock" "$(readlink /proc/self/ns/net)"
    # This gate needs the real host's view of root-owned runtime files. The
    # launcher creates separate, independently observed namespaces itself.
    bash checks/workspace.sh "$target/preview-worker"
    if [[ ${1:-} == --ci-linux ]]; then
        bash checks/ci/worker.sh verify "$target/release/antigem-mock"
    else
        bash checks/service_commands.sh "$target/release/antigem-mock"
    fi
    bash checks/service_suite_ci.sh "$target/release/antigem-mock"
    exit
fi
ip link set lo up
[[ $(ip -o link | wc -l) == 1 ]]
export RUST_BACKTRACE=0
cargo fmt --all --check
CI=1 npm_config_offline=true pnpm --dir studio run build
python3 -B checks/review.py
python3 -B checks/channel.py
python3 -B checks/installer.py
python3 -B checks/dependencies.py
python3 -B checks/test_measure.py
if CARGO_HOME="$TMPDIR/empty" cargo metadata --format-version 1 --offline --locked > /dev/null 2>"$TMPDIR/missing"; then
    echo "Missing dependency accepted" >&2
    exit 1
fi
grep -Eq 'no matching package|failed to download' "$TMPDIR/missing"
# The observer must detect an attempted connection even though there is no outside route.
trace_network() {
    "$TRACE" -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" "$@"
}
trace_network python3 -B -c 'import socket
with socket.socket() as s:
    assert s.connect_ex(("192.0.2.1", 9)) != 0'
grep -q '192.0.2.1' "$TMPDIR/trace"
check_network() {
    python3 -B checks/network.py "$TMPDIR/trace"
}
if check_network >/dev/null 2>&1; then echo "Observer missed control" >&2; exit 1; fi
# Retain a server without optional runtimes for the cross-profile workload.
cargo build --offline --locked --release --no-default-features --features server --bin antigem-mock
cp "$CARGO_TARGET_DIR/release/antigem-mock" "$CARGO_TARGET_DIR/release/antigem-mock-server"
for mode in --no-default-features --all-features; do
    args=(--workspace --offline --locked "$mode")
    cargo clippy "${args[@]}" --all-targets -- -D warnings
    cargo build "${args[@]}" --release
    cargo build "${args[@]}" --release
    trace_network cargo test "${args[@]}"
    check_network
    exe="$CARGO_TARGET_DIR/release/antigem-mock"
    trace_network python3 -B checks/cli.py "$exe" "$mode"
    check_network
    if [[ $mode == --no-default-features ]]; then
        cp "$exe" "$CARGO_TARGET_DIR/release/antigem-mock-minimal"
    else
        # Keep the extra workspace worker for its own checks. Exercise the
        # portable binary with the real release feature set in every suite below.
        trace_network timeout 90s python3 -B checks/service_audit.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        cp "$exe" "$CARGO_TARGET_DIR/preview-worker"
        ANTIGEM_OFFICIAL_BUILD=1 cargo build --locked --offline --release -p antigem-mock --features distribution
        # Audit the published executable. Preserve the local build for comparison.
        mv "$exe" "$CARGO_TARGET_DIR/locally-built"
        install -m 755 "$CARGO_TARGET_DIR/published" "$exe"
        cmp "$CARGO_TARGET_DIR/published" "$exe"
        trace_network python3 -B checks/cli.py "$exe" distribution
        check_network
        "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" timeout 90s python3 -Bu checks/load.py "$exe" --smoke
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" timeout 90s python3 -B checks/reduce.py "$exe" examples/history-failure.json > "$TMPDIR/reduced"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        echo "M45A: 32-turn stale reply reduced to a verified three-turn failure"
        trace_network timeout 90s unshare --mount --propagation private bash checks/boundaries.sh "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s env ANTIGEM_NO_UPDATE=1 python3 -B checks/distribution.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/server.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" timeout 180s python3 -B checks/journey.py "$exe"
        check_network
        trace_network timeout 60s python3 -B checks/agents.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/team.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/mcp.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/services.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_files.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_http.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_identities.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_uploads.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_contracts.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_behavior.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_data.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_audit.py "$exe" --distribution
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 75s python3 -B checks/service_starters.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_inventory.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_operators.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_recovery.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_sockets.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_client.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_collections.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_exchange.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_targets.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_flows.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_journeys.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_jobs.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_scripts.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_actions.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_suites.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_traces.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_bench.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        node checks/reference-client/audit.mjs
        trace_network timeout 180s python3 -B checks/service_sync.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 120s python3 -B checks/service_git.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 120s python3 -B checks/service_handoff.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 120s python3 -B checks/service_reference.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_mixed.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_compat.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_documents.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_grpc.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_graphql.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/service_mqtt.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_peers.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/peer_capacity.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/service_io.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        node checks/io-client/audit.mjs
        trace_network timeout 60s node checks/io-client/peer.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        node checks/mcp-client/audit.mjs
        trace_network timeout 90s node checks/mcp-client/starters.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s node checks/mcp-client/iteration.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s node checks/mcp-client/share.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s node checks/mcp-client/services.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s node checks/mcp-client/test.mjs "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/projects.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        "$TRACE" -qq -f -e trace=%file -s 512 -o "$TMPDIR/project-paths" python3 -B checks/projects.py "$exe" --paths
        grep -q observer-control-m29 "$TMPDIR/project-paths"
        if grep -q virtual-marker-m29 "$TMPDIR/project-paths"; then echo "Virtual path reached host" >&2; exit 1; fi
        echo "M29: file observer control detected and zero virtual marker file calls"
        trace_network python3 -B checks/toolbox.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/packs.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/streams.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/graph.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/editor.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/manual.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/inference.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/custom.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/duplex.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 90s python3 -B checks/media.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/retrieval.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network timeout 60s python3 -B checks/local.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        "$TRACE" -qq -f -e trace=%file -s 512 -o "$TMPDIR/local-files" python3 -B checks/local.py "$exe" --paths
        grep -q observer-control-m38 "$TMPDIR/local-files"
        if grep -Ei 'weight-marker-m38|/\.ollama(/|")|/\.lmstudio(/|")|/\.cache/huggingface|\.(gguf|safetensors)"' "$TMPDIR/local-files" >/dev/null; then
            echo "Unexpected local model file access" >&2
            exit 1
        fi
        echo "M38: file observer saw its control and zero weight or daemon paths"
        trace_network python3 -B checks/cloud.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/presets.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/profiles.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/live.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/accounts.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/faults.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/conversations.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/timeline.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/probability.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/sessions.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/large.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/templates.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/matching.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/structured.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/tools.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/reasoning.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/timing.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/gemini.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/messages.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/responses.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/chat.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/rules.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/inspect_requests.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        trace_network python3 -B checks/discovery.py "$exe"
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
    fi
    "$TRACE" --seccomp-bpf -qq -f -e trace=network -s 0 -o "$TMPDIR/trace" timeout 90s python3 -B checks/runner.py "$exe" "$mode"
    if [[ $mode == --all-features ]]; then
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
    else
        check_network
    fi
    trace_network python3 -B checks/assertions.py "$exe"
    check_network
    python3 -B checks/baseline.py "$exe" "$mode"
done
