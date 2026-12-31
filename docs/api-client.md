# Send HTTP requests and WebSocket messages

[API Studio](api-studio.md) · [Approved development targets](client-targets.md) · [Collections](collections.md) · [API suites](service-suites.md) · [Inventory example](../examples/services.json) · [Realtime example](service-sockets.md) · [Wire checks](../checks/service_client.py) · [Browser walkthrough](../studio/client.mjs)

## First response

1. Start a Studio build with `antigem-mock ui --services`. Use a private local computer and synthetic inputs.
2. In **API Studio** choose **Inventory**, then **Use template**, **Review changes** and **Activate**.
3. Select **API Client**. The endpoint selector loads examples from the active project. Select the inventory GET route. The path parameter id is p2 and the region is north.
4. Click **Preview**. Check the data host and the resolved path ending in `/items/p2?region=north`. Preview validates and masks the request without connecting to the target.
5. Enable **Keep response for comparison** and choose **Send**. Expect HTTP 200 and a body containing item p2 and available true. Change id to p7 and send again. Pin the first result and compare the second. The body differs. Changing region to south produces a local miss.
6. Open **Timing** for elapsed connection, header, first body and total times. **Raw** shows the UTF-8 text even for malformed JSON. Use **Base64** for original binary bytes. HTML is displayed as text.

Use **Clear and stop** to cancel client activity and empty the current client history without stopping the service. Canceling a transfer cannot roll back a committed request. Check application state or [its receipt](service-data.md) before sending a write again. An uncertain write receives no automatic retry.

## Build a request

| Editor | Data |
| --- | --- |
| URL | A service path beginning with `/services/v1/` addresses this simulator's data port. A full local HTTP or WS URL must match a permitted port. A query string can be supplied directly or via Params. |
| Params | Use `{id}` for a path field. Values are encoded once. Ordered query, form and ordinary header rows allow repetitions. |
| Variables | Use `{{name}}` in a value, URL path or body string. Missing names and recursive values are rejected. Variables are ordinary synthetic strings. Enter credentials only under Auth or Cookies. |
| Headers | Set ordinary request headers here. Use the body type to set Content-Type. Cookie values are masked. This client has no ambient browser cookies. |
| Auth | Leave the test key ID blank to use service-only key 1 on the simulator. Optionally supply synthetic Basic, bearer or X-API-Key application credentials. The host attaches its own service grant separately. |
| Body | POST, PUT, PATCH and DELETE support JSON, text, raw with a media type, URL-encoded form fields, binary and multipart parts. Choose a file explicitly or paste base64. A raw body with media type application/json can test malformed JSON. GET, HEAD and OPTIONS accept an empty body. |
| History | Recent status, sizes and duration. Kept bodies can be reopened or compared byte by byte. The default response body is consumed once. The client never writes this history to Git or the service database. |

## CLI and assistant

Start the server with `--services --ready ready.json` and activate the same inventory example. From the private working directory, run the preview and send commands below. Use the returned ID for subsequent commands.

```sh
antigem-mock api ready.json POST /control/v1/service-client '{"action":"client_preview","request":{"method":"GET","url":"/services/v1/inventory/items/{id}","path":{"id":"p2"},"query":[["region","north"]]}}'
antigem-mock api ready.json POST /control/v1/service-client '{"action":"client_send","request":{"method":"GET","url":"/services/v1/inventory/items/p2?region=north"}}'
antigem-mock api ready.json POST /control/v1/service-client '{"action":"client_result","id":1}'
```

A pending result reports byte and chunk progress. Poll until the state changes. Successful transport has state complete even when the HTTP status is an application error. Inspect both. A body may be withheld if it contains credential fields or reflects submitted secrets. The response includes the number of bytes inspected, the first 64 chunk sizes, elapsed microseconds from the start and selected response headers. The cookie list contains names. Application response content is untrusted.

Use stdin or a private file for structured requests. This form example supplies repeated fields and an encoded variable.

