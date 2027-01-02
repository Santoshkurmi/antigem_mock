#!/usr/bin/env bash
# Use a fresh, prepared checkout on a supported Linux host.
set -euo pipefail
[[ ! -e target/packages && ! -e target/review ]]
[[ $# == 0 || ( $# == 1 && $1 == --from-offline ) ]]
[[ $(rustc --version) == "$(cat checks/rustc.version)" ]]
compiler=$(dirname "$(rustup which cargo)")
tracer=$(command -v strace)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp"/{home,cache}
mkdir -p target/review target/check-cargo
cache="$PWD/target/check-cargo"
registry="${CARGO_HOME:-$HOME/.cargo}/registry"
[[ ! -e "$cache/config" && ! -e "$cache/config.toml" && ! -e "$cache/credentials" && ! -e "$cache/credentials.toml" ]]
if [[ ! -e "$cache/registry" ]]; then ln -s "$registry" "$cache/registry"; fi
[[ "$cache/registry" -ef "$registry" ]]
env -i PATH="$compiler:/usr/bin:/bin" HOME="$tmp/home" TMPDIR="$tmp" XDG_CACHE_HOME="$tmp/cache" \
    CARGO_HOME="$cache" CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$PWD/target" \
    ANTIGEM_NO_UPDATE=1 FROM_OFFLINE="${1:-}" LC_ALL=C.UTF-8 CHROMIUM="${CHROMIUM:?path to local headless shell}" TRACE="$tracer" \
    unshare --user --map-root-user --net bash -euc '
        ip link set lo up
        [[ $(ip -o link | wc -l) == 1 ]]
        umask 077
        CI=1 npm_config_offline=true pnpm --dir studio run build
        sha256sum --check --quiet release/inputs.sha256
        python3 -B checks/dependencies.py
        if [[ -z $FROM_OFFLINE ]]; then
            args=(--locked --offline -p antigem-mock --release)
            cargo build "${args[@]}" --no-default-features
            cp target/release/antigem-mock target/release/antigem-mock-minimal
            ANTIGEM_OFFICIAL_BUILD=1 cargo build "${args[@]}" --features distribution
        fi
        cp target/release/antigem-mock-minimal target/review/minimal
        cp target/release/antigem-mock target/review/studio
        python3 -B release/package.py target/packages
        python3 -B release/package.py "$TMPDIR/repeat"
        diff -qr target/packages "$TMPDIR/repeat"
        (cd target/packages && sha256sum --check SHA256SUMS)
        source checks/browser.sh
        "$TRACE" --seccomp-bpf -f -qq -s 0 -e trace=network -o "$TMPDIR/trace" \
            timeout 180s python3 -Bu checks/packages.py target/packages
        python3 -B checks/network.py "$TMPDIR/trace" --loopback
        cmp target/review/minimal target/release/antigem-mock-minimal
        cmp target/review/studio target/release/antigem-mock
        echo "M67: matching archives, exact packaged executables, embedded examples, SDK and browser on $(uname -m)"
    '
