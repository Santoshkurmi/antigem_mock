#!/bin/sh
# Install one release into a user-owned directory. Safe to pipe to POSIX sh.
(
set -eu
umask 077
repo=https://github.com/Santoshkurmi/antigem_mock
fail() { printf 'AntiGem installer: %s\n' "$*" >&2; exit 1; }
command -v curl >/dev/null 2>&1 || fail 'Install curl first.'
platform=$(uname -s)
cpu=$(uname -m)
case "$cpu" in
    x86_64|amd64|AMD64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) fail "Unsupported processor $cpu. Use a 64-bit build." ;;
esac
name=antigem-mock
dir=${HOME:?Set HOME first}/.local/bin
case "$platform" in
    Linux)
        if [ -n "${ANDROID_ROOT:-}" ] || [ -n "${TERMUX_VERSION:-}" ] || [ "$(uname -o 2>/dev/null || :)" = Android ]; then
            [ "$arch" = aarch64 ] || fail 'Android needs an ARM64 device.'
            target=aarch64-linux-android
            if [ -n "${PREFIX:-}" ]; then dir=$PREFIX/bin; fi
        else
            target=$arch-unknown-linux-gnu
        fi ;;
    Darwin) target=$arch-apple-darwin ;;
    MINGW*|MSYS*|CYGWIN*)
        [ "$arch" = x86_64 ] || fail 'Windows needs an x64 build.'
        target=x86_64-pc-windows-msvc.exe
        name=antigem-mock.exe ;;
    *) fail "Unsupported system $platform." ;;
esac

dir=${ANTIGEM_INSTALL_DIR:-$dir}
case "$dir" in /*) ;; *) fail 'ANTIGEM_INSTALL_DIR must be an absolute directory.' ;; esac
dest=$dir/$name
asset=antigem-mock-$target
version=${ANTIGEM_VERSION:-latest}
case "$version" in
    latest) url=$repo/releases/latest/download ;;
    *)
        printf '%s\n' "$version" | LC_ALL=C awk 'NR!=1 || !/^v[0-9]+\.[0-9]+\.[0-9]+$/ {exit 1}' || fail 'Use a version like v0.1.1.'
        url=$repo/releases/download/$version ;;
esac
if command -v sha256sum >/dev/null 2>&1; then
    checksum() { sha256sum < "$1"; }
elif command -v shasum >/dev/null 2>&1; then
    checksum() { shasum -a 256 < "$1"; }
else
    fail 'Install sha256sum or shasum to verify the download.'
fi
download() {
    curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --connect-timeout 15 --max-time 300 --retry 3 --output "$2" "$url/$1"
}
mkdir -p "$dir"
[ ! -L "$dest" ] && [ ! -d "$dest" ] || fail "Choose another install directory. $dest is a link or directory."
work=$(mktemp -d "$dir/.antigem-install.XXXXXXXX") || fail "Cannot write to $dir."
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
printf 'Downloading AntiGem for %s…\n' "$target"
download SHA256SUMS "$work/checksums" || fail "Could not download checksums. See $repo/releases"
expected=$(awk -v name="$asset" 'NF==2 && $2==name {count++; hash=$1} END {if(count!=1 || length(hash)!=64 || hash~/[^0-9a-f]/) exit 1; print hash}' "$work/checksums") || fail 'Missing or invalid checksum for this platform.'
download "$asset" "$work/$name" || fail "Could not download $asset."
actual=$(checksum "$work/$name") || fail 'Could not check the download.'
[ "${actual%% *}" = "$expected" ] || fail 'SHA-256 mismatch. Your current installation is unchanged.'
chmod 755 "$work/$name"
mv -f "$work/$name" "$dest"
printf 'Installed %s (SHA-256 verified).\n' "$dest"
case ":${PATH:-}:" in
    *:"$dir":*) printf 'Start Studio with   antigem-mock ui\n' ;;
    *) printf 'Start Studio with   "%s" ui\nAdd %s to PATH to use antigem-mock anywhere.\n' "$dest" "$dir" ;;
esac
)
