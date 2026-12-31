# Connect a named external action

[Host example](../examples/service-actions.json) · [API Studio](api-studio.md) · [Script hooks](service-scripts.md) · [Worker tests](../checks/service_commands.py) · [Receiver tests](../checks/service_actions.py) · [Browser checks](../studio/actions.mjs)

## Start with a fixture

Activate **Inventory** in API Studio and open **Actions**. Register the temporary image fixture. Choose **Run action** with `{"image":"sample.png"}`. Check the dimensions in the receipt. Choose **Prepare replay** and run again. Changing the image before replay produces a conflict. Neither call starts a worker. A temporary profile expires when the project changes or the process restarts.

To wait for a human or an assistant, give the draft another ID, set the adapter kind to `manual` and register it. Submit a response matching its output schema or cancel before the deadline. The caller can poll the receipt with its original account, run and actor.

## Call a read-only command

The second entry of the host example runs a fixed Bash formula. It accepts a positive integer in cents and rounds the discounted result to the nearest cent. Review the source, program digest, maximum amount, output fields and timeout before using the file. Use a trusted Linux machine with the exact [runtime profile](#qualified-host). The `commands` feature is optional and included in the distribution feature. Store the file in a private location outside version control. From an empty private exercise directory run the following after inspecting the embedded example.

```sh
umask 077
antigem-mock example service-actions.json > actions.json
antigem-mock ui --services --service-actions actions.json
```

1. Sign in using the temporary owner file. Activate **Inventory**. Choose **Actions → discount**. The private profile pins the project, service, tenant, implementation and output policy.
2. Set the invocation ID to `sample`, mode to **live**, caller to **Service endpoint** and input to `{"cents":1120}`. Keep run main, actor default and key ID 1 for this fresh instance.
3. Request approval. Compare the host profile, resolved arguments, input, caller, effect, output fields and digest. Choose **Approve once**. Approval expires in real time, even if the simulation clock is paused.
4. In API Client use the service test key, POST `/services/v1/inventory/sale` with JSON `{"cents":1120}` and header `Idempotency-Key: sample`. Expect `{"cents":840}` and X-Action-Receipt. Repeating the call returns the same receipt. A new execution requires a fresh ID and grant.
5. To try a collection, request a separate grant for **Next matching collection**. Supply the collection ID in the run field. The collection must use the same service key and the exact request below with a fresh approved ID. The server binds consumption to a real, active case. A caller setting a collection header cannot claim the grant.

## Wire format

Any named service can use `POST /services/v1/{service}/_actions/{name}` with a JSON envelope and its dedicated service-account key. Action authorization is independent of application login. It never grants access to application records. For discount, a sample envelope is

```json
{"id":"second","mode":"live","input":{"cents":1120}}
```

The response includes state, receipt, output digest, mapped status and projected result when available. Use `GET /services/v1/{service}/_actions/{name}/{id}` with the same scope after an interrupted response. A manual action initially returns 202. The optional host `post_path` is a single segment on an unprotected HTTP service. It accepts the input object directly with an Idempotency-Key. It cannot replace an existing POST route or database mount. It selects fixture or manual for those adapters and live for every other adapter.

| Mode | Requirements and behavior |
| --- | --- |
| fixture | Return an authored projected value. Optional delay_ms can model a timeout. |
| manual | Wait for a validated answer or cancellation on a manual adapter. |
| live | Match one unexpired host grant. The last 32 non-retained outputs are available in memory until cleared. |
| record | Require both retain true in the host file and a grant for this exact recording. Store only the approved projection. |
| replay | Set source to the original retained receipt and supply identical input and scope with a fresh ID. Verify the profile, input, scope and output digests. Never invoke a peer on a miss. |
| hybrid | Supply an explicit branch from the five modes above. Only that branch can run. A denied or failed action never falls through to live execution. |

All names, arguments, request data and outputs must be synthetic. The private profile holds an input schema, an output schema and an explicit list of result fields. The simulator screens inputs, drops unselected fields, screens the remainder and checks its schema. Limits include 8 KiB input and projected output, 16 KiB raw output, 4 concurrent calls, 12 arguments, 32 live profiles, 16 temporary profiles and 2,048 receipts per journal. A full ledger stops accepting new work. Resolve unknown entries before archiving the private ledger and starting a fresh project location.

## Adapters

| Kind | Contract |
| --- | --- |
| fixture, manual | Available through session registration or a private profile. Registration cannot introduce a live action. |
| file | An absolute owner-selected path and SHA-256 pin. Read a private regular file with one link through [openat2](https://man7.org/linux/man-pages/man2/openat2.2.html). Reject symlinks, permission changes and different bytes. |
| http | A single JSON POST to 127.0.0.1 on a fixed port and literal path. The receipt is the outbound idempotency key. No redirects, cookies, proxy, DNS, credentials or retry. |
| mcp | Fixed port, path and tool. [Streamable HTTP](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), revision 2025-11-25. Initialize, send initialized, then one [tool call](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) with the input as arguments. Accept bounded JSON results with structuredContent. Session IDs stay with that peer. SSE, outbound authentication and interactive callbacks are excluded. |
| command | Fixed runtime name and SHA-256, host-authored source for interpreters and an ordered args array of literal strings or `{"field":"cents"}`. The process receives the JSON input and a newline on stdin. Arguments are separate safe identifiers, booleans or unsigned integers. Never interpret a request as source. |

Choose parser `json` for an object or `line` for one line in field text. An unmapped exit zero returns 200. Map individual exit codes with e.g. `"exits":{"17":422}`. Invalid output, unapproved exit and timeout have distinct receipts. Do not use secrets in source or arguments, which may be visible on the local process list. Only loopback HTTP and MCP actions can declare write effects. Mark any potentially mutating peer as write. Use disposable synthetic receivers.

## Qualified host

The exercised profile uses Linux x86-64, unprivileged namespaces, Bubblewrap 0.12.0 and an exact [executable and library inventory](../crates/cli/src/server/custom/services/actions/worker.rs). Different interpreter binaries require target review. Builds without commands refuse live command approval while preserving synthetic and replay paths.

| Program | Qualification |
| --- | --- |
| [Bash](https://man7.org/linux/man-pages/man1/bash.1.html) 5.3.15 | Restricted mode, no startup files, fixed script. Checked integer arguments, direct API response, mapped exit, timeout and cancellation. |
| [Python](https://docs.python.org/3.14/using/cmdline.html) 3.14.7 | Isolated, no site or bytecode writes. Minimal JSON module set. Verified prohibited file opens, empty inherited environment and fork denial. |
| [Node](https://nodejs.org/api/permissions.html) 26.8.1 | JIT and add-ons disabled. Constrained thread creation and nonblocking operations on pipes 0 and 1. JSON input on descriptor zero and bounded stdout. Runtime flags alone do not provide containment. |
| GNU coreutils 9.11 | Pinned cat and sha256sum on stdin, without filenames. |
| PowerShell | Absent on this host. Live approval denied. No PowerShell execution claim. Other binaries and general host shells remain unavailable. |

The independent child verifies seven [namespaces](https://man7.org/linux/man-pages/man7/pid_namespaces.7.html), a private root, read-only runtime mounts, dropped capabilities, a clean environment, standard streams and program bytes. [Bubblewrap](https://man.archlinux.org/man/bwrap.1.en) controls mount and process lifetime. Mandatory [Landlock](https://docs.rs/landlock/0.4.8/landlock/) ABI v3 policies narrow file access before execution. [Seccomp](https://man7.org/linux/man-pages/man2/seccomp.2.html) denies network creation and new processes. The child probes file and socket refusal. [Resource limits](https://man7.org/linux/man-pages/man2/setrlimit.2.html) cap CPU at two seconds, data at 128 MiB and address space at 256 MiB or 1,536 MiB for Node. The wall deadline is at most five seconds. No host directory or writable workspace is supplied.

## Management and recovery

Use `POST /control/v1/service-actions` with the CLI owner command. [Management MCP](api-studio.md#let-an-assistant-design-the-service) uses `--projects` and prefixes each exposed action with `service_`. Use `--write` for proposals and calls. The scope object contains service, tenant, run, actor and key_id. The request object adds name to the wire envelope.

| Action | Fields and authority |
| --- | --- |
| action_status, action_result | Read summaries or inspect a receipt. Review details are visible only at the host. |
| action_define | expected revision and profile. Register a temporary fixture or manual action. |
| action_review | expected, scope, request and via operator, service or collection. A collection proposal uses actor collection and run equal to its collection ID. |
| action_decide | Host only. expected, receipt, reviewed digest and approve boolean. |
| action_invoke | expected, scope and request. Return a receipt for polling. Changing the approved operator, key, actor, run, input, branch or capability fails. |
| action_answer, action_cancel, action_revoke | expected and receipt. An answer also needs a value. Revocation covers unused and running grants. |
| action_reconcile, action_disable | Host only. Reconcile with expected, receipt and observed outcome confirmed or rejected. Disable takes no further fields and stops live access until restart. |

A separate private SQLite journal records intent before execution. Persistent mode with a private profile retains receipts across restart. In-memory and session-only setups do not provide durable reconciliation. Runtime grants, raw arguments, code, paths and arbitrary stdout stay out of the journal. An interrupted intent or an ambiguous write becomes **unknown**. Check the receiver independently, then save the observed outcome. This never sends another request. Restoring the application database cannot erase delivery evidence. To withdraw the feature, disable live access, resolve pending receipts, stop the host and restart without the private profile.
