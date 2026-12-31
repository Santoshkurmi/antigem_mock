# Local service guide

[Home](../README.md) · [Replay](replay.md) · [Isolation](safety.md)

For an isolated service selection with its own HTTP fixture scope, see [service projects](services.md).

## Standalone commands

Run `antigem-mock ui` for a [ready-to-use chat demo](quick_start.md). The single binary serves Studio at **control** and the mock AI providers at **data**. On a personal computer, open the Studio URL and press **Send request**. Run `antigem-mock ask Hello` or `antigem-mock api GET /control/v1/workspace` in a second terminal.

- Personal `ui` creates unique private session files in `~/.antigem_mock` (`%USERPROFILE%\.antigem_mock` on Windows). The CLI can find one default session. For concurrent instances or scripts, use `ui --ready ready.json` and `ask ready.json Hello`. Explicit paths are relative to the server's working directory.
- Use `antigem-mock serve --ready ready.json --scenario RULES` for a reviewed file. Without `--ready` this command prints the connection record and uses the temporary directory for its default credentials. The optional ready file contains the same JSON as stdout. Keep both files private. Windows uses whoami and icacls to restrict each new handoff before writing its contents.
- Use `--require-key` on shared devices. A personal session trusts other processes on the computer. See [browser access](dashboard.md#connect-without-sharing-the-owner-key).
- For a phone on a trusted LAN use `antigem-mock ui --host 0.0.0.0 --port 8080`. Only the provider listener binds to all IPv4 interfaces. Studio, owner controls, CLI calls and local helpers use `127.0.0.1`. The server checks the HTTP Host against the destination address accepted on the socket. [Configure the phone](user_guide.md#use-a-phone-on-the-same-wi-fi).

## Start and stop on Linux

Build with default features and the [prepared cache](replay.md#run-a-turn). The default is local HTTP on IPv4 loopback. A new server has new credentials. This is a development peer for synthetic data.

```sh
cargo run --locked --offline --release -- serve
```

The single readiness line contains `ready`, `instance`, `data` and `control` URLs, `allow_query_key` and a `credentials` file path. Ports are picked by the OS. Use `--port 8080` or `--control-port 8081` to request a specific local port. An occupied port aborts startup. [Responses history](responses.md#private-opt-in-history) and [Gemini storage](gemini.md#interactions) can be disabled with `--response-ttl 0`. The two accepted `--host` values are `127.0.0.1` (default) and `0.0.0.0`. The ready record always uses loopback URLs for local automation.

The process creates a new private file with mode 0600 on a normal Unix umask. Set `--credentials NEW_FILE` to choose a trusted location. The file contains the instance ID, a numeric key ID and the independent `test` and `owner` tokens. Never give this file to an application. Copy only the test value to an isolated test client. Do not paste real keys into the simulator. Avoid synced directories and untrusted temporary directories. An existing file cannot be overwritten.

Press Ctrl+C, send SIGTERM or request shutdown via the owner API. The server closes both listeners, permits a one-second drain, cancels unresolved connections and attempts to remove its file. SIGKILL, a crash or a permissions change can leave a private file behind. Old keys do not survive restart. Remove only a file you know belongs to the stopped process.

The bare `serve` example is enough for health and authentication. Generation needs an active scenario. For the greeting and SDK tutorial, append `--scenario examples/preview.yaml` at startup. To also serve the inspector use the [Studio startup instructions](preview.md#start). [Troubleshooting](preview.md#troubleshooting-a-first-run) covers incorrect ports, credentials and missing rules.

## Try a check from a second terminal

With a personal `ui` session use `antigem-mock api GET /openai/v1/models` to see the available models. For a working chat, run `antigem-mock ask Hello`. The following lower-level example also works with the server-only build.

This sample takes the printed data port and private file path on stdin. It keeps tokens out of command-line arguments. Run with a local Python 3 interpreter while the server is active.

```python
import http.client, json, pathlib
port = int(input("Data port? "))
keys = json.loads(pathlib.Path(input("Credential file? ")).read_text())
client = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
client.request("GET", "/openai/v1/check",
               headers={"Authorization": "Bearer " + keys["test"]})
print(client.getresponse().read().decode())
client.close()
```

Expect key ID 1 and provider `openai`. The check endpoint tests authentication. It never calls a model. The process makes no network requests of its own.

## Data and owner routes

In Studio builds, `POST /control/v1/local-session` negotiates the same-origin browser session. It returns no session when locked or started with `--require-key`. Owner-only `POST /control/v1/lock-studio` disables automatic sign-in and invalidates the browser token for this process. The independent CLI owner key continues working.

The owner form uses `POST /control/v1/try-chat` with `{"key_id":1,"model":"demo-a","prompt":"Hello"}`. The server resolves a current key in memory and sends a single local non-streaming request. The outer response reports the model’s status, text, finish reason and problem code. Use a provider client for streaming, custom headers or other model families.

The [MCP peer](mcp.md#connect-over-http) uses `/mcp` on the data listener and `/control/v1/mcp` on the owner listener. It starts disabled. The `mcp` scope is independent of general tool dispatch.

[Virtual projects](projects.md#local-project-protocol) use `/tools/v1/project` for data and `/control/v1/projects` for owner operations.

[Tool discovery and dispatch](toolbox.md#data-peer) use the data listener. Restricted grants require the `tools` scope for this peer. Inventory changes, approval and reconciliation are separate [owner operations](toolbox.md#owner-api).

[Recording and replay controls](packs.md#local-control-and-isolation) live at `/control/v1/packs`. Mark individual provider requests with `x-mock-synthetic: true` only for invented, shareable data. Capture remains off until the owner opens a window.

Both listeners return the instance identity at `GET /health`. Provider data routes require exactly one test credential. The optional [synthetic issuer](oauth.md) has a separate form-based exchange. Scope is checked before processing and again after a body read. A wrong, expired or revoked token returns 401. A provider scope mismatch returns 403.

| Data GET | Credential |
| --- | --- |
| `/openai/v1/check` | Authorization bearer |
| `/anthropic/v1/check` | x-api-key or bearer |
| `/gemini/v1beta/check` | x-goog-api-key, or a single key query parameter only with explicit `--allow-query-key` |

Query credentials may leak through a client URL or log. Use header mode whenever possible. Owner credentials work only as bearer tokens on the control listener. There are no shared cookies, redirects, cross-origin permissions, remote callbacks or automatic upstream requests. Use the printed numeric authority exactly, including its port. A supplied Origin must match the target origin.

| Owner operation | Contract |
| --- | --- |
| GET `/control/v1/capabilities` | Active instance, offline flag, enabled features and query-key policy |
| GET `/control/v1/metrics` | Request, rejection and connection timeout counts. No prompts, paths, headers or credentials. |
| GET `/control/v1/keys` | Active key IDs and scopes without secrets |
| GET or POST `/control/v1/ledger` | [Virtual accounts](accounts.md), quota groups, usage and reconciliation |
| GET or POST `/control/v1/oauth` | [Issuer fixtures](oauth.md), synthetic clients and device decisions |
| POST `/control/v1/keys` | Send `{"ttl_seconds":60,"provider":"openai"}`. Result 201 includes the new test token and numeric ID. Omit provider for all three namespaces. |
| DELETE `/control/v1/keys/{id}` | Revoke one test key, including the initial key. Unknown ID returns 404. |
| POST `/control/v1/shutdown` | Send an empty JSON object, expect 202 and closure of both listeners. |

Use `Content-Type: application/json` on POST. A key expires after 1–86,400 seconds by monotonic time. The bootstrap test key lasts 24 hours. The owner key lasts only for this instance. Up to 128 live test keys are kept in memory.

**Limits.** HTTP/1, one request per connection, 32 data and four independent control connection slots, one OS listen backlog per socket. 64 header fields and 16 KiB of parsed request head. Four seconds for headers, three seconds for the body and a default 60 seconds for the entire connection. The data connection deadline can be changed with `--connection-timeout SECONDS` (1–3,600). See [large generation](generators.md) for independent output limits. Provider data, [scenario](rules.md), [catalog](catalog.md), fault policy, identity preview, manual command, editor, graph, stream project and ledger request bodies are limited to 1 MiB. Other control bodies and issuer forms use 8 KiB. Compressed bodies, trailers, upgrades, duplicate credentials and nonlocal origins are rejected. Limits may close a connection before an oversized upload completes. The operating system and HTTP library may terminate malformed or stalled requests without a JSON response.

**Scope.** A same-user process may read the credential file. A personal Studio session also trusts local processes. Keep untrusted clients and workers isolated. The optional phone listener is for a trusted private network. Avoid public or shared deployments. [Network and session details](safety.md#personal-computers-and-phones)
