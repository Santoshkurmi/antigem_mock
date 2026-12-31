# Inspect a running simulation

[Startup](preview.md#start) · [Raw inputs](inspection.md) · [Run a long script](conversations.md) · [Design](studio.md)

Start `antigem-mock ui` for [chat with the demo model](quick_start.md). From source, launch Studio with `pnpm --dir studio start`. From an unpacked Studio archive, follow [Start Studio](../release/PACKAGE.md#start-studio). Open the printed **control** URL. The **data** URL is for the application you are testing. Both listeners default to numeric IPv4 loopback. The [phone option](user_guide.md#use-a-phone-on-the-same-wi-fi) changes only the provider listener. The SolidJS and TypeScript application uses no external fonts, scripts, telemetry or hosted editor.

## Connect without sharing the owner key

- On a trusted personal computer, Studio connects automatically. It asks the control listener for a temporary browser session. The browser never needs the CLI owner file in this mode. In **Requests**, select an OpenAI model and a test key by label. **Send request** sends a single text chat to the local provider and records it in the same list as external client traffic.
- On a shared computer start with `--require-key`. Choose the small credential file from the current instance. The browser reads it locally and sends just the owner or viewer value to the control listener. A data key cannot log in.
- For a teammate at the same isolated test machine, open **Settings → Create viewer key**. Creating a viewer stops new automatic logins for this server. Protect the resulting value as a temporary credential. It is visible once for up to one minute. A viewer has read-only access to workspace status, redacted request summaries and details, and the event feed. They cannot inspect sensitive text, issue keys, change profiles, pause the clock or stop the service.
- **Explore sample traffic** opens a static example. This mode uses a labeled synthetic dataset and never contacts a provider.
- **Lock** closes the feed, clears displayed content and drops the in-memory credential. Local and session storage are unused. Locking a personal session disables automatic access for this server and invalidates the browser token across tabs. The service keeps running. Reconnect with the current credential file or start a fresh session. Revoke a viewer in Settings to close its live feed too.

![Locked Studio screen for shared computers with the file picker, key field and sample tour](images/welcome.jpg)

The service checks host, origin and bearer permission on the control listener. The browser refuses redirects, sends no cookies and uses a same-origin URL for every API operation. The bundled asset policy excludes remote connections and framing. Do not expose the listener outside a private test machine.

Use [Providers, Models and Test keys](profiles.md) to choose a client format, define model capabilities, preview discovery and configure account limits.

Use [Workflows](workflows.md) for typed control graphs and checkpoint comparisons. Use [Scenarios](authoring.md) to edit or test rules, templates and long generators. To answer a waiting application, use the [manual response studio](manual.md).

Use [Replay packs](packs.md) to record explicitly marked synthetic text, inspect removed fields, edit a branch or compare two offline tests. Only an owner sees this workspace.

Choose [Tool registry](toolbox.md) for offered tools, invocation progress and exact argument review. Inspect recorded outcomes separately from client claims.

[Virtual files](projects.md) provides an editor, test fixtures, simulated Git and snapshot controls for in-memory projects.

Use [MCP peer](mcp.md) to publish a test policy, inspect recent method names and disable protocol revisions independently of model endpoints.

## Read a request

**Requests** follows the newest matching entry until you select a row. **Follow latest** restores that behavior. Search by endpoint, rule, request number, result or status. Chips restrict the list to streams or errors. Stream failures can carry HTTP 200 if the error occurred after headers. The error indicator includes those cases.

| Detail | What it measures |
| --- | --- |
| Summary | Method, endpoint, key ID, size, result, producer elapsed time, rule, configured usage, generator progress, work type, injected faults and available before/after session state |
| Input | Field shapes of the received JSON and the normalized message projection, including roles, size, tool counts and applied defaults |
| Decision | Candidate conditions, failed selectors and selected weighted branch |
| Timeline | Planned offsets from the first body poll, header delay, produced frame count and final disposition. At most 48 scheduled records appear. |

[Stream timeline](stream-editor.md) links editable schedules to sampled network writes. The total counts recorded requests over the service lifetime. The stream, error and latency metrics describe the retained window. The chart covers up to 32 recent outcomes. **Export** saves only the filtered list of IDs, routes, statuses, result labels, counts and elapsed times. Messages, unknown field names, credentials and tool arguments stay out of that file.

**Pause** disconnects the display without slowing the client. **Resume** reconnects from the last seen cursor. **Settings → Pause clock** changes simulated time for all connected test clients. Use **Runs** to pause or cancel a specific generator. **Sessions** shows scoped conversations and charges. **Agents** groups non-main actors and child work. The project and scenario screens reflect the active service instance and its fault policy.

### Keyboard and layout

Use Alt+1 for overview, Alt+2 for requests and `/` in the traffic view to focus search. On a request, use Enter to select, the arrow keys to move and Home or End to reach the first or last retained result. Tab reaches filters, detail tabs and actions. Narrow screens stack the list above details and expose navigation through the menu. Escape closes the menu. The interface follows light, dark and reduced-motion preferences. The compact inspector button hides navigation and metrics. You can also open the control URL with `#compact`.

## Opt in to synthetic text

By default the service retains metadata only. Two separate decisions are needed for text.

1. The owner enables **Settings → Synthetic text capture** for five minutes.
2. A caller sends `x-mock-synthetic: true` with a new request containing invented text only.

The server accepts a simple messages array of up to 16 entries and at most 4 KiB of request data. Each text part is limited to 2 KiB. It refuses tool results, non-string content and recognized credential patterns. This filter cannot identify every secret. Never mark private data as synthetic.

Use **Input → Show synthetic text** or select the additional search option after typing a query. Messages appear as text. Markup and resource URLs cannot run. **Clear samples** removes the server's local captures. They also expire after the consent interval, on request eviction or at shutdown. Already revealed text can remain visible to the authorized reader until they hide it, change requests, lock or reach the original expiration time. The data is separate from ordinary response metadata and excluded from exports.

## Watch a long client run

```sh
mkdir -p -m 700 .private
target/release/antigem-mock run examples/long-run.yaml --observe .private/viewer.json
```

Build with the studio feature first. Open the observer URL printed to stderr and choose the viewer file within 30 seconds. The first subscription starts the workload. Only a viewer token is published. Once running, a dropped browser never freezes generation. A final feed update names the stop reason and simulated duration. The full summary still goes to stdout. The viewer file is removed on normal completion. A forced kill can leave a stale file. Use a new path for a new run.

The browser mounts only a window of rows and requests details on demand. The server retains 64 request projections, at most 8 KiB per projection and a separate bounded detail page. Early injected campaign failures also receive an ID. Generator updates replace the latest counters. No event contains the complete generated body.

### HTTP integration and fallback

Use the control bearer on `GET /control/v1/workspace`, `GET /control/v1/events` and `GET /control/v1/requests/ID`. Use a streaming HTTP fetch with the bearer header. Do not put a credential in a subscription URL. Each SSE page contains a monotonically increasing cursor, oldest retained request, total, reset and gap flags, and the newest version of each changed row. The process-local cursor is independent of request ID. On reconnect supply it in Last-Event-ID. Discard older rows on reset. A gap means an unseen row expired or the supplied cursor was ahead of this instance. Repeated changes to one row can coalesce.

Two subscriptions can coexist. Each connection rotates every 45 seconds and checks viewer expiry. Further subscribers can fall back to a snapshot while retrying. On failure use `GET /control/v1/requests` or the [headless commands](replay.md). Viewer creation and revocation use `POST /control/v1/viewers` with `{"action":"create","seconds":900}` or `{"action":"revoke","id":1}`. Up to 16 viewer grants can live for up to one hour.

For full browser verification on the prepared Linux host use `OBSERVE=1 CHROMIUM=/path/to/chromium bash checks/studio.sh`. This includes the regular keyboard, disconnect, hostile text and permission checks plus [observed workloads](../studio/observe.mjs) covering a 1 GiB reply, canceling an active stream and the 10,000-turn digest.
