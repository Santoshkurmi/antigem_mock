# AntiGem user guide

[Quick start](quick_start.md) · [Requests](#read-a-request) · [Rules](#write-a-rule) · [Streams](#take-over-a-reply) · [Workflows](#follow-two-agents) · [Tests](#turn-a-failure-into-a-test) · [MCP](#connect-an-ai-client) · [Reference](#go-deeper)

Start with a real client problem. What does your app display if a provider accepts a request, sends half an answer and disconnects? AntiGem lets you choose the failure, see which rule produced it and keep a reproducible case.

## Choose a starting point

The examples below assume a standalone build named `antigem-mock` on PATH. Use `.\antigem-mock.exe` from a Windows download folder. Run shell examples in a fresh private directory. Commands using `>` write local files and replace existing files of the same name.

| Goal | Command | Result |
| --- | --- | --- |
| Tour the interface | `antigem-mock ui` | Open the Studio address and click **Explore sample traffic** for a read-only tour. |
| Make live requests | `antigem-mock ui --ready ready.json` | Start with demo rules. Use the credential file to unlock Studio. |
| Use a reviewed scenario | `antigem-mock serve --scenario hello.json --ready ready.json` | Serve only your rules and show Studio on the control port. |
| Start empty | `antigem-mock serve` | Check health and authentication. Generation needs an active scenario. |
| Work without a listener | `antigem-mock docs list` | Read docs, validate rules, replay packs or run tests offline. |
| Give a client the handbook | `antigem-mock mcp --stdio --docs` | Wait for MCP requests on stdin. |

Choose one server command per session. Every new server creates new keys. A ready file is a temporary pointer to that session, so choose a new filename for a second concurrent server. `--port 8080 --control-port 8081` requests fixed loopback ports. Omitting the flags avoids conflicts.

![Read-only sample workspace showing the request list and an inspector for the selected stream](images/sample.png)

## Read a request

Start `antigem-mock ui --ready ready.json`. Open **Studio**, choose the credential file and keep the service running. Send each of these commands separately from a second terminal in the same folder.

```sh
antigem-mock ask ready.json Hello --json
antigem-mock ask ready.json Throttle
antigem-mock ask ready.json Throttle
antigem-mock ask ready.json Incomplete --json
```

| In Studio | What to look for | Terminal equivalent |
| --- | --- | --- |
| **Requests → All** | Method, status, duration and output state | `antigem-mock api ready.json GET /control/v1/requests` |
| Select a row → **Summary** | Rule, status, bytes and frames | `antigem-mock api ready.json GET /control/v1/requests/1` for request 1 |
| **Input → Decision** | The winner and the conditions it matched | [Explain the request](#write-a-rule) |
| **Timeline** | Where a stream stopped | [Inspect the raw stream](#take-over-a-reply) |
| **Overview** | Project revision, catalog and service clock | `antigem-mock api ready.json GET /control/v1/workspace` |
| **Settings → Provider clock** | Paused state, revision and pending waits | `antigem-mock api ready.json GET /control/v1/clock` |

![Live requests with completed streams and a 429 response](images/traffic.png)

**Throttle** alternates between a rate-limit response and success for the same key. The first exits 1 on purpose. **Incomplete** ends because of a length limit. Compare `finish_reason` with the greeting, which ends normally. Select **Errors** to include broken streams even when HTTP headers already said 200. **Pause** freezes the inspector while traffic continues. **Follow latest** returns to the newest row.

The server retains a bounded window of request metadata. Read [inspection](inspection.md) and [capture controls](dashboard.md#opt-in-to-synthetic-text) before using synthetic text capture. **Lock** drops the browser session. To stop the process, use Ctrl+C or [shut down from the CLI](#stop-and-recover).

## Write a rule

In **Scenarios**, choose **Hello → Load example**. Click **Test match**. The rule `greet` expects model `demo-a` and the exact last message `Hello`.

![Scenario editor with rule priority, typed comparisons and a Test match button](images/rules.png)

1. Open **Test input**. Change `Hello` to `hello` and click **Run dry test**.
2. Expand the explanation and identify the failed condition. Return to **Rules** and update the expected value.
3. Change the response text and try **Test match** again. Live traffic still uses the active revision.
4. Click **Review draft** and read the proposed changes. Only choose **Activate scenario** when you want it to replace the demo. Send the same lowercase request to check your work.

For an offline exercise, export two examples and ask the CLI for an explanation.

```sh
antigem-mock example hello.json > hello.json
antigem-mock example hello-request.json > request.json
antigem-mock validate hello.json
antigem-mock explain hello.json --request request.json
antigem-mock preview hello.json --request request.json
```

You should see `greet` in the explanation. Change only the message case in `request.json`, then repeat `explain`. Exit 1 signals a miss, tie or exhausted sequence. Exit 2 means invalid input. The strict example uses `on_miss: fail`. The built-in demo has an explicit catch-all. Neither forwards misses to a provider.

To test the live catalog and key, restore the original request and send it to the current server.

```sh
antigem-mock api ready.json POST /openai/v1/explain @request.json
antigem-mock api ready.json POST /openai/v1/chat/completions @request.json
```

Use `@FILE` for JSON from disk or `-` to read stdin. In PowerShell, quote an argument such as `'@request.json'`. For JSON files use UTF-8 without a byte order mark. See [matching](matching.md), [templates](templates.md), [generators](generators.md) and [authoring](authoring.md).

## Connect your own app

Use a separate test profile with remote fallbacks, telemetry, plugins and real tools disabled. Give an SDK only the temporary `test` value. Keep the owner key and credential file private. Isolate clients that can edit files or run commands.

| Setting | Value for the built-in Chat example |
| --- | --- |
| Base URL | The `data` address in `ready.json` plus `/openai/v1` |
| API key | The `test` field in the credential file |
| Model | `demo-a` |
| First input | `Hello` |
| Automatic retries | Zero while inspecting individual attempts |

The following plain Python example reads the handoff locally and keeps keys out of command arguments. Run it in the same private directory while the demo is active.

```python
import json
from pathlib import Path
from urllib.request import ProxyHandler, Request, build_opener

ready = json.loads(Path("ready.json").read_bytes())
keys = json.loads(Path(ready["credentials"]).read_bytes())
assert keys["instance"] == ready["instance"]
assert ready["data"].startswith("http://127.0.0.1:")
payload = {"model": "demo-a", "messages": [{"role": "user", "content": "Hello"}]}
request = Request(ready["data"] + "/openai/v1/chat/completions",
                  data=json.dumps(payload).encode(),
                  headers={"Content-Type": "application/json",
                           "Authorization": "Bearer " + keys["test"]})
with build_opener(ProxyHandler({})).open(request, timeout=5) as response:
    print(json.load(response)["choices"][0]["message"]["content"])
```

Use only a handoff generated by your own running process. The built-in `api` client checks both the literal loopback address and the health instance, disables proxies and refuses redirects. It chooses the owner credential for `/control/v1/` and the test credential for data routes. It accepts GET, POST, PUT, PATCH and DELETE with JSON bodies where applicable. Use native clients for WebSockets, multipart uploads, custom headers and protocol-specific authentication.

See the [SDK walkthrough](preview.md#using-a-client), [tested clients](clients.md), [Messages](messages.md), [Responses](responses.md), [Gemini](gemini.md) and [compatible presets](presets.md).

## Take over a reply

With **Automatic** routing and the original demo active, save the following as `stream.json`.

```json
{"model":"demo-a","stream":true,"messages":[{"role":"user","content":"Interrupt"}]}
```

```sh
antigem-mock api ready.json POST /openai/v1/chat/completions @stream.json
```

The preview sends partial content and closes before the normal terminator. The command can report a transfer failure after printing bytes. Check that your client marks the response incomplete and offers a retry. Change `Interrupt` to `Hello` to compare a complete stream.

For a hands-on test, switch **Manual queue** to **Manual**, set a 45-second wait and a 25-second lease, then apply routing. Repeat the command with `Hello`. Claim the waiting request and add two text chunks. Choose **Preview exact events** and **Send one event**. Edit a pending chunk, then choose **Play** or **End early**. Restore **Automatic** when finished.

![Manual queue with a claimed request, event preview, Play, Send one event and End early controls](images/compose-stream.png)

To automate timing, export `antigem-mock example slow-stream.yaml > slow-stream.yaml` and start another instance with `antigem-mock ui --scenario slow-stream.yaml --ready slow.json`. Send the same stream to `slow.json`. See [manual leases](manual.md), [stream scheduling](streaming.md), [timeline](timeline.md) and [the visual editor](stream-editor.md).

## Follow two agents

In **Workflows**, load **Two-actor join**. Select **Validate**, then **Replay**. The review finishes at 15 ms. The research branch finishes at 37 ms. The join waits for both. Set a breakpoint on the read node, replay, then use **Step** and **Resume**.

![Workflow canvas with an intake step, parallel branches and the node inspector](images/graph.png)

```sh
antigem-mock example join.graph.json > join.graph.json
antigem-mock graph join.graph.json --all
antigem-mock graph join.graph.json --step
```

Compare the disposition, output and virtual duration. The graph evaluates fixture events. It performs no real file operations. See [workflow checkpoints](workflows.md), [agent sessions](agents.md), [virtual files](projects.md) and [team reconciliation](team.md).

## Turn a failure into a test

Open **Test runner → Load suite example → Dry run**. Check the eight selected cases. Click **Run suite**, then **Keep baseline**. Select a case to inspect its trace, bookmark it and choose **Replay case**. Save JSON for programmatic comparison or JUnit for a CI report.

![Test runner with eight completed cases, 52 covered pairs and the selected case trace](images/suite.png)

```sh
antigem-mock example suite.json > suite.json
antigem-mock example conversation.pack.json > conversation.pack.json
antigem-mock pack run conversation.pack.json
antigem-mock test validate suite.json conversation.pack.json
antigem-mock test dry-run suite.json conversation.pack.json
antigem-mock test run suite.json conversation.pack.json --format text
```

Expect eight cases, 12 attempts and 52 covered pairs. A logical replay checks the fixture exchange. Use the real SDK against the local server to verify transport or retry timing. See [recordings and packs](packs.md), [assertions](assertions.md), [the runner](runner.md) and [CI recipes](runner.md#pinned-offline-ci-recipe).

## Connect an AI client

Add a local stdio server in an MCP client that supports the 2025-11-25 handshake and resource reading. Replace the command with an absolute path if the client cannot find the binary.

```json
{
  "mcpServers": {
    "antigem": {
      "command": "antigem-mock",
      "args": ["mcp", "--stdio", "--docs"]
    }
  }
}
```

Start a fresh client session. Ask it to list AntiGem resources, read `mock://docs/docs/quick_start.md`, then explain how to reproduce a 429. The first `docs` is the resource host. The second is part of the repository path. Follow `nextCursor` to enumerate the whole index. This mode also exposes the sample virtual files and synthetic read tools. No Studio process, shell access or provider key is required.

To test a client over HTTP, choose **MCP peer → Load MCP example → Apply MCP policy**. Connect to the displayed local endpoint using the permitted test identity and [required headers](mcp.md). Inspect the method traffic and try a delivery fault. The handbook resources are opt-in for stdio.

![MCP peer screen with connection details, protocol revisions, fixtures and recent methods](images/mcp.png)

For clients with terminal access, these commands return structured JSON and never start a server.

```sh
antigem-mock docs list --json
antigem-mock docs search "rate limit" --json
antigem-mock docs get docs/user_guide.md --json
antigem-mock docs mcp
antigem-mock example
```

The first three return page metadata, up to 50 line matches and full Markdown respectively. The last two print plain text. Use exact paths when names collide. The index contains the reviewed Markdown in the build, including engineering records. Relative image links display on GitHub. The CLI reads embedded text and example data without touching your checkout.

## Stop and recover

```sh
antigem-mock api ready.json POST /control/v1/shutdown
```

| Symptom | Action |
| --- | --- |
| Startup refuses a file | Choose a new private filename. Check that no other instance is using it. |
| The browser shows a missing route | Open `control`. The `data` address serves provider traffic. |
| The model has no reply | Check for a loaded scenario, the exact message case and model ID. Start `ui` for a demo. |
| The second request still fails | Verify that both requests use the same key, no automatic retries and an active demo. |
| A draft did not change live replies | Review and activate it. Check the current revision in **Overview**. |
| No update prompt appears | Open **Settings → Software updates** and run `antigem-mock update status`. See [update settings](updates.md). |

## Go deeper

| Topic | Further reading |
| --- | --- |
| Model and identity controls | [Catalog](catalog.md), [profiles](profiles.md), [OAuth](oauth.md), [accounts](accounts.md), [faults](faults.md) |
| Input and output formats | [Custom APIs](custom-apis.md), [media](media.md), [realtime](realtime.md), [retrieval](retrieval.md), [cloud fixtures](cloud.md) |
| Stateful tests | [Sessions](sessions.md), [conversations](conversations.md), [probability](probability.md), [tool calls](tool-calls.md), [agent protocols](agent-protocols.md) |
| Local setup and limits | [Server](server.md), [safety](safety.md), [workspace isolation](workspaces.md), [performance](performance.md), [qualification](qualification.md) |
| Delivery | [Portable releases](updates.md), [developer packaging](packaging.md), [historical 0.1.0 review](release.md) |
