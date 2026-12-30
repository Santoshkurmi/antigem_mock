# Testing tools, files and agents

[Agent phases](../phases/05-agents.md) · [Safety boundaries](safety.md) · [Example scenario](../examples/lost-confirmation.yaml)

## Choose the participant under test

| Mode | What answers the model request | Who can cause an effect | What can be concluded |
| --- | --- | --- | --- |
| Model simulator only | Scripted provider | The actual client and its configured tools | Which proposals were emitted and which results came back |
| Mock tool server | Scripted provider or client test | Test peer returning canned outcomes | Whether the client discovered, selected and interpreted a simulated tool |
| Virtual world | Scripted model and stateful services | In-memory fixture handlers | Whether the simulated world changed as expected |
| Disposable workspace | Scripted model, real isolated client | Confined, authorized test worker or isolated client | Which actual files changed within the measured boundary |
| Virtual team | Simulated user, parent and children | Scenario state and permitted fixture services | Whether the workflow and fault schedule behave as modeled |
| Real coordinator | A real application dispatches to local mock profiles | The application's configured agents and tools | What the instrumentation can observe about real orchestration |

Selecting a mock provider does not sandbox a client. A tool call that asks to replace a file may be honored by an application with access to a real project. Start from an isolated test profile with ordinary plugins disabled. For real effects, [verify isolation](safety.md#real-workspaces) for the worker **and** the application.

Try the [tool registry](toolbox.md) with a real loopback client, a hosted fixture or an unverified client claim. All included handlers are synthetic.

## Tool lifecycle

[Check behavioral assertions](assertions.md) against separate application, controller, world, readback and meter observations.

A tool offer contains an owner, name, version, schema and visible scope. A call additionally carries run, actor, turn, provider reference or position, argument fragments and expected result type. Correlate the following observations without treating one as proof of the next.

1. Offered by client and allowed by simulation profile.
2. Proposed by model, possibly incomplete or canceled.
3. Fully assembled and schema-validated.
4. Approved or declined by the trusted controller for these arguments and file revision.
5. Dispatched with a durable intent and operation ID when the worker is responsible.
6. Completed, failed, canceled or ambiguous with an independent receipt when available.
7. Presented back to the model as a matching tool result.
8. Verified by a state probe or file diff. An absent observer is an evidence gap.

A server-hosted search or code event can be completely synthetic. A client-side function requires the client to provide a result. A mock MCP server can run data handlers directly. Assign exactly one execution owner to each capability. Support progress, interruption, retries, multiple result parts, extra return fields and deadlines. Never execute partial JSON.

Use the [disposable workspace CLI](workspaces.md) to test actual file replacement and interrupted delivery on the verified Linux target.

## Reusable worlds

[Drive a local support application](journeys.md) with simulated users, order corrections, a delayed search index and interrupted repair jobs.

Use [Virtual files](projects.md) to test actual in-memory file changes, permissions, staging and rollback. Its named build and test outputs are simulated.

Create worlds from reviewable initial data, operations and invariants. Fork by snapshot to compare two clients on identical data. Keep fixture operations deterministic unless a seed or explicit manual event changes them.

| World | Operations | Example invariant |
| --- | --- | --- |
| Coding project | List, read by range, search, apply diff, rename, create, delete, status, build and test fixtures | Approved patch touches exactly one path and preserves unrelated bytes |
| Customer support | Lookup, refund request, escalation, wait for replication | A duplicate request yields one ledger entry |
| Knowledge base | Search, retrieve, filter by tenant, update index, expire citation | A removed private document stays inaccessible |
| Calendar | Find slots, reserve, detect concurrent change, cancel | Two actors cannot own one exclusive slot |
| Long conversation | Store corrections, summarize, recall, branch and hand off | The latest confirmed value wins only in its intended context |

Model virtual file permissions, encoding, timestamps, symlinks as data, space limits, revision conflicts and simultaneous edits. Simulated Git and test commands use predefined input-output mappings. Actual compiler or process evidence belongs to an explicitly authorized isolated helper.

## Team

Try the [scripted team or instrumented coordinator](team.md) for the M32–M35 worked case. Set root budget to 100 virtual units, maximum active children to three and depth to two edges. Give the parent 20 units and reserve 15 for research, 35 for coding, 20 for review and 10 for testing. The tester draws from the root's separate reserve. It starts only after a slot is free.

| Actor | Input and allowed actions | Script and assertion |
| --- | --- | --- |
| Coordinator | Synthetic repair task, project fixture ID | Starts workers and joins by generation. It alone can request final publication in the virtual world. |
| Researcher | Read-only public notes | Returns constraints after a barrier. Never sees private test files. |
| Coder | Source read and approved patch proposal | Reads revision 1, emits patch, handles rejection, rereads revision 2 and proposes the correction. |
| Reviewer | Proposed diff and policy | Declines the first proposal, accepts the second after the required evidence. Cannot write. |
| Tester | Disposable postimage or virtual snapshot | First check fails, second succeeds. A simulated test is labeled as such. |

Run both possible independent completion orders. Force a lost result after a successful write, cancel the parent during a retry, restart with siblings in flight and return an old result. No actor gains a new permission on restart. A parent observes at most one accepted result per child generation. Keep unknown effects pending until independently reconciled. Verify final files, canceled task count, virtual spend, outstanding reservations and actor-specific information boundaries.

### Identifying an actor

An arbitrary provider request rarely carries the complete agent tree. Prefer explicit test-run and actor context from a trusted harness, distinct scoped keys, configured endpoints or a protocol-specific parent ID. A client-supplied role string is a hint only. Report unattributed requests separately. Assistant prose cannot authenticate a subagent or establish that delegation occurred.

### Protocol scope

Use the [agent protocol lab](agent-protocols.md) for A2A, ACP, AG-UI and the separate local managed-session fixture.

The [MCP peer](mcp.md) exposes approved fixture tools and virtual resources. Its [method ledger](mcp.md#method-ledger) separates the two pinned revisions and transport checks.

- [MCP tools](https://modelcontextprotocol.io/specification/latest/server/tools) and [resources](https://modelcontextprotocol.io/specification/latest/server/resources) cover tool peers and data. Pin negotiated revisions, transport and optional services separately.
- [A2A](https://a2a-protocol.org/latest/specification/) covers agent discovery, tasks, messages and artifacts. Test streams, cancellation, expired tasks and reconnect.
- [ACP](https://agentclientprotocol.com/protocol/tool-calls) covers editor and agent sessions, tool updates and permissions. Test both directions with independent clients.
- [OpenAI agent orchestration](https://openai.github.io/openai-agents-python/multi_agent/), [Claude subagents](https://code.claude.com/docs/en/agent-sdk/subagents) and [managed agent orchestration](https://platform.claude.com/docs/en/managed-agents/multiagent-orchestration) inform separate handoff, manager and hosted-session fixtures. Test client identities and session ownership independently of model APIs.
