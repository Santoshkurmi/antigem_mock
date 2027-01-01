#!/usr/bin/env bash
# Disposable Actions host only. Keep distribution-specific tools out of the application.
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${GITHUB_ACTIONS:-} == true ]]
base="$RUNNER_TEMP/pinned-worker"
root="$base/root"
case "$1" in
    prepare)
        mkdir -p "$base/pkg" "$root"/{dev,proc,sys,tmp,run,etc,work}
        list="$PWD/checks/ci/worker-pkgs.sha256"
        (
            cd "$base/pkg"
            xargs -r -n2 -P6 bash -ec '
                [[ $2 =~ ^[a-z]/[a-z0-9+-]+/[a-zA-Z0-9._:+-]+\.pkg\.tar\.zst$ ]]
                curl -fsSL --retry 3 --max-time 180 --proto "=https" --create-dirs \
                    "https://archive.archlinux.org/packages/$2" -o "$2"
            ' bash < "$list"
            sha256sum -c "$list"
            while read -r digest file; do
                tar --no-same-owner --no-same-permissions -xf "$file" -C "$root" usr
            done < "$list"
        )
        ln -s usr/bin "$root/bin"
        ln -s usr/lib "$root/lib"
        ln -s usr/lib "$root/lib64"
        chmod 1777 "$root/tmp"
        # Strip any elevated file bits. No package hooks are executed.
        find "$root/usr" -type f -exec chmod u-s,g-s,go-w {} +
        sha256sum "$root"/usr/bin/{bwrap,cat,sha256sum,bash,node,python3.14}
        sudo chown -hR root:root "$root/usr"
        ;;
    verify)
        mkdir "$root/work/checks"
        cp checks/*.py checks/service_commands.sh "$root/work/checks/"
        cp -r fixtures examples "$root/work/"
        cp "$2" "$root/work/antigem-mock"
        # Run the same checks on the exact release binary, as a non-root user
        # with a fresh filesystem view, private devices and loopback only.
        cmp "$2" "$root/work/antigem-mock"
        sudo systemd-run --quiet --wait --pipe --collect --uid="$(id -u)" --gid="$(id -g)" \
            -p "RootDirectory=$root" -p WorkingDirectory=/work -p MountAPIVFS=yes \
            -p PrivateNetwork=yes -p PrivateDevices=yes -p NoNewPrivileges=yes \
            -p RuntimeMaxSec=150 /usr/bin/bash checks/service_commands.sh ./antigem-mock enabled
        ;;
    *) exit 2 ;;
esac
