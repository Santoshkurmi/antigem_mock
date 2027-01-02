# Offline review packages

[Operator guide](../release/PACKAGE.md) · [Target policy](../release/manifest.json) · [Approved files](../release/inputs.sha256) · [Client coverage](clients.md)

For current single-file downloads, Android, checksums and automatic maintenance, see [Portable releases and updates](updates.md). This page describes the separate Linux review archive format.

Use [the current review](portable-review.md) for the portable builds. The historical measurements below describe 0.1.0. The [target decision](../DECISIONS.md#m00-design-freeze) starts with Linux x86-64. Build and test in disposable environments with synthetic data. Keep signing, uploads, updates and distribution credentials out of these jobs. The review archive includes a guide to verification, first run, ephemeral ports, test credentials, health, data recovery and uninstall.

| Profile | What to run | Scope |
| --- | --- | --- |
| Minimal | `bin/antigem-mock replay fixtures/turn.json` | JSON CLI, no YAML parser, listener or UI |
| Studio | `bin/antigem-mock serve --scenario examples/preview.yaml` | Distribution features including Studio, local network adapters, management tools, updates and bundled SQLite. Inspect the feature list in PACKAGE.json before using optional routes. |

Both contain the replay schema, known output, example conversation and project, help text, inventory, licenses and per-file checksums. Studio embeds the SolidJS interface in the executable. Its manifest lists the hashes of all frontend files, including the lazy modules. Neither profile includes the real workspace worker or inference companion. Never use a local mock credential with an external service.

## Build from reviewed inputs

Use a fresh checkout and an ordinary account with an empty target directory. Follow the [offline setup](replay.md#reproduce-the-linux-gate) and [frontend setup](preview.md#start). Prepare the [SDK client](clients.md), Node 24.24.0, pnpm 11.3.0, Python 3.14.10, a C compiler, libseccomp and SQLite development headers. Use the headless shell selected by the locked Playwright package. Ensure the pinned tools are on the isolated PATH. The verification runner adds its dedicated tools directory ahead of /usr/bin and /bin in the wrappers. The registry contains locked sources only. No provider account or release key is needed.

After dependency preparation, run these checks at the repository root. The cumulative x86-64 source check builds the full optional profile for the workspace tests. Package preparation subsequently selects the two review profiles and leaves their verified binaries in target/release for [further checks](qualification.md).

```sh
export CHROMIUM=/absolute/path/to/chrome-headless-shell
bash checks/offline.sh
bash checks/packages.sh --from-offline
(cd target/packages && sha256sum --check SHA256SUMS)
sha256sum target/review/minimal target/review/studio release/inputs.sha256
PACKAGE_REVIEW=1 OBSERVE=1 bash checks/studio.sh
```

Keep the full source build as target/preview-worker outside both packages. The Studio project regression requires the packaged executable to reject a downloaded workspace job. Only the separate source build previews that same job and must report zero effects.

The [package check](../checks/packages.sh) enters an empty home with offline Cargo and loopback as the only interface. It audits the frontend, verifies the input digests and compares the locked dependency graph with the [Rust inventory](../release/dependencies.tsv). The [assembler](../release/package.py) checks target, compiler, version, worker refusal and profile. It creates sorted, fixed-mode USTAR files with zero owner, group and modification time. It publishes the local directory only when both archives and their index are complete. A second assembly from the same inputs must be identical. Different compilers, linkers, system libraries, checkout paths or build inputs can change the executable. A digest alone provides no publisher authentication.

The Rust ledger includes build-only, optional and other-target packages. NOTICES.txt preserves license, notice and copyright files from the locked package roots. The six dual-licensed crates without a root license file use the Apache 2.0 text from the locked serde archive. UI-NOTICES.txt covers SolidJS, csstype, seroval and seroval-plugins. Retain the full lock and audit results. Review notice completeness and system library obligations separately before any redistribution.

## Test and recover

The [clean extraction check](../checks/packages.py) verifies an independent path list, tar headers, file hashes, executable identity, help, schemas and all served asset bytes. It also interrupts assembly between profiles, rejects occupied output paths and checks for partial output. It refuses a truncated copy and a deliberately false digest before extraction. It compares a JSON project and its patch across profiles, rejects unknown schema versions, reviews an older recording and repeats a two-session database migration from the preserved v1 backup. It checks an actual Chat completion, Chromium unlock and lock, owner shutdown and credential cleanup. Minimal is also tested for refusal of Studio-only operations. The [network observer](../checks/network.py) must see local traffic and reject an unexpected peer.

Keep the previous installation and data together until recovery succeeds. A failed upgrade invalidates the incoming package. Preserve the original, compare the backup checksums, restore a separate copy and run the known replay before switching any client. For a stopped database follow [session recovery](sessions.md#optional-recovery-file). A v2 database cannot be used to test a v1 reader. The downgrade exercise uses the preserved v1 schema and rechecks the data after remigration. No older published binary is assumed.

## Historical 0.1.0 container

For the original 0.1.0 checkout only, on a disposable x86-64 Linux host with Docker and local administrator access, run `bash checks/container.sh` after the package checks. Never grant a network service control of Docker. The [test](../checks/container.sh) builds the [scratch image](../release/Dockerfile) from the verified Studio tar, the five required runtime files and the host's system notices. It uses no registry or external base. Host libraries and image metadata can vary. The tar hashes do not identify the image.

The container runs as UID and GID 65532 with a read-only root, no capabilities, no new privileges, no published ports and Docker networking set to none. Only its loopback is used. A private 16 MiB tmpfs holds the handoff and database. The supervisor verifies the mode, owner and link count on the live tmpfs through the running container’s process root. It copies only the synthetic handoff to a private temporary directory, joins just that network namespace and drops privileges before using the SDK and browser. It checks replay and both health identities, stops the container with SIGTERM and removes the container and test image. State disappears at shutdown. Do not use this ephemeral test as persistent storage.

## Platform boundaries

The target manifest names Linux x86-64. Native Linux ARM64 is a separate packaging rehearsal. Use its own Rust toolchain, Node build and browser, and run `bash checks/packages.sh` on that host. The optional Linux x86-64 worker and its separate isolation test do not apply to this rehearsal.

For the additional source checks, prepare the four Rust standard libraries with rustup before disconnecting. Build Studio once and run the following in an isolated checkout with the pinned compiler.

```sh
set -eu
for target in x86_64-pc-windows-msvc aarch64-pc-windows-msvc x86_64-apple-darwin aarch64-apple-darwin
do
  cargo check --locked --offline -p antigem-mock --target "$target" --no-default-features
  cargo check --locked --offline -p antigem-mock --target "$target" --features studio,realtime,extensions
done
```

The [source job](https://github.com/antigem/antigem_api_mock/actions/runs/52886382789/job/163727491739) passed all eight checks. Windows builds report unused fields and imports for Unix-only paths. [Private handoff](../crates/cli/src/server/private.rs) deliberately refuses startup there. Neither Windows nor macOS has a verified native installer, isolated startup, SDK, browser, migration or shutdown result. Neither is a selectable package host. Require native linking and those tests on each architecture before expanding the target list.

## Recorded builds

The [31 December build record](../release/reviews/m48.json) lists each archive's size, SHA-256, binary SHA-256 and source tree. The same archives were reproduced across three independent Linux builds per architecture. Only [the final run](https://github.com/antigem/antigem_api_mock/actions/runs/52886382789) passed the whole scheduled M48 matrix. The connection counts in the build record cover just the package checks. The image ID identifies that disposable x86-64 test only. No package or image was uploaded.
