# AntiGem API Mock

**A local API, AI model and network simulator.** Build a backend before the real one is ready, make a chat model stream a scripted reply, or test how your app handles delayed, missing and out-of-order messages.

Originally built to test chat in [AntiGem for Android](https://github.com/antigem/antigem). Point your own app, SDK or test suite at the local server. The examples use synthetic data and run without model weights, cloud credentials or paid tokens.

## Install

Run this once on Linux with glibc, macOS, Windows Git Bash or ARM64 Termux.

```sh
curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh | sh
```

The [installer](installer.sh) downloads the **prebuilt executable** for your platform from [GitHub Releases](https://github.com/antigem/antigem_api_mock/releases/latest) and checks its SHA-256 before installing it. One file includes Studio, SQLite, all three simulators and the offline handbook. You don’t need a compiler or administrator access.

On desktop, the program goes in `~/.local/bin`. If your shell can’t find it, run `export PATH="$HOME/.local/bin:$PATH"`. Termux uses `$PREFIX/bin`.

[Windows x64 download](https://github.com/antigem/antigem_api_mock/releases/latest/download/antigem-mock-x86_64-pc-windows-msvc.exe) · [All downloads and checksums](docs/quick_start.md#get-the-binary) · [Pin a version](docs/updates.md#install-from-a-shell) · [Build from source](docs/quick_start.md#build-from-source)

## Start Studio

Choose a command, open the **Studio** URL printed in your terminal and leave the process running while you test.

| What are you testing? | Start Studio | Try it |
| --- | --- | --- |
| [APIs and backends](#mock-an-api) | `antigem-mock ui --services` | Save a form, validate a payload, simulate a 429 or run a checkout |
| [AI models and chat](#simulate-an-ai-model) | `antigem-mock ui` | Control replies, stream chunks, request tools and test retries |
| [Network protocols and devices](#simulate-network-traffic) | `antigem-mock ui --services` | Exchange TCP or UDP packets, test MQTT delivery or reconnect a socket |

[Seven starter projects](docs/starters.md) · [Connect a phone](#test-from-a-phone) · [CLI and MCP](#cli-and-mcp) · [Verified scope](progress.md)

![AntiGem API Mock in API Studio with a POST quote endpoint and separate retry, special and standard response rules](docs/images/api-design.png)

## Mock an API

Run `antigem-mock ui --services`. In **API Studio**, open **Test** and select **Run preview**. The default order pricing example returns **HTTP 429**. Enable **Compare inputs** and choose **Compare requests** to see the next attempt take a different branch.

For a working project, open **Starters**, select **Form inventory** and click **Check example**. Choose **Use as draft → Review changes → Activate**. Return to **Starters** and run the collection. It posts a form and checks the saved product in an isolated copy.

![Seven API Studio starter projects with a form example and controls for creating or resuming a folder](docs/images/starter-projects.png)

- [Save a project and reopen it after a restart](docs/starters.md#save-a-row-and-restart) · [Edit tables and recover backups](docs/database-studio.md) · [Build a no-code workflow](docs/service-flows.md)
- [Send requests](docs/api-client.md) · [Import Postman or cURL](docs/collection-exchange.md) · [Run collections](docs/collections.md) · [Check assertions in CI](docs/service-suites.md)
- [Try GraphQL](docs/service-graphql.md) · [Test gRPC](docs/service-grpc.md) · [Exchange XML, SOAP or CSV](docs/service-documents.md) · [Generate API docs](docs/service-reference.md)

## Simulate an AI model

Run `antigem-mock ui`. Select **Send request**. The built-in `demo-a` model replies **Hello, local client! 🌲**. Change **Message** to `Throttle` and send it twice. The first attempt returns **429** and the second says **Retry accepted.** Open **Decision** to see which rule answered.

![AntiGem API Mock showing a successful Chat Completions reply from shop-bot and the rule that selected it](docs/images/shop-result.png)

Use [OpenAI, Anthropic or Gemini clients](docs/clients.md) with a supported local provider URL. [Create a model and restrict its key](docs/user_guide.md#make-your-first-model), [choose its reply](docs/user_guide.md#choose-the-reply), [take over a stream](docs/user_guide.md#take-over-a-reply) or [turn a failure into a test](docs/user_guide.md#turn-a-failure-into-a-test).

## Simulate network traffic

Run `antigem-mock ui --services`. In **API Studio → Design**, choose **Local devices → Use template → Review changes → Activate**. Open the device client and select **Start listener → Play and check**. The TCP meter returns **42 °C**. Change the expected value to see a failed check. Stop the listener when finished.

![Device client checking a TCP reply, decoding the temperature and showing listener activity](docs/images/network-devices.png)

The simulator runs application protocols and controlled failures on local endpoints. It does not change your computer’s network settings. Use [TCP and UDP](docs/service-peers.md), [MQTT](docs/service-mqtt.md), [WebSockets](docs/service-sockets.md), [Socket.IO](docs/service-socketio.md) or [HTTP, TLS and browser checks](docs/service-compat.md). Test [delays and interruptions](docs/faults.md) or [follow a single order across services](docs/service-mixed.md).

## Test from a phone

On trusted Wi-Fi, start the AI provider on your computer.

```sh
antigem-mock ui --host 0.0.0.0 --port 8080
```

Open **Providers → Phone on the same Wi-Fi**. Enter the computer’s Wi-Fi IPv4 address. Use the resulting URL, a restricted test key and model ID `demo-a` in the phone app. Keep Studio and the owner key on your computer. [Follow the illustrated phone setup](docs/user_guide.md#use-a-phone-on-the-same-wi-fi). The separate device listeners above stay on loopback.

## CLI and MCP

With the AI demo running, open a second terminal with the executable on your PATH.

```sh
antigem-mock ask Hello
antigem-mock docs user_guide
antigem-mock docs search "retry" --json
```

- **Read the handbook** with `antigem-mock mcp --stdio --docs`.
- **Test an MCP client** against the [simulated peer](docs/mcp.md).
- **Delegate backend work** using [named roles, reviews and retry receipts](docs/service-inventory.md). An assistant can prepare a project, run tests, generate references and request an approved [Git commit](docs/service-git.md) or [brokered transfer](docs/service-sync.md).

For more advanced tests, see [background jobs](docs/service-jobs.md), [script hooks](docs/service-scripts.md), [fixture actions](docs/service-actions.md), [performance](docs/service-performance.md), [contract drift](docs/service-traces.md) and the [custom route designer](docs/custom-apis.md).

Use synthetic data and keys. On a shared computer, add `--require-key`. Set `ANTIGEM_NO_UPDATE=1` before launch for offline sessions. Release builds can check for updates in the background. Run `antigem-mock update auto off` to disable checks.

[Illustrated guide](docs/user_guide.md) · [API Studio](docs/api-studio.md) · [Updates](docs/updates.md) · [Safety](docs/safety.md) · [Roadmap](ROADMAP.md) · [Evidence](evidence.md) · [MIT license](LICENSE)
