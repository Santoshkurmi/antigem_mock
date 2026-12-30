# 5 · Agents and environments

[Roadmap](../ROADMAP.md) · [Design](../docs/agents.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — Test a coding workflow with independent evidence of actions, permissions and final file state.

<a id="m28"></a>

## M28 · Tool registry and simulated results

After [M27](../phases/04-studio.md#m27). Separate model intent, execution by the client and execution by a test peer.

- [x] **M28.1** Define tool inventories with revisioned schemas, aliases, visibility, owner, read or write class, example calls and expected receipts. Bind each call to run, actor and tool revision. Discover offered tools before selecting one.
- [x] **M28.2** Implement pure synthetic handlers with templates, lookup tables, delays, error schedules, progressive output, cancellation, approval prompts, lost acknowledgment and deduplicated result IDs. Include synthetic HTTP, search, calendar, inventory and issue-tracker fixtures.
- [x] **M28.3** Correlate request, grant, invocation, receipt and returned content in one trace. Show explicit unknowns if the simulator never saw an execution. Support hosted tool events without allowing the mock model to grant itself permission.
- [x] **M28.T** Exercise malformed arguments, expired offer, permission denial, client-side effects invisible to the server, repeated receipt, timeout and conflicting reuse of a call ID.
- [x] **M28.E** Provide examples for each ownership mode. Disable a handler and leave outstanding ambiguous calls unresolved until reconciled.

<a id="m29"></a>

## M29 · Virtual filesystem and project fixtures

After [M28](../phases/05-agents.md#m28). Create writable projects with no host filesystem dependency.

- [x] **M29.1** Build scoped in-memory trees with files, directories, permissions, revision IDs, binary handles, timestamps, quotas and snapshots. Support configurable path rules for case, line endings and Unicode.
- [x] **M29.2** Implement read, list, search, create, replace, patch, rename, remove and diff operations. Simulate Git status, builds, tests and command output using named data fixtures. Branch on actual virtual contents and staged state.
- [x] **M29.3** Expose conflicts, stale preimages, simultaneous edits, permission changes, unavailable paths, storage exhaustion, partial results and rollback. Let the operator change a virtual file between events.
- [x] **M29.T** Run file read → patch → simulated test → rollback, lost reply, concurrent writer and two tenants with identical paths. Verify no host file calls from fixture paths and no synthetic build presented as real.
- [x] **M29.E** Export a reproducible virtual tree diff. Discard the run or restore its last snapshot without changing other trees.

<a id="m30"></a>

## M30 · Disposable real workspaces

After [M29](../phases/05-agents.md#m29). Test authorized operations on real files only on hosts with demonstrated isolation.

- [x] **M30.1** Launch a separate confined worker with a fresh project copy, no ambient credentials, no host home, no unrelated mounts and no external network. Check host capabilities and policy before creating a job. Isolate the application under test too.
- [x] **M30.2** Grant exact operations against reviewed inputs, recheck workspace identity and revision at execution, record intent before mutation and atomically store result and postimage evidence where possible. Keep arbitrary commands off. Only allow predeclared harmless helpers inside the worker.
- [x] **M30.3** Implement diff preview, cancel, snapshot restore, per-run process and disk limits, orphan cleanup and restart reconciliation. Refuse stale grants, link escapes, unavailable isolation and ambiguous delivery.
- [x] **M30.T** Use throwaway synthetic projects. Verify path and handle containment, replacement races, permission change, interrupted write, lost receipt, space exhaustion, revoked grant, cleanup after kill and zero changes outside the project.
- [x] **M30.E** Record target-specific isolation evidence with independent observations. Fail closed to virtual mode with a visible reason if any boundary fails.

<a id="m31"></a>

## M31 · MCP tools, resources and prompts

After [M30](../phases/05-agents.md#m30). Test an application acting as an MCP client against a versioned local peer.

- [x] **M31.1** Implement a pinned MCP version with initialization as required for that revision, capability negotiation, JSON-RPC correlation, stdio and local HTTP transports, tool listing and invocation. Keep transport auth separate from tool arguments.
- [x] **M31.2** Add resources, templates, prompts, pagination, content types, list changes, progress, cancellation, logging and structured errors. Gate sampling, elicitation and subscriptions on negotiated support. Apply server, actor and tool visibility separately.
- [x] **M31.3** Connect to the simulated registry and virtual files. Exercise stale caches, reconnect, partial responses, notification loss, redaction and tool schema changes mid-session. Version legacy behavior explicitly.
- [x] **M31.T** Run an independent client through both transports, invalid version, stale cursor, notification while busy, changed grant, missing tool, duplicate ID, canceled request and bounded result upload.
- [x] **M31.E** Publish a per-method conformance ledger. Disable a failing protocol revision without invalidating plain LLM endpoints.

<a id="m32"></a>

## M32 · Subagents, delegation and shared state

After [M31](../phases/05-agents.md#m31). Support a real coordinator requesting model responses and a completely scripted virtual hierarchy.

- [ ] **M32.1** Define explicit actor IDs, parent, root, role, snapshot, model, tool subset, budget and permissions. Require a test integration to identify hidden child requests. Mark unattributed traffic unknown.
- [ ] **M32.2** Implement parallel branches, nested calls, manager-as-tool, role handoff, selective context, shared artifacts, barriers, deadlines, result arbitration, child cancellation and late-response fencing. Reserve depth, spend and concurrency before dispatch.
- [ ] **M32.3** Show a task tree with tool ownership, independent histories, progress and shared conflicts. Persist coordination receipts and recover interrupted joins. Prevent cyclic delegation and privilege expansion.
- [ ] **M32.T** Run [the repair team](../docs/agents.md#team), reverse completion order, fail one sibling, race the last budget slot, cancel the parent during a tool, restart after dispatch and submit a stale result.
- [ ] **M32.E** Demonstrate exactly one accepted result per child generation and no duplicated verified effect. Detach stale actors and retain unresolved work for review.

<a id="m33"></a>

## M33 · Agent protocols and UI events

After [M32](../phases/05-agents.md#m32). Provide independent protocol peers with a shared scenario engine.

- [ ] **M33.1** Implement a pinned A2A profile with agent discovery, skills, messages, task state, artifacts, input requests, cancellation, progress and resubscription. Keep push simulation local to an isolated harness.
- [ ] **M33.2** Implement separate ACP agent and client fixtures with negotiation, session lifecycle, prompt updates, permissions, tools, file proposals, cancellation and reconnect. Track protocol revision and capability gaps explicitly.
- [ ] **M33.3** Add an AG-UI event projection and a distinct managed-agent session fixture where supported. Preserve run, parent, step and tool links. Never infer task completion from quiet streams or a different protocol's terminal event.
- [ ] **M33.T** Use independent protocol clients and fixtures for discovery → task → input → artifact, stale task, declined permission, late cancellation, interrupted progress and conflicting IDs. Test one unsupported capability per peer.
- [ ] **M33.E** Save method and event coverage per version. Disable an adapter in isolation and preserve the canonical trace.

<a id="m34"></a>

## M34 · Simulated users and complete workflows

After [M33](../phases/05-agents.md#m33). Exercise a whole application with a scripted user driving it.

- [ ] **M34.1** Define user actors with goals, known facts, language, patience, corrections, attachments, approvals, follow-up questions, interruptions, abandonment and timeouts. Match observable app events through an explicit driver.
- [ ] **M34.2** Compose virtual systems with mutable state, delayed updates, stale reads, shared records and failure schedules. Include support tickets, order corrections, search and a coding project. Bind only permitted actor views of the same world.
- [ ] **M34.3** Run the long conversation driver against a real local application and a scripted hierarchy. Support concurrent users, branch points, disconnects, partial retries, summary replacement, restart and escalation with bounded participation.
- [ ] **M34.T** Prove a corrected fact survives a handoff, an unapproved action stays blocked and a repeated request has one effect. Repeat a long run with a canceled child, slow tool and lost user reply.
- [ ] **M34.E** Provide a fully synthetic end-to-end pack and an explicit adapter contract. Preserve unresolved actions on abort and restore the seeded world.

<a id="m35"></a>

## M35 · Behavioral assertions and verification

After [M34](../phases/05-agents.md#m34). Turn a trace into explainable evidence.

- [ ] **M35.1** Define assertions for exact counts, payload constraints, forbidden calls, causality, partial order, bounded eventual outcomes, permissions, state, files, resources and virtual cost. Declare required observations and evidence sources.
- [ ] **M35.2** Compare proposed and verified effects using independent receipts, diffs or application probes. Represent pass, fail, unobserved, unsupported and interrupted separately. Require explicit review of snapshots and expected changes.
- [ ] **M35.3** Show branch and fault coverage, untouched expectations, leaked resources, first divergence and the smallest relevant trace segment. Add developer-friendly output and a stable machine-readable result format.
- [ ] **M35.T** Deliberately substitute false success text, skip a required tool, duplicate a write, hide a receipt, race children, exceed a budget and contaminate one tenant. Prove each case is detected without making independent orderings flaky.
- [ ] **M35.E** No missing observation can turn green. Preserve the failed seed, labeled evidence and recovery instructions for a new operator.
