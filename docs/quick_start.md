# Quick start

[Home](../README.md) · [Make a model](user_guide.md#make-your-first-model) · [Use a phone](user_guide.md#use-a-phone-on-the-same-wi-fi) · [All downloads](#get-the-binary)

AntiGem API Mock runs local APIs, AI models and network simulations. For API and device examples, [install the executable](#install), start `antigem-mock ui --services` and [choose a starter](starters.md). For chat, use `antigem-mock ui` and follow this walkthrough. You can connect [AntiGem](https://github.com/antigem/antigem) or your own app later.

## Install

One download includes API Studio, AI chat, the network simulator, SQLite and the offline handbook. The installer selects the [latest release](https://github.com/antigem/antigem_api_mock/releases/latest) for your platform. You can also [download it manually](#get-the-binary).

On Linux with glibc, macOS, Git Bash on Windows or ARM64 Termux, run this once.

```sh
curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh | sh
```

The [installer](../installer.sh) downloads the matching release, verifies its SHA-256 and prints the installed path. On desktop it uses `~/.local/bin`. If the next command says “command not found”, run `export PATH="$HOME/.local/bin:$PATH"` in that terminal. See [installer options](updates.md#install-from-a-shell) for a specific version or directory.

**Windows PowerShell** users can download [the x64 executable](https://github.com/antigem/antigem_api_mock/releases/latest/download/antigem-mock-x86_64-pc-windows-msvc.exe), [verify the download](updates.md#verify-a-download) and rename it to `antigem-mock.exe`. In that folder run `.\antigem-mock.exe ui`.

## Start Studio

```sh
antigem-mock ui
```

1. Leave this terminal open. Look for the line labeled **Studio**.
2. Open that address in your browser on the same computer. The port changes each time.
3. **Requests** opens with a model, test key and message already selected. The app creates its own private session in `~/.antigem_mock`.

Use `antigem-mock ui --require-key` on a shared machine. For a fully offline session after installation, set `ANTIGEM_NO_UPDATE=1` before starting. [How startup works](server.md#standalone-commands)

## Send your first message

Click **Send request**. The model `demo-a` receives `Hello`. You should see a green **HTTP 200** and **Hello, local client! 🌲**. At the bottom, select the request and open **Decision** to see the rule that answered.

![Studio after pressing Send request with the built-in model, default key and Hello message](images/first-request.png)

If another app already sent a message, choose **Requests → Try a request** to reopen the form.

## Reproduce a rate limit

Replace `Hello` in **Message** with `Throttle`. Click **Send request**, wait a second, and click it again with the same key.

| What you send | What you should see | What to test in your app |
| --- | --- | --- |
| `Throttle` once | HTTP 429 | Does the UI explain when to retry? |
| `Throttle` again | **Retry accepted.** | Did it avoid adding the message twice? |
| `Incomplete` | **Partial** with a length limit | Can you continue a truncated answer? |
| `Hello` | The greeting again | Does normal chat recover? |

The demo checks spelling and capitalization. If the app retries automatically, look in **Requests** for both attempts.

## Prefer a terminal

Leave `ui` running. Open a second terminal and run these separately. The first `Throttle` deliberately exits with status 1.

```sh
antigem-mock ask Hello
antigem-mock ask Throttle
antigem-mock ask Throttle
antigem-mock api GET /control/v1/requests
```

The CLI finds one personal session automatically. For multiple servers, give each a different `--ready` filename and pass that filename after `ask` or `api`. [More CLI examples](user_guide.md#read-a-request)

## Stop or keep exploring

Press Ctrl+C in the server terminal to stop. This removes the temporary session files. Closing the browser leaves the mock running. To keep your changes, [export the model and reply](user_guide.md#save-your-work) first.

- [Add your own model, issue a key and simulate a reply](user_guide.md#make-your-first-model).
- [Connect AntiGem from a phone on Wi-Fi](user_guide.md#use-a-phone-on-the-same-wi-fi).
- [Send a message from curl or Python](user_guide.md#connect-your-own-app).
- [Control a live stream](user_guide.md#take-over-a-reply) or [give an AI assistant the handbook](user_guide.md#connect-an-ai-client).

## Get the binary

Prefer a manual install? Get the executable and `SHA256SUMS` from the same [GitHub release](https://github.com/antigem/antigem_api_mock/releases/latest). Each executable contains Studio, SQLite, the model simulator, examples and Markdown docs.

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

## Build from source

Use Git, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0 and the native C toolchain for your platform. In a clean checkout, fetch the locked dependencies before the offline build.

```sh
git clone https://github.com/antigem/antigem_api_mock.git
cd antigem_api_mock
cargo fetch --locked
pnpm --dir studio install --frozen-lockfile --ignore-scripts
pnpm --dir studio run build
cargo build --release --offline --locked -p antigem-mock --features distribution
target/release/antigem-mock --version
```

The executable is `target/release/antigem-mock`, with `.exe` on Windows. Copy that one file into your chosen directory and continue at [Start Studio](#start-studio). Source builds default to automatic checks off. See [the release guide](updates.md) for the difference between builds.
