# AntiGem API Mock user guide

[First message](quick_start.md) · [Your own model](#make-your-first-model) · [Test keys](#give-your-app-a-test-key) · [Phone setup](#use-a-phone-on-the-same-wi-fi) · [curl and Python](#connect-your-own-app) · [Troubleshooting](#stop-and-recover)

Use the [API starters](starters.md) to run a backend or [test local network protocols](service-peers.md). This guide covers the AI model simulator. It was built first for testing [AntiGem for Android](https://github.com/antigem/antigem). The same setup works with other apps, SDKs and test suites that can use a compatible provider URL.

Want to see it work before configuring anything? [Install the executable](quick_start.md#install), run `antigem-mock ui` and open the printed **Studio** address. Press **Send request**. You can try the entire demo without creating a key.

[Inspect requests](#read-a-request) · [Write rules](#write-a-rule) · [Stream replies](#take-over-a-reply) · [Replay tests](#turn-a-failure-into-a-test) · [MCP](#connect-an-ai-client) · [Reference](#go-deeper)

## Make your first model

Imagine you are testing a shop’s chat screen. When a customer sends `Hello`, you want the same reply every time so you can check the chat bubble, copy button and history. By the end, your app will display **Your order is ready for pickup.**

| What your app needs | Where you set it in Studio | What it means |
| --- | --- | --- |
| Model ID | **Models** | `shop-bot` is the name the app asks for. You can invent it. |
| API key | **Test keys** | A temporary pass that allows this app to use `shop-bot`. |
| A reply | **Scenarios** | A rule that matches a message and decides what the model says. |
| Base URL | **Providers** | The address where your app sends chat messages. |

Start a fresh session. For a phone, use [the Wi-Fi command](#use-a-phone-on-the-same-wi-fi) from the start so you can keep your work.

```sh
antigem-mock ui
```

### Add the model

1. Open **Models → Add model**. A new entry appears in the list.
2. Enter `shop-bot` in **Model ID**. Leave **Provider** on **OpenAI** to use the Chat Completions format.
3. Set **Context window** to `32768` and **Output limit** to `2048`. These describe the input and reply limits your app sees. Leave **stream** checked.
4. Click **Review changes**. Confirm `shop-bot` appears under additions and select **Activate catalog**. Wait for **Catalog activated**.

![Adding shop-bot with OpenAI selected, a 32768 context window and a 2048 output limit](images/add-model.png)

You’ve named a model and described its capabilities. It currently uses the demo replies. To see it right away, open **Requests**, choose `shop-bot` in the form and send `Hello`. If there are already rows, click **Try a request** first.

### Give your app a test key

The built-in **default** key works inside Studio. Create a separate one for your app so you can test permissions and revoke it independently.

1. Open **Test keys**. Use the **Issue a test key** form. If the right side shows an existing key, choose **New key**.
2. Enter `shop-web` as **Key label**. This is a nickname for the key. Leave **Lifetime in seconds** at `3600` for one hour.
3. Set **Provider scope** to `openai`. Keep **models** and **generate** checked. One lets the app find models and the other lets it chat.
4. Check **Restrict model IDs**, then check **shop-bot**. An empty restriction hides every model.
5. Click **Issue key**. Copy the generated value into the **API key** field of your test app. The value appears once for up to a minute. Click **Hide** when done.

![Test key form for shop-web allowing only the shop-bot model](images/issue-key.png)

Paste the generated value into the app. The label `shop-web` is only for identifying the key in Studio. Studio can use the key by label even after you hide it. Lost the value? Select the key, click **Rotate key → Confirm rotation** and replace the old value in the app. Never enter a paid provider key or share the owner file.

### Choose the reply

1. Open **Scenarios**. Choose **Hello** from **Example scenario**, then click **Load example**. This replaces the editor draft. Use a fresh session for this tutorial.
2. In the `greet` rule, find the first condition, `model`. Change its **Value** from `demo-a` to `shop-bot`. Leave the other condition, `last_user.text`, equal to `Hello`.
3. Scroll to **Reply**. Replace **Reply text** with `Your order is ready for pickup.` Leave **Finish** at `stop`.
4. Choose **Review draft → Activate scenario**. Wait for **Scenario activated**. This replaces the demo rules for the running server. To get the original rate-limit demo back, start a fresh `ui` session.

![The greet rule matches model shop-bot and last user text Hello, then returns the pickup message](images/custom-reply.png)

### Try your model

Open **Requests → Try a request**. If the form is already open, use it directly. Select **shop-bot** as **Model** and **shop-web** as **Test key**. Enter `Hello` in **Message** and click **Send request**.

![Studio sends Hello to shop-bot using shop-web and shows the pickup reply and selected greet rule](images/shop-result.png)

You should see **HTTP 200** and **Your order is ready for pickup.** The form makes a real local Chat Completions request. It uses the selected key’s permissions, rate limits and simulated balance. Click the row and open **Decision** to see `greet`.

Try a change to learn which part controls the result.

| Change just this | Expected result | Why |
| --- | --- | --- |
| Type `hello` in lowercase | HTTP 409 | The rule requires an exact match. |
| Choose `demo-a` with `shop-web` | HTTP 404 | The key can see only `shop-bot`. |
| Change the reply in the editor without activating | Old answer | Live requests use the last activated rules. |
| Start a new server and reuse the old key | HTTP 401 | Keys belong to one running server. |

### Save your work

The running catalog and scenario live in memory. Export both before stopping. In **Models** click **Export draft** and save `catalog.json`. In **Scenarios** open **JSON → Export source** and save `scenario.json`. Keep both in a private project folder. From that folder, start again with the saved files.

```sh
antigem-mock ui --catalog catalog.json --scenario scenario.json
```

Create a fresh test key, then check the address under **Providers**. To use the same data port on each start, add `--port 8080`. For phone access also add `--host 0.0.0.0`.

### Build the same chat from a terminal

Prefer files and commands? Start in a fresh private folder with no running personal session. This Bash example defines one model and one rule. It writes two new JSON files and starts the mock.

```bash
cat > catalog.json <<'JSON'
{
  "schema": "antigem.catalog/v1",
  "models": [
    {"provider":"openai","id":"shop-bot","context":32768,"output":2048,"stream":true}
  ]
}
JSON
cat > scenario.json <<'JSON'
{
  "schema":"antigem.rules/v1", "id":"shop", "revision":1, "on_miss":"fail",
  "rules":[{
    "id":"greet", "priority":100,
    "when":{"all":[
      {"field":"model","eq":"shop-bot"},
      {"field":"last_user.text","eq":"Hello"}
    ]},
    "actions":[{"text":"Your order is ready for pickup."},{"finish":"stop"}]
  }]
}
JSON
antigem-mock ui --catalog catalog.json --scenario scenario.json
```

In a second terminal list the models, then simulate a chat. The `api` command uses the session’s default test key. The simpler `ask` shortcut always addresses `demo-a`, which this one-model catalog leaves out.

```sh
antigem-mock api GET /openai/v1/models
antigem-mock api POST /openai/v1/chat/completions '{"model":"shop-bot","messages":[{"role":"user","content":"Hello"}]}'
```

To give your app its own key, use this command in a private terminal. Copy just the `test` value to your app. Keep it out of screenshots and logs.

```sh
antigem-mock api POST /control/v1/keys '{"label":"shop-web","provider":"openai","ttl_seconds":3600,"scopes":["models","generate"],"models":["shop-bot"]}'
```

Use the [curl example](#send-a-chat-from-curl) to try that restricted key. For a second reply, duplicate the `greet` rule, assign a unique ID, change the expected message and text, then run `antigem-mock validate scenario.json` before starting with that file.

## Use a phone on the same Wi-Fi

Run the simulator on the computer. Run [AntiGem](https://github.com/antigem/antigem) or another chat app on the phone. You only need to install AntiGem API Mock on the computer for this setup.

1. Connect both devices to the same trusted private network. Start a new server on the PC.

   ```sh
   antigem-mock ui --host 0.0.0.0 --port 8080
   ```

2. Open **Studio** on the PC. Under **Test keys**, [issue a key](#give-your-app-a-test-key) for `openai` with **models** and **generate**. For simple chat allow `demo-a`. For an agent that sends tool definitions allow `demo-b`. If you followed the shop tutorial on this server, allow `shop-bot` instead.
3. Find the computer’s Wi-Fi IPv4 address in network settings. On Windows use `ipconfig` and look under Wi-Fi. On Linux use `ip -4 addr`. On macOS open **System Settings → Wi-Fi → Details → TCP/IP**.
4. In Studio, open **Providers → OpenAI · Chat Completions**. Under **App location** choose **Phone on the same Wi-Fi**. Enter the PC’s private IPv4 address. Copy the resulting **Base URL**.

![Studio builds a phone provider URL from the computer’s private IPv4 address and active port](images/phone-provider.png)

For example, a PC at `192.168.50.8` and port `8080` uses the following settings. Replace the example address with yours. The port in the screenshot was selected automatically.

| Phone app field | Value for the fresh demo |
| --- | --- |
| Provider | OpenAI-compatible, Chat Completions |
| Base URL | `http://192.168.50.8:8080/openai/v1` |
| API key | The new test key you copied |
| Model ID | `demo-a` |
| Chat message | `Hello` |

### In AntiGem for Android

In builds with OpenCode, open **Settings → Agents → OpenCode → Providers → Manual**. Add an OpenAI-compatible provider with the settings above. Fetch its models or enter the model ID manually, connect, then select it in a new test chat. Open **Requests** on the PC and send `Hello` from the phone.

**Using an agent that sends tools?** In the built-in demo, allow `demo-b` on the key and choose `demo-b` in the app. That model accepts tool definitions. We tested streaming with a synthetic tool offer over a simulated LAN. The on-device AntiGem steps follow its published settings guide and still need a physical phone test.

The [AntiGem app guide](https://github.com/antigem/antigem/blob/main/app-guide/README.md) lists menu paths by release. Some builds call the action **Add a custom provider**. Other agents may use a different protocol or add tools and generation options. Start with text chat in an isolated test project. Disable external tools, fallbacks and automatic retries while checking the first message. See [supported request fields](inspection.md) if the client adds an unsupported option.

### If the phone cannot connect

- Open `http://192.168.50.8:8080/health` in the phone browser with your PC’s real address. A JSON response containing `"ready":true` confirms the network path. Once that works, check the key, model and base URL in the chat app.
- `0.0.0.0` is the PC’s listen address. `127.0.0.1` on a phone points to the phone itself. Use the PC’s Wi-Fi address in the app. Give a **base URL** field the path ending in `/openai/v1`. Only a field asking for the full endpoint needs `/chat/completions` too.
- Check guest Wi-Fi isolation, VPN routing and the computer’s firewall. If needed, allow only the data port from the phone on the private network. An app that requires HTTPS or browser cross-origin access may refuse a direct HTTP connection.
- Studio and its control port stay on the PC. Only the provider routes and health check are reachable from private or link-local IPv4 peers. Test keys and messages travel over plain HTTP. Use synthetic data, avoid port forwarding, and press Ctrl+C when finished. Omit `--host` for computer-only access.

## Choose a starting point

The remaining chapters are independent recipes. Start fresh with the original demo before trying them. Examples assume `antigem-mock` on PATH. Use `.\antigem-mock.exe` in a Windows download folder. Commands using `>` overwrite files with the same name.

| Goal | Command | Result |
| --- | --- | --- |
| Try demo chat | `antigem-mock ui` | Studio opens a personal workspace with sample rules. |
| Use a shared computer | `antigem-mock ui --require-key` | Choose the printed credential file to open Studio. |
| Start a second instance | `antigem-mock ui --ready second.json` | Target this one with `antigem-mock ask second.json Hello`. |
| Serve only reviewed rules | `antigem-mock serve --scenario hello.json --ready ready.json` | Use your rules with explicit automation files. |
| Start empty | `antigem-mock serve` | Generation needs an active scenario. |
| Work offline | `antigem-mock docs list` | Read docs, validate rules, replay packs or run tests. |
| Give an AI assistant the handbook | `antigem-mock mcp --stdio --docs` | Wait for MCP requests on stdin. |

For a read-only tour, choose **Explore sample traffic** on the locked screen. **Exit** takes you back.

![Read-only sample workspace showing the request list and an inspector for the selected stream](images/sample.png)

## Read a request

Start `antigem-mock ui`, open the printed **Studio** address and keep the service running. Send each of these commands separately from a second terminal.

```sh
antigem-mock ask Hello --json
antigem-mock ask Throttle
antigem-mock ask Throttle
antigem-mock ask Incomplete --json
```

| In Studio | What to look for | Terminal equivalent |
| --- | --- | --- |
| **Requests → All** | Method, status, duration and output state | `antigem-mock api GET /control/v1/requests` |
| Select a row → **Summary** | Rule, status, bytes and frames | `antigem-mock api GET /control/v1/requests/1` for request 1 |
| **Input → Decision** | The winner and the conditions it matched | [Explain the request](#write-a-rule) |
| **Timeline** | Where a stream stopped | [Inspect the raw stream](#take-over-a-reply) |
| **Overview** | Project revision, catalog and service clock | `antigem-mock api GET /control/v1/workspace` |
| **Settings → Provider clock** | Paused state, revision and pending waits | `antigem-mock api GET /control/v1/clock` |

![Live requests with completed streams and a 429 response](images/traffic.png)

**Throttle** alternates between a rate-limit response and success for the same key. The first exits 1 on purpose. **Incomplete** ends because of a length limit. Compare `finish_reason` with the greeting, which ends normally. Select **Errors** to include broken streams even when HTTP headers already said 200. **Pause** freezes the inspector while traffic continues. **Follow latest** returns to the newest row.

The server retains a bounded window of request metadata. Read [inspection](inspection.md) and [capture controls](dashboard.md#opt-in-to-synthetic-text) before using synthetic text capture. **Lock** ends automatic access for this instance. See [personal and shared sessions](dashboard.md#connect-without-sharing-the-owner-key). To stop the process, use Ctrl+C or [shut down from the CLI](#stop-and-recover).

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

To test the live catalog and key, start a fresh `ui` session, restore the original `request.json` with `Hello` and send it to the current server.

```sh
antigem-mock api POST /openai/v1/explain @request.json
antigem-mock api POST /openai/v1/chat/completions @request.json
```

Use `@FILE` for JSON from disk or `-` to read stdin. In PowerShell, quote an argument such as `'@request.json'`. For JSON files use UTF-8 without a byte order mark. See [matching](matching.md), [templates](templates.md), [generators](generators.md) and [authoring](authoring.md).

## Connect your own app

Open **Providers**, choose the chat format your client uses and select your model. Copy the **Base URL**. Your client uses this address for messages, even if the Studio tab is closed. Keep the server terminal open.

![Choosing Chat Completions and shop-bot in Providers, with a copyable base URL and Python example](images/connect-app.png)

| Client setting | Shop tutorial | Fresh demo |
| --- | --- | --- |
| Provider | OpenAI-compatible Chat Completions | OpenAI-compatible Chat Completions |
| Base URL | Displayed URL ending in `/openai/v1` | Displayed URL ending in `/openai/v1` |
| API key | Value issued for `shop-web` | [Issue a key](#give-your-app-a-test-key) with access to `demo-a` |
| Model | `shop-bot` | `demo-a` |
| First message | `Hello` | `Hello` |
| Expected response | **Your order is ready for pickup.** | **Hello, local client! 🌲** |

For other clients choose **Messages** for Anthropic or **GenerateContent** for Gemini. Select the matching provider when you create the model and its key. Copy the corresponding Python example and replace `TEST_KEY` locally. See [base paths and versions](profiles.md#pick-a-protocol).

Use a disposable project and a separate test profile. Disable remote fallbacks, telemetry, plugins and real tools. Set automatic retries to zero to see individual attempts. The simulator never forwards a miss to a real model. An agent on the other end may still run tools.

### Send a chat from curl

Run this in Bash after the shop tutorial. Paste the base URL when prompted, then paste the **test** key. The key prompt hides what you type. The command appends `/chat/completions` to the base URL.

```bash
read -r -p 'Base URL from Providers > ' BASE_URL
read -r -s -p 'Test key > ' TEST_KEY
printf '\n'
printf 'Authorization: Bearer %s\n' "$TEST_KEY" |
  curl -sS --noproxy '*' --header @- --header 'Content-Type: application/json' \
    --data '{"model":"shop-bot","messages":[{"role":"user","content":"Hello"}]}' \
    "$BASE_URL/chat/completions"
unset TEST_KEY
```

Read `choices[0].message.content` in the JSON. To see the text arrive in chunks, add `"stream":true,` just before `"model"` and pass `-N` to curl. For the fresh demo use `demo-a` and a key that allows it.

### Automate the demo in Python

For a script that owns both the server and client, start `antigem-mock ui --ready ready.json` in a private folder. Run the following Python from that same folder. It reads the temporary default test key without a prompt. Only the server and your own trusted local automation should have access to the file.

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
antigem-mock api POST /openai/v1/chat/completions @stream.json
```

The preview sends partial content and closes before the normal terminator. The command can report a transfer failure after printing bytes. Check that your client marks the response incomplete and offers a retry. Change `Interrupt` to `Hello` to compare a complete stream.

For a hands-on test, switch **Manual queue** to **Manual**, set a 45-second wait and a 25-second lease, then apply routing. Repeat the command with `Hello`. Claim the waiting request and add two text chunks. Choose **Preview exact events** and **Send one event**. Edit a pending chunk, then choose **Play** or **End early**. Restore **Automatic** when finished.

![Manual queue with a claimed request, event preview, Play, Send one event and End early controls](images/compose-stream.png)

To automate timing, export `antigem-mock example slow-stream.yaml > slow-stream.yaml` and start another instance with `antigem-mock ui --scenario slow-stream.yaml --ready slow.json`. Send the same stream with `antigem-mock api slow.json POST /openai/v1/chat/completions @stream.json`. See [manual leases](manual.md), [stream scheduling](streaming.md), [timeline](timeline.md) and [the visual editor](stream-editor.md).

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

Press Ctrl+C in the server terminal or run the following command for the personal session. Add your ready filename after `api` if you supplied `--ready`.

```sh
antigem-mock api POST /control/v1/shutdown
```

| Symptom | Action |
| --- | --- |
| The phone cannot connect | [Check the health URL](#if-the-phone-cannot-connect) before changing the model or key. |
| Studio asks for a file | Check for `--require-key` or a previous **Lock**. Choose this instance’s credential file, or start a fresh `ui` session. |
| HTTP 400 | Inspect the failed field. If your app offers tools, use `demo-b` or enable **tools** in your own model and activate the catalog. |
| HTTP 401 or 403 | Issue a fresh test key with the right provider and **generate** permission. Use **models** for discovery. |
| HTTP 404 | Check the URL path, active catalog, model ID and key restrictions. |
| HTTP 409 | Open **Decision** and compare your last message and model with the active rule. |
| HTTP 429 | Check the scripted reply and **Test keys → Quota & pricing** before retrying. |
| Multiple local sessions | Pass the specific ready path after `ask` or `api`. Stop unused servers. After a crash remove only files from confirmed stopped instances. |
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
