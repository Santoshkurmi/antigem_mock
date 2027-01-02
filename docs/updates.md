# Portable releases and updates

[Quick start](quick_start.md) · [User guide](user_guide.md) · [Workflow](../.github/workflows/release.yml) · [Version file](../version.json) · [GitHub Releases](https://github.com/antigem/antigem_api_mock/releases)

## Install from a shell

Use the [installer](../installer.sh) from Linux with glibc, macOS, Windows Git Bash or ARM64 Termux. It requires curl, a POSIX shell, awk and either sha256sum or shasum. You can [download the executable manually](quick_start.md#get-the-binary) instead.

```sh
curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh | sh
```

The script chooses the system and CPU, downloads the matching executable and `SHA256SUMS` over HTTPS, checks the digest and moves the verified file into place. It uses `~/.local/bin` on desktops and `$PREFIX/bin` in Termux. It leaves your shell profile alone. Add the install location to PATH if necessary. It needs no administrator privileges.

To read the script first or pin a version, download it into a new folder. Use an absolute directory you control. This example installs v0.2.0 into `~/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh -o installer.sh
less installer.sh
ANTIGEM_VERSION=v0.2.0 ANTIGEM_INSTALL_DIR="$HOME/bin" sh installer.sh
"$HOME/bin/antigem-mock" --version
```

A pin controls this installation only. Run `antigem-mock update auto off` to keep that version without background checks. Both checksums and binaries come from the same GitHub project. Review the source and use a trusted connection.

## Choose when to update

A release build checks GitHub in a background process on interactive startup or when you run `ui`. Your current command can start immediately. A newer version appears in Studio when you open the owner workspace. An interactive terminal reports a cached update on the next eligible launch.

| Command | Result |
| --- | --- |
| `antigem-mock --version` | Print the running version and target. |
| `antigem-mock update status` | Read the cached state and preferences locally. |
| `antigem-mock update check` | Ask GitHub for the latest stable version for this platform. |
| `antigem-mock update` | Check and install a verified newer binary. |
| `antigem-mock update auto off` | Stop automatic checks and installation. Manual commands still work. |
| `antigem-mock update auto notify` | Check at startup and show a notice. This is the release default. |
| `antigem-mock update auto on` | Allow the background process to download and install an eligible update. |

A source build defaults to `off`. The setting is per user. The updater never requests administrator access. Install in a directory you control. If an update succeeds, finish your session and restart when ready. A running server continues with its original code, embedded Studio and docs. Check `--version` after restarting.

## Studio

Open **Settings → Software updates** as the owner. **Check now** makes a one-time check. **Disable automatic updates** stops background checks and automatic installation. **Enable notifications** restores checks. Installation permission can be granted only through the local CLI. A viewer cannot access these controls.

![Software updates in Studio Settings with checks turned off and Check now and Enable notifications available](images/updates.png)

The owner endpoints are `GET /control/v1/updates` for local status and `POST /control/v1/updates` for `{"action":"check"}`, `{"action":"notify"}` or `{"action":"off"}`. Studio reads local state during startup. It makes no requests to GitHub from the browser.

## Fully offline use

Set the environment variable before launching the first command. Its presence, or a set `CI` variable, blocks both automatic and manual update requests for that process.

```sh
export ANTIGEM_NO_UPDATE=1
antigem-mock ui
```

```powershell
$env:ANTIGEM_NO_UPDATE = "1"
.\antigem-mock.exe ui
```

Use `unset ANTIGEM_NO_UPDATE` or `Remove-Item Env:ANTIGEM_NO_UPDATE` in a new session when you want checks again. For a permanent preference use `update auto off`. Markdown, examples, MCP stdio, ACP, `ask` and `api` work without a startup update request. A model request cannot supply a release URL.

## What a check does

- The updater makes an unauthenticated HTTPS request to this repository's latest-release endpoint. GitHub sees your network address and the updater version. The updater sends no simulated messages, keys or workspaces.
- Successful startup checks are cached for a day. Failed checks wait an hour before automatic retry. A manual check can run sooner. A lock prevents overlapping downloads. The terminal and Studio show the cached `current`, `latest`, `restart`, `checked` and `error` state. The checked time is in Unix seconds.
- The updater accepts a newer stable `vMAJOR.MINOR.PATCH` tag and a single uploaded executable with the exact platform name, expected repository URL, byte length and GitHub-provided SHA-256 digest. It limits the download to 96 MiB and checks the entire file before replacement.
- This trusts the release repository, GitHub's API and HTTPS. A digest from the same service cannot independently authenticate the publisher. The workflow currently produces unsigned binaries.
- Settings live in `$XDG_CONFIG_HOME/antigem-mock` or `$HOME/.config/antigem-mock` on Unix, and `%LOCALAPPDATA%\antigem-mock` on Windows. Use a private local directory. Cache entries are scoped by target, running version and executable path.

| Message | Recovery |
| --- | --- |
| `no_published_release` | The repository has no visible stable release. Keep using the current build. |
| `updates_disabled` | Check `ANTIGEM_NO_UPDATE`, `CI` and the availability of a local configuration directory. |
| `github_unavailable` | Continue working offline. Retry when a direct GitHub connection is available. |
| `update_in_progress` | Let the active check or installation finish. |
| `unverified_release` | Keep the existing binary and review the uploaded asset, size and digest. |
| `executable_directory_not_writable` or `update_replace_failed` | Close other copies and use a writable, user-owned location. Restore a verified prior release manually if needed. |

For a rollback, set `update auto off`, stop the service, verify a previous download and replace your local program. Back up persistent data first. Older builds may require an older copy of a database.

## Verify a download

Download the matching asset and `SHA256SUMS` from the same release. Compare the entire digest and the exact filename. These examples use one architecture per system.

```sh
# Linux
sha256sum antigem-mock-x86_64-unknown-linux-gnu
# macOS
shasum -a 256 antigem-mock-aarch64-apple-darwin
cat SHA256SUMS
```

```powershell
Get-FileHash .\antigem-mock-x86_64-pc-windows-msvc.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
```

Never run a mismatched file. `NOTICES.txt` accompanies the executable and lists included software. The binary itself carries all web assets and the handbook. It requires the usual system runtime on the target OS. Linux builds target GNU libc. Windows uses a per-user ACL on the handoff files. Private Unix database options such as `--state`, `--ledger` and `--team` and private driver journals are unavailable on Windows. The separately gated real workspace worker and inference companion are outside the portable build.

## Android ARM64

The experimental Android 8+ build uses the NDK for `aarch64-linux-android`, API 26. It is a terminal executable. To test the phone app against your PC, follow the [Wi-Fi guide](user_guide.md#use-a-phone-on-the-same-wi-fi). To run the server on the phone itself, use [the installer](#install-from-a-shell) from Termux or place the verified Android asset in your private home and run these commands.

```sh
cd "$HOME"
chmod 700 antigem-mock-aarch64-linux-android
mkdir -p "$HOME/.local/bin"
mv antigem-mock-aarch64-linux-android "$HOME/.local/bin/antigem-mock"
export PATH="$HOME/.local/bin:$PATH"
antigem-mock ui
```

Open the Studio loopback URL in the browser on the same phone. The default personal session opens automatically. Keep keys out of shared storage, cloud clipboards and screenshots. Stop the server before leaving Termux. The mobile screenshot below uses Chromium's narrow viewport. The build job checks the executable format and Android loader. Device testing is still needed.

<img src="images/mobile.png" width="320" alt="Dark mobile layout with the interrupted request selected and its summary below the list">

## Cut a release

The [workflow](../.github/workflows/release.yml) is triggered by a push changing [version.json](../version.json) on `main`. A manual **Run workflow** and the first introduction of the version file build review artifacts only. For an actual release, review the changes, run the offline checks, and push an **increased** version with a short list of changes. This is an example of a future release.

```json
{
  "version": "0.2.1",
  "changes": [
    "Show the active rule beside each completed request.",
    "Fix the mobile layout for long response headers."
  ]
}
```

1. Use an increasing three-part version. The binary, CLI, Studio, MCP and Git tag derive their version from that file. The Cargo workspace version tracks the private crates separately.
2. Review all Markdown that will ship. If you added, moved or removed a page, review `git ls-files '*.md' | LC_ALL=C sort` and update [the document list](../release/documents.txt) to match. Review the [example allowlist](../release/examples.txt) separately. Never add private recordings.
3. Run the workflow manually for build-only testing. Each job builds the SolidJS assets and embeds them in Rust. Five native jobs start the binary in a fresh directory and exercise the CLI, docs, MCP, Studio and update preferences. Android is cross-compiled and inspected. A missing asset blocks the bundle.
4. A matching `release/reviews/portable-VERSION.json` selects the exact reviewed artifacts for a version increase. Record the release decision, version file digest, portable workflow run ID, source commit and individual file digests. All six binaries and the notices come from that single run. The separate Linux endurance review has its own executable digest and status. A missing or mismatched artifact stops publication. Without a matching record the workflow builds the matrix as usual.
5. On a qualifying push the publish job checks the version still on `main`, rejects an existing tag, creates a draft against the triggering commit and publishes the complete set with `SHA256SUMS`, `NOTICES.txt` and the supplied notes. Only that job receives write permission. A read-only follow-up checks the public installer against the source commit and runs the installed Linux binary in a fresh home. If publishing fails, review any draft before retrying. Do not silently replace an existing release.

The [0.1.0 Linux review](release.md) covers specific historical developer archives. The portable workflow does not change that decision or transfer the old qualification to new executables.
