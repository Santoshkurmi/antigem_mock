# Quick start

[Home](../README.md) · [User guide](user_guide.md) · [Release and update guide](updates.md)

Run a mock server, make a request, then see what your client would receive during a rate limit. The desktop commands work in a fresh private folder with just the executable.

## Get the binary

Choose the asset for your platform from [GitHub Releases](https://github.com/Santoshkurmi/antigem_mock/releases). The initial 0.1.0 version is a build rehearsal.

**Trying it before the first release?** Sign in to GitHub, open a successful [Portable releases run on main](https://github.com/Santoshkurmi/antigem_mock/actions/workflows/release.yml?query=branch%3Amain) and download the `release-bundle` artifact. Extract the ZIP and open `downloads` for the executables, notices and checksums. Review artifacts expire after five days. You can also [build from source](#build-from-source).

| Platform | Download |
| --- | --- |
| Linux x64 | `antigem-mock-x86_64-unknown-linux-gnu` |
| Linux ARM64 | `antigem-mock-aarch64-unknown-linux-gnu` |
| Mac with Apple silicon | `antigem-mock-aarch64-apple-darwin` |
| Intel Mac | `antigem-mock-x86_64-apple-darwin` |
| Windows x64 | `antigem-mock-x86_64-pc-windows-msvc.exe` |
| Android ARM64, experimental | `antigem-mock-aarch64-linux-android` |

Download `SHA256SUMS` from the same release and [verify the hash](updates.md#verify-a-download) before installing. The binaries are unsigned. Keep normal OS execution protections enabled. Studio, the local server, SQLite, the CLI and the handbook ship together.

On Linux or macOS, rename the verified download to `antigem-mock` and install it in a user-owned folder. Run these commands from the directory containing the renamed file.

```sh
mkdir -p "$HOME/.local/bin"
install -m 755 ./antigem-mock "$HOME/.local/bin/antigem-mock"
export PATH="$HOME/.local/bin:$PATH"
antigem-mock --version
```

Use that PATH in both terminals. On **Windows**, rename the executable to `antigem-mock.exe` and use `.\antigem-mock.exe` in PowerShell from its directory, or put its folder on PATH. Use a private local NTFS folder. For **Android**, see [Termux](updates.md#android-arm64).

## Start Studio

Open a terminal in a new private directory. To prevent every update request, set `ANTIGEM_NO_UPDATE=1` in the environment before starting. You can also make the preference permanent with `antigem-mock update auto off`.

```sh
antigem-mock ui --ready ready.json
```

Look for **Studio**, **Choose credential file** and **Data** in the terminal. In scripts, read the single JSON line on stdout.

1. Open the printed Studio address in your browser. It uses the `control` port.
2. Click **Choose credential file**. Choose the file named by `credentials`, separate from `ready.json`. To select a hidden temporary path, paste the path into the file chooser. On macOS use Command+Shift+G.
3. Wait for **Requests** to show **Live**. The empty list fills when you send a message.

![Studio entry screen with the Choose credential file and Explore sample traffic actions](images/welcome.jpg)

For a read-only tour, click **Explore sample traffic**. Click **Exit** to return to the connection screen. Never paste a real provider key into Studio.

## Send your first message

Leave Studio running. Open a second terminal in the same directory. The CLI reads the private handoff and verifies that the running instance matches it.

```sh
antigem-mock ask ready.json Hello
```

You should see **Hello, local client! 🌲**. Click its row in Studio. **Summary** shows the response, **Decision** shows the winning rule and **Timeline** shows delivery.

![Live Requests view showing completed and interrupted replies, rate limiting and a matched rule](images/traffic.png)

## Reproduce a rate limit

Run each command separately. The first returns HTTP 429 and exits with status 1. A shell using `set -e` will stop there. Wait one second, then run the second command with the same ready file.

```sh
antigem-mock ask ready.json Throttle
antigem-mock ask ready.json Throttle
```

The second prints **Retry accepted.** Choose **Errors** to isolate failures. Choose **All** to see the retry beside the error. The preview rule cycles, so you can demonstrate the sequence again.

## Stop or keep exploring

Press Ctrl+C in the first terminal or run this command from the second.

```sh
antigem-mock api ready.json POST /control/v1/shutdown
```

A normal shutdown removes both handoff files. Closing the browser leaves the service running. If a crash left an old file, choose a fresh name for the next session. Never reuse a handoff across instances.

- [Create your own rule](user_guide.md#write-a-rule) and validate it from the terminal.
- [Connect an SDK](user_guide.md#connect-your-own-app) with a temporary test key.
- [Give an AI client the offline handbook](user_guide.md#connect-an-ai-client).
- Run `antigem-mock docs quick_start` to read these steps offline.

## Build from source

Use Git, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0 and the native C toolchain for your platform. In a clean checkout, fetch the locked dependencies before the offline build.

```sh
git clone https://github.com/Santoshkurmi/antigem_mock.git
cd antigem_mock
cargo fetch --locked
pnpm --dir studio install --frozen-lockfile --ignore-scripts
pnpm --dir studio run build
cargo build --release --offline --locked -p antigem-mock --features distribution
target/release/antigem-mock --version
```

The executable is `target/release/antigem-mock`, with `.exe` on Windows. Copy that one file into your chosen directory and continue at [Start Studio](#start-studio). Source builds default to automatic checks off. See [the release guide](updates.md) for the difference between builds.
