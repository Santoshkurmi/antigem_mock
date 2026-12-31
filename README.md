# AntiGem API Mock

**Test your AI client against conversations you control.** Run a local OpenAI, Anthropic or Gemini mock, watch the request arrive and replay the exact failure that broke your app. No model download or provider account required.

[Quick start](docs/quick_start.md) · [Illustrated user guide](docs/user_guide.md) · [MCP](docs/mcp.md) · [Build and update](docs/updates.md) · [Releases](https://github.com/Santoshkurmi/antigem_mock/releases)

![Studio showing sample requests, streamed messages and a rule match in the inspector](docs/images/sample.png)

## Try a retry

With the [standalone binary](docs/quick_start.md#get-the-binary) on your PATH, start Studio in a private working directory.

```sh
antigem-mock ui --ready ready.json
```

Open the printed **Studio** URL and choose the **credential file** shown in the terminal. Keep that terminal running. In a second terminal in the same directory, send these messages one at a time.

```sh
antigem-mock ask ready.json Hello
antigem-mock ask ready.json Throttle
antigem-mock ask ready.json Throttle
```

Watch **Requests** show a greeting, a **429** and a successful retry. Choose **Decision** on a row to see why it matched. Stop the server with Ctrl+C.

## Explore Studio

| [Build a response rule](docs/user_guide.md#write-a-rule) | [Replay a workflow](docs/user_guide.md#follow-two-agents) |
| --- | --- |
| ![Scenario predicates and matching rules](docs/images/rules.png) | ![Two branches joining on a workflow canvas](docs/images/graph.png) |
| [Test an MCP client](docs/user_guide.md#connect-an-ai-client) | [Run a test matrix](docs/user_guide.md#turn-a-failure-into-a-test) |
| ![MCP policy and local method traffic](docs/images/mcp.png) | ![Test runner showing eight passing cases](docs/images/suite.png) |

## Work from a terminal

The same executable serves the web app, runs headless tests and carries the Markdown handbook and example data.

```sh
antigem-mock docs user_guide
antigem-mock docs search "retry" --json
antigem-mock example hello.json > hello.json
antigem-mock validate hello.json
antigem-mock mcp --stdio --docs
```

The last command waits for an MCP client. See [client configuration](docs/user_guide.md#connect-an-ai-client) for a copyable example.

Mock traffic stays on loopback. Use synthetic data and isolate any real tools your client can run. Release builds can [check GitHub for updates](docs/updates.md) in the background. Use `antigem-mock update auto off` to opt out or set `ANTIGEM_NO_UPDATE=1` before your first run.

[Provider coverage](docs/clients.md) · [Safety](docs/safety.md) · [Architecture](docs/architecture.md) · [Contributing](AGENTS.md) · [MIT license](LICENSE)
