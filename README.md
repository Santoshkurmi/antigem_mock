# AntiGem Mock

**Test your AI chat app with a model that says exactly what you tell it to.** Script a reply, stream it a few words at a time, cut it off halfway or return a rate limit on the first try. Watch how your chat UI handles each case.

Built primarily to test chat in [AntiGem for Android](https://github.com/antigem/antigem). You can use it with any project that lets you point a supported OpenAI, Anthropic or Gemini client at your own provider. Replies come from local rules. No model weights, cloud account or paid tokens needed.

[Quick start](docs/quick_start.md) · [Make your first model](docs/user_guide.md#make-your-first-model) · [Use a phone](docs/user_guide.md#use-a-phone-on-the-same-wi-fi) · [Downloads](https://github.com/antigem/antigem_api_mock/releases/latest)

![Studio showing a reply from shop-bot using a restricted test key and a custom chat rule](docs/images/shop-result.png)

## Install and send a message

On Linux, macOS, Git Bash for Windows or ARM64 Termux, the [installer](installer.sh) selects the binary for your machine and checks its SHA-256 before installing it.

```sh
curl -fsSL https://raw.githubusercontent.com/antigem/antigem_api_mock/main/installer.sh | sh
```

```sh
export PATH="$HOME/.local/bin:$PATH"
antigem-mock ui
```

Prefer PowerShell or a manual download? See [all six builds](docs/quick_start.md#get-the-binary). The single executable includes Studio, the mock provider, the CLI and the handbook.

1. Open the **Studio** address printed in your terminal. It connects automatically on your computer.
2. Click **Send request**. The built-in `demo-a` model replies **Hello, local client! 🌲**
3. Change **Message** to `Throttle` and send it twice. You’ll see **429** followed by **Retry accepted.** Click a request and choose **Decision** to see the matching rule.

## Test chat on a phone

Start the mock on your PC with both devices on trusted Wi-Fi.

```sh
antigem-mock ui --host 0.0.0.0 --port 8080
```

In Studio, choose **Providers → Phone on the same Wi-Fi** and enter the PC’s Wi-Fi IPv4 address. Give your phone the resulting provider URL, a key from **Test keys** and the model ID `demo-a`. Studio stays on the PC. [Follow the AntiGem setup with screenshots](docs/user_guide.md#use-a-phone-on-the-same-wi-fi).

## What you can test

| [Create a model and restrict its key](docs/user_guide.md#make-your-first-model) | [Write a reply for a specific message](docs/user_guide.md#choose-the-reply) |
| --- | --- |
| ![Model catalog with a new OpenAI model and its output limits](docs/images/add-model.png) | ![Scenario editor matching the model and the last user message](docs/images/rules.png) |
| [Take over a live chat stream](docs/user_guide.md#take-over-a-reply) | [Replay a failure as a test](docs/user_guide.md#turn-a-failure-into-a-test) |
| ![Manual reply queue and stream controls](docs/images/compose-stream.png) | ![Test runner checking eight cases](docs/images/suite.png) |

## API simulation

In a Studio build from this checkout, run `antigem-mock ui --services` to [open API Studio and delegate a task](docs/api-studio.md). You can [start a shop with a persistent database](docs/service-data.md), [edit tables and restore backups](docs/database-studio.md), [build visual API flows](docs/service-flows.md), [schedule jobs and webhooks](docs/service-jobs.md), [review JavaScript hooks](docs/service-scripts.md), [approve named commands](docs/service-actions.md), [trace an order across HTTP, sockets and chat](docs/service-journeys.md), [send requests and compare responses](docs/api-client.md), [run collections](docs/collections.md), [test API suites in CI](docs/service-suites.md), [measure local performance](docs/service-performance.md), [investigate contract drift](docs/service-traces.md), [import Postman and cURL](docs/collection-exchange.md), connect [WebSocket](docs/service-sockets.md) or [Socket.IO](docs/service-socketio.md) clients, test [conditional replies and failures](docs/service-behavior.md) or use the [HTTP service example and MCP operator](docs/services.md). You can [save and clone a service project](docs/service-files.md) with example requests and tests. The [custom route designer](docs/custom-apis.md) remains available in the ordinary Studio demo. The [service roadmap](ROADMAP.md#service-expansion) and [design study](research/service-study.md) describe the remaining protocol, API client, documentation and Git work. See [progress](progress.md) for verified scope.

## Terminal and AI assistants

With Studio running, open another terminal. The CLI finds your local session automatically.

```sh
antigem-mock ask Hello
antigem-mock docs user_guide
antigem-mock docs search "retry" --json
```

Use `antigem-mock mcp --stdio --docs` as the launch command for an [MCP client](docs/user_guide.md#connect-an-ai-client).

Use synthetic messages and keys. On a shared computer start with `--require-key`. Release builds check for updates in the background. Run `antigem-mock update auto off` to disable checks.

[Illustrated guide](docs/user_guide.md) · [Provider support](docs/clients.md) · [Updates](docs/updates.md) · [Safety](docs/safety.md) · [MIT license](LICENSE)
