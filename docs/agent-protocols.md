# Agent protocol lab

[Agent guide](agents.md) · [M33](../phases/05-agents.md#m33) · [Independent peers](../checks/agents.py)

Use the agent lab to check a client that requests a patch, goes offline while input is pending and later approves or declines. The shared repair scenario only proposes synthetic text. It never opens an editor file, runs a terminal command or connects to a callback.

## Enable HTTP

Start [the server](server.md) with the server feature. The HTTP adapters start disabled. On the control listener, use the owner bearer to GET `/control/v1/agents` for the revision, enabled names and canonical traces. POST the following object to that path, using the latest revision in place of zero.

```json
{"action":"configure","expected":0,"enabled":["a2a","ag_ui","managed"]}
```

Removing a name stops that adapter, leaving its history intact. A stale revision fails with 409. Issue an unbound-provider test key with scope `agents`. Use that key as a bearer on the data listener. The control credential stays with the owner. A role string alone conveys no access.

Each HTTP task has a key, source, generated run ID, parent context, review step, patch tool and sequence of committed states. The owner sees generated links and states only. Input identifiers and digests for retry matching stay in memory. Limit requests to 16 KiB, 16 tasks per key and 128 per instance. Tasks expire after 60,000 provider milliseconds. The owner can POST `{"action":"purge_expired","expected":1}` with the current revision to release expired slots and message indexes. Restart clears all tasks and credentials.

## Method and event coverage

| Profile | Supported exchange | Boundary |
| --- | --- | --- |
| [A2A 0.3.0](https://a2a-protocol.org/v0.3.0/specification/) | GET `/.well-known/agent-card.json`, POST JSON-RPC at `/a2a`. One repair skill, `message/send`, `message/stream`, `tasks/get`, `tasks/cancel`, `tasks/resubscribe`. Task, status update, input request, artifact update and final status. | One text part. No external push configuration, gRPC, history filters or extended card. The harness copies updates to a local inbox. |
| [ACP v1](https://agentclientprotocol.com/protocol/v1/initialization) agent | stdio `initialize`, `session/new`, `session/load`, `session/prompt`, `session/update`, `session/request_permission`, `session/cancel`. One prompt per session, agent message chunks, tool call, proposed diff, tool update and stop reason. | No MCP server attachment, shell, filesystem access, persistent permissions or process-spanning session store. |
| [ACP v1](https://agentclientprotocol.com/protocol/v1/tool-calls) client | Sends initialization, creates a session and requests repair. Checks the tool ID, exact virtual diff, matching one-time option, status and turn result. | One scripted turn. Rejects unrelated requests, including file writes. |
| [AG-UI](https://docs.ag-ui.com/concepts/events) core 1.0.9 event subset | GET `/ag-ui/runs/{id}`. RUN_STARTED, STEP_STARTED, TOOL_CALL_START, TOOL_CALL_ARGS, TOOL_CALL_END, CUSTOM approval request, TOOL_CALL_RESULT, STEP_FINISHED, RUN_FINISHED or RUN_ERROR. | Read-only SSE projection of a key-owned HTTP run. No interactive POST, reasoning, state patches or inference of completion from EOF. |
| mock-managed/v1 | POST `/managed/v1/sessions`, GET a session, GET its `events`, POST `input` or `interrupt`. The session.status stream carries state and links. | Local managed-session contract only. No vendor hosting, remote runtime, provisioning or cross-protocol mutation. |

The version pins describe fixtures and independently authored wire clients. No third-party SDK certification is implied. Each projection is a finite snapshot. A one-based SSE event ID and optional decimal Last-Event-ID header allow a reader to resume after a delivered prefix. An out-of-range cursor fails. The input-required status can be the final update **of that exchange**. The task still needs a decision. Only the source adapter can advance it.

## A2A example

Read the card, then POST this JSON to its local URL.

```json
{"jsonrpc":"2.0","id":1,"method":"message/stream","params":{"message":{"kind":"message","messageId":"start","role":"user","parts":[{"kind":"text","text":"repair"}]}}}
```

Save the returned task's `id` and `contextId`. To reply, use `message/send` with a fresh message ID, both `taskId` and `contextId` inside the message, and the text `approve` or `decline`. Check the returned status and artifact. With an uncertain reply, send `tasks/get` with `{"id":"task-1"}` using the actual ID. Retrying the identical message reads current state. Changing its meaning conflicts. A different key sees a missing task. To reconnect to the event stream use `tasks/resubscribe` with that same params object and the last received sequence. Late cancellation cannot erase a completed result.

A2A uses -32001 for missing tasks, -32002 for late cancellation, -32003 for unsupported push, -32004 for a decision after closure and -32005 for incompatible parts. This profile adds -32010 for a conflicting message or context ID and -32000 for exhausted capacity. An unknown method returns -32601.

## ACP peers

Start `antigem-mock acp agent` as a child process or run `antigem-mock acp client --deny` against an isolated agent fixture. Only use `--allow` with a synthetic stub. The client writes a permission response to stdout, so connecting it to a real agent could cause real effects outside this simulator.

Use newline-terminated JSON-RPC, up to 256 input lines of 16 KiB each. Initialize with protocolVersion 1, create a session with cwd `/fixture` and an empty mcpServers list, and prompt with one text block containing `repair`. The agent proposes `/fixture/sum.ts` and offers `allow` and `deny`. An explicit decline produces a failed tool and an ended turn. Cancellation resolves the prompt as cancelled, and a late permission response has no effect. A reconnecting client on the same live peer can load the session and replay its tool status. EOF while waiting for permission reports interruption. A new process has no prior sessions.

## Managed example

POST `{"request_id":"r1","agent":"reviewer","input":"repair"}`. Use the returned session ID for the session path. POST `{"request_id":"r2","tool":"patch-task-1","decision":"approve"}` to its `input` path using the actual tool link. Check the resulting output or consume the session's `events` stream. A task from A2A cannot be used here, even if both adapters are enabled. To stop a pending session POST an empty object to `interrupt`.