```json
{
  "action":"client_preview",
  "request":{
    "method":"POST","url":"/services/v1/catalog/search",
    "variables":{"shade":"blue & gold"},
    "headers":[["X-Client-Locale","en"]],
    "body":{"kind":"form","fields":[["tag","{{shade}}"],["tag","woven"]]}
  }
}
```

Other body kinds are empty, text or json with value, raw with media and value, binary with media and base64, and multipart with parts. Each part needs name and exactly one of value or base64. Filename and media are optional. Use an auth object with kind none, basic with username and password, or bearer or api_key with value. Set timeout_ms or keep at request level. The [independent client fixtures](../checks/service_client.py) exercise each transport path.

Start the trusted [operator](api-studio.md#let-an-assistant-design-the-service) with `--projects` for preview and history. Add `--write` to send and manage calls. The MCP tool name is the corresponding action prefixed with `service_`. Supply the remaining fields as arguments. For named delegates, read grants list private metadata, test grants preview, and state grants manage calls. Each delegate generation has separate activity, sockets and history. The privileged owner CLI, Studio and direct owner MCP share one client. A reviewed delegate presents a digest and masked summary for one approval. Replacing or revoking a grant retires its client.

| Action | Parameters |
| --- | --- |
| client_preview, client_send | request |
| client_result, client_cancel | id |
| client_history, client_clear | No arguments |
| client_compare | first and second kept result IDs |
| client_ws_preview, client_ws_open | protocol and a GET request |
| client_ws_state | id, optional direction in or out and substring filter |
| client_ws_send | id and either text or base64 |
| client_ws_pause | id and paused boolean |
| client_ws_close, client_ws_reconnect | id. Reconnect optionally takes resume true. Use the returned new ID. |
| client_ws_assert | id and one of contains, equals for JSON or base64 for bytes. Optional after restricts the search to later frame IDs. |

## Socket console

Activate **WebSocket rooms** and open **WebSocket** in API Client. Connect to `/services/v1/updates/events` with subprotocol `shop-v1`. Send hello and check for welcome. Select Base64 to send bytes. **Pause incoming** pauses polling the socket while the service still enforces its flow control limits. Filter by direction or content. Assertions inspect retained incoming messages.

Use **Use subscription** and send the resulting message. Send this publication and inspect the event sequence.

```json
{"op":"publish","id":"one","room":"orders","event":"status","data":{"state":"paid"}}
```

Disconnect before sending an acknowledgment and choose **Resume session**. The server replays the unacknowledged event with its original ID. Send `{"op":"ack","sequence":1}` if the sequence was 1. The console advances its cursor on an acknowledgment reply. **Reconnect** opens a new session. If a cursor expires, reconnect and refresh state. See [service delivery rules](service-sockets.md#delivery-and-reconnect).

## Scope and limits

This profile uses HTTP/1.1 and, in realtime builds, WebSocket version 13 with one application subprotocol. The optional startup flag `--client-peer PORT` pins one extra **trusted disposable test peer** on numeric IPv4 loopback for the owner. It requires service mode, turns off automatic Studio login and excludes both simulator ports. This peer permits one-time HTTP results. Add the separate startup flag `--client-peer-capture` to enable kept bodies and WebSocket inspection for that peer. Start the peer first and stop this server before releasing that port. Port selection alone cannot authenticate a replacement listener. Never point it at a personal or production service. There is no DNS, proxy inheritance, redirect following or upstream fallback. Simulator route handling cannot start the client.

Each client admits eight HTTP transfers, 24 recent results, eight retained socket sessions and 16 queued socket controls per session. HTTP request and response bodies are bounded at 256 KiB each. Transfers report interruption, truncation, unsupported trailers or a chunk limit at 8,192. Text substitutions and individual raw text values are limited to 64 KiB. The timeout range is 20–60,000 ms with a five-second default. Socket messages have a 16 KiB limit and the visible window holds up to 32 messages or 192 KiB of encoded records. A socket expires after one real hour or earlier under the service's policy. Private handshake data remains in memory for reconnect until clear, eviction, grant retirement or process exit. Use synthetic data. The masking rules cannot detect arbitrary encoded secrets.
