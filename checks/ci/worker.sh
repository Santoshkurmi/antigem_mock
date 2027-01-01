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
                valid() { [[ -f $2 ]] && printf "%s  %s\n" "$1" "$2" | sha256sum --status -c -; }
                if valid "$1" "$2"; then exit 0; fi
                name=${2#*/}; name=${name%%/*}
                case "$name" in
                    ada|bubblewrap|c-ares|libunwind|libuv|nodejs|simdjson|strace) repo=extra ;;
                    *) repo=core ;;
                esac
                for location in "packages/$2" "repos/2026/09/02/$repo/os/x86_64/${2##*/}"; do
                    rm -f -- "$2.partial"
                    for retry in 1 2; do
                        if curl -fsSL --connect-timeout 10 --max-time 110 --speed-limit 1024 --speed-time 25 \
                            --proto "=https" --create-dirs --continue-at - \
                            "https://archive.archlinux.org/$location" -o "$2.partial"; then
                            if valid "$1" "$2.partial"; then mv -- "$2.partial" "$2"; exit 0; fi
                            rm -f -- "$2.partial"
                        fi
                    done
                done
                echo "Could not verify $name" >&2
                exit 1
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
