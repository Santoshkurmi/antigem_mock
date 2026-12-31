# Local MCP peer

[Studio](dashboard.md) · [Example policy](../examples/mcp.json) · [Tool registry](toolbox.md) · [Virtual files](projects.md) · [Method ledger](#method-ledger)

Test an MCP client over stdio or Streamable HTTP. The server implements two explicit profiles. [2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/changelog) uses request metadata and discovery. [2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) uses an initialization handshake. These are scoped implementations. Use the [ledger](#method-ledger) to distinguish executable client coverage from optional features.

To design and activate HTTP fixtures from an assistant, launch the separate [service operator](services.md#mcp-operator). The simulated peer described here has no management permissions.

## Serve the embedded handbook

Run `antigem-mock mcp --stdio --docs` for the built-in sample with the 2025-11-25 handshake. Append `--docs` to an explicit stdio profile to enable resources there too, for example `antigem-mock mcp --stdio --revision 2026-07-28 --sample --docs`. The sample returns up to 32 entries per page in this mode. Follow the opaque next cursor in `resources/list`. Read exact paths such as `mock://docs/README.md` or `mock://docs/docs/user_guide.md`. Unknown paths fail. No arbitrary filesystem access is granted. See [client configuration](user_guide.md#connect-an-ai-client). The HTTP peer and ordinary stdio profile still expose their configured fixtures.

## Try a local process

Build the [offline server](server.md). A client can launch either of these commands directly. Stdio needs no URL, TCP listener, owner key or provider credential. It reads one UTF-8 JSON-RPC object per line and reserves stdout for protocol messages.

```sh
target/release/antigem-mock mcp --stdio --revision 2026-07-28 --sample
target/release/antigem-mock mcp --stdio --revision 2025-11-25 --sample
```

The sample runs as actor `developer` in run `demo` under process-local identity 1. It loads the [synthetic tools](../examples/toolbox.json) and [virtual tree](../examples/project.json). Only permitted read handlers are offered on this transport. To customize them, replace `--sample` with `--config FILE`. The JSON file must contain `schema` set to `antigem.mcp/v1`, `run`, `actor`, `policy` with the selected revision, `inventory` at revision 1 and optionally `project`. Embed the objects directly. Paths and remote includes are unsupported.

A current-revision discovery request looks like this.

```json
{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{},"io.modelcontextprotocol/clientInfo":{"name":"example","version":"1"}}}}
```

For the session revision, send these lines in order, waiting for the initialization result before sending `notifications/initialized`.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"example","version":"1"},"capabilities":{}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_note","arguments":{"id":12}}}
```

## Connect over HTTP

1. Launch the [owner dashboard](preview.md#start). The MCP endpoint starts disabled. In **Tool registry**, load and install the sample inventory. In **Virtual files**, create the sample project for key 1 with run name `demo`.
2. In **MCP peer**, choose **Load MCP example**. Review the enabled versions, numeric test key IDs, runs, actors, visible tool names and optional capabilities. **Apply MCP policy** activates the chosen revisions. The endpoint uses the data address plus `/mcp`.
3. Use the test bearer only. Restricted keys require `mcp` scope and no provider restriction. Use separate credentials across trust boundaries. Actor and run labels partition a test key's own simulation. They are supplied by the client. Send `x-mock-run: demo` and `x-mock-actor: developer` with the sample. The server validates host, origin, bearer scope and policy separately. Never put credentials in tool arguments.
4. POST JSON with content type `application/json` and an Accept list containing both `application/json` and `text/event-stream`. Read either a single JSON response or SSE messages. A successful notification or client input response returns HTTP 202 with no body.

The [2026 HTTP binding](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http) requires `MCP-Protocol-Version: 2026-07-28` and `Mcp-Method` matching the request method. Include `Mcp-Name` matching `params.name` for `tools/call` and `prompts/get` or `params.uri` for `resources/read`. The peer recognizes the base64 header sentinel for encoded values. Include the version and capabilities in every request's `params._meta`. Supply `io.modelcontextprotocol/logLevel` for request-scoped logs. Results carry a `resultType`, and cacheable lists and reads use private caching with a zero TTL. A closed SSE response cancels a pending operation. The pinned SDK also posts a cancellation notification on subscription closure. The peer accepts this additional scoped signal.

The [2025 HTTP binding](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) returns a new `Mcp-Session-Id` at initialization. Send that opaque header and `MCP-Protocol-Version: 2025-11-25` on subsequent messages. Use GET with SSE accepted to follow changes. DELETE closes the session. All subsequent operations must use the same authenticated identity. A session expires after ten idle minutes or a policy replacement. Reconnect and rediscover after an expired session. Earlier SSE-only transports and older revisions are outside this profile.

## Configure and exercise failures

The owner can GET `/control/v1/mcp` for settings, counts and the last 40 method labels. The trace excludes arguments, result bodies, authorization and session tokens. A viewer or test key cannot control the peer. The same path accepts JSON POST commands.

| Action | Parameters | Effect |
| --- | --- | --- |
| `example` | None | Read the sample without activating it |
| `configure` | `expected` revision and `config` as in the sample | Replace the policy, close old sessions and invalidate outstanding input requests |
| `disable` | `expected` and `version` | Remove that protocol revision. Reconnect remaining MCP clients. Provider routes keep working |
| `templates` | `expected` prompt revision and `templates` | Change prompt bodies without closing active sessions. Each value contains one literal `{topic}` |
| `drop_notification` | None | Suppress the next change event and increment `dropped`. Reconnect and read the lists again |
| `partial_reply` | None | End the next HTTP tool response during its first JSON event, before creating an invocation |

A tool must be visible in the peer policy, match the actor, key and run restrictions in the inventory, and be enabled. The MCP name is the canonical registry name. Client-owned tools are excluded. HTTP writes wait for an exact owner grant in **Tool registry**. A timeout, disconnect, revoked identity or denial stops pending work. A completed operation may still have a receipt if its reply was lost. Reconcile it before attempting another operation.

Page sizes are 1–32 entries. A cursor binds to a list, caller, revision and offset. Reject a stale cursor and start the list again. The `io.antigem/catalog` and `io.antigem/revision` metadata on tool descriptions can be copied into call `_meta` to require exact schema versions. A catalog replacement invalidates stale discovery and unfinished jobs. Resource URIs only select the local guide and accessible entries in that identity's virtual project. Binary resources contain bounded base64 content. No host path, arbitrary URI fetch or disposable real-file job is exposed.

Sampling and elicitation are disabled by default. Enabling them explicitly can cause a connected application to call a real model or prompt a person. Use an isolated stub with no live model credentials or tools. The optional `fixture_sample` and `fixture_ask` operations require matching client capabilities. Input never grants a write. The profile accepts only a small synthetic text sample or an invented form label. It returns a fixed acknowledgment and excludes the answer from the method log.

## Method ledger

The [TypeScript SDK check](../checks/mcp-client/test.mjs) uses `@modelcontextprotocol/client` 2.6.0. It pins the modern revision in the client's negotiation options and separately uses its legacy mode. [Independent raw checks](../checks/mcp.py) drive malformed and concurrent cases. HTTP and stdio coverage refers to the local fixtures on this host. The matrix describes this test profile, with no general interoperability certification.

| Method or event | 2026-07-28 | 2025-11-25 | Evidence and limits |
| --- | --- | --- | --- |
| `server/discover` | Implemented | Outside revision | SDK on both transports. Raw wrong version and header mismatch |
| `initialize`, `notifications/initialized` | Outside revision | Implemented | SDK on both. Raw not-ready, duplicate ID, cross-actor session and DELETE |
| `ping` | Outside revision | Implemented | SDK on both legacy transports. Current HTTP unknown-method response |
| `tools/list` | Implemented | Implemented | SDK on both. Raw pagination, visibility and stale cursor after schema change |
| `tools/call` | Implemented | Implemented | SDK read and hosted results on both. Raw approval, malformed input, disconnect, unknown tool, partial SSE and changed grant |
| `resources/list`, `resources/templates/list` | Implemented | Implemented | SDK on both. One virtual path template, scoped tree, no external URI resolution |
| `resources/read` | Implemented | Implemented | SDK text and binary on both. Raw unknown path and header mismatch |
| `prompts/list`, `prompts/get` | Implemented | Implemented | SDK on both. One required `topic` argument per template |
| `subscriptions/listen`, `notifications/subscriptions/acknowledged` | Implemented | Outside revision | SDK listens on both modern transports. Raw HTTP exercises change filters, acknowledgments and reconnect |
| `resources/subscribe`, `resources/unsubscribe` | Outside revision | Implemented | SDK on both legacy transports. HTTP GET change stream |
| `notifications/tools/list_changed`, `notifications/prompts/list_changed`, `notifications/resources/list_changed`, `notifications/resources/updated` | Filtered stream | Session subscription | Live change delivery tested over HTTP while a request is pending. Stdio fixtures are static |
| `notifications/progress` and `notifications/cancelled` | Request metadata and stream close, stdio notification | Progress token and cancellation notification | SDK progress on all four combinations. Raw concurrent ID, disconnect and cancellation |
| `logging/setLevel`, `notifications/message` | Per-request level only | Session setting | Raw HTTP. Fixed info messages without argument content |
| `sampling/createMessage` | Embedded input request | Correlated reverse request | Raw modern HTTP with test-only response, stale state, missing capability and upload bound |
| `elicitation/create` | Embedded input request | Correlated reverse request | Raw legacy HTTP with form stub, response ID mismatch, duplicate and oversized result. No URL flow |
| `completion/complete`, roots, tasks and extensions | Unsupported | Unsupported | Not advertised. Unknown requests receive a structured error |

The [subscription pattern](https://modelcontextprotocol.io/specification/2026-07-28/basic/patterns/subscriptions) acknowledges requested filters and tags change events with the subscription ID. Subscriptions run for up to 45 seconds. Reconnect after closure and obtain a fresh list. No replay of missed changes is implied. A modern client continues input-required results on a fresh request ID with the opaque `requestState` and `inputResponses`. States are single-use, scoped and expire after 20 seconds. The session revision places a reverse JSON-RPC request on the existing response stream instead.

The service accepts a single JSON-RPC object at a time, at most 256 KiB per message and 8 KiB for a client input response. There are up to 64 active streaming requests, 64 sessions, 1,024 IDs per legacy session and 64 pending inputs. A waiting tool has a 20-second wall deadline. Session IDs, credentials and progress tokens are separate. An unsupported method or malformed parameter returns a JSON-RPC error. A known tool reporting failure returns a tool result with `isError`.

## Verify locally

Prepare the test-only modules once with `pnpm --dir checks/mcp-client install --frozen-lockfile --ignore-scripts`. Include `--offline` when the pinned packages are already cached. The [full offline check](replay.md#reproduce-the-linux-gate) verifies the package inventory and executes the raw client and the independent SDK inside a private network namespace. The MCP client package is absent from the application bundle and server dependencies.
