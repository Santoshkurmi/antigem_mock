# 9 · API client and programmable workflows

[Roadmap](../ROADMAP.md) · [Design and cases](../docs/service-scenarios.md) · [Common checks](../docs/verification.md#service-regressions) · [Progress](../progress.md)

**Milestone outcome** — Build and test a multi-service application from a collection, visual workflow or delegated tool.

Every phase requires the preceding phase's verified evidence, [operator MCP parity](../docs/service-scenarios.md#ai-and-human-control), the relevant [case matrix](../docs/service-scenarios.md#cases) and cumulative checks. Record target-specific exclusions. Never infer live authorization from a test fixture.

<a id="m54"></a>

## M54 · Interactive API client

After [M53](../phases/08-services.md#m53). Send a real test request without switching applications.

- [x] **M54.1** Build a SolidJS request editor for method, URL, path and query parameters, cookies, authorization, headers, multipart, forms, raw and structured bodies. Preview resolved variables and redacted wire data before sending.
- [x] **M54.2** Add response status, timing breakdown, headers, cookies, size, raw and formatted views, binary handling, bounded stream inspection, cancellation, history and comparisons. Render active content inertly.
- [x] **M54.3** Add a WebSocket console with subprotocols, text and binary frames, pause, filters, send, disconnect, reconnect and message assertions. Expose the same operations through CLI and operator MCP.
- [x] **M54.T** Use independent local echo and error peers. Check forms, repeated values, binary equality, malformed JSON, slow streaming, timeouts, cancellation and lost WebSocket acknowledgments. Reject unauthorized destinations and history leaks.
- [x] **M54.E** Compare displayed data with actual wire observations. Clear private history and stop pending requests without stopping the simulated service.

<a id="m54a"></a>

## M54A · Collections, environments and chaining

After [M54](../phases/09-workflows.md#m54). Run login, create, list and cleanup as one reusable flow.

- [x] **M54A.1** Add folders, tags, descriptions, examples, saved requests, inherited auth, environment and iteration scopes, temporary variables, cookie jars and local secret handles. Explain overrides and refuse unresolved values.
- [x] **M54A.2** Extract fields from responses, headers and events. Chain operations by stable ID with guarded branches, bounded loops, waits, dependencies, setup, teardown and per-case isolated state.
- [x] **M54A.3** Run from Studio, CLI or MCP using JSON and CSV datasets. Add progress, cancellation, selective reruns, result comparisons, resumable safe reads and reconciliation for mutations.
- [x] **M54A.T** Run S01, S05 and S11 in two environments. Reject cycles without budgets, shadowed secrets and stale captures. Interrupt after a write and recover by receipt. Prove independent cookie jars and deterministic ordering.
- [x] **M54A.E** Export a scrubbed collection and run it on a fresh instance. Restore a previous environment without restoring credentials or sharing iteration state.

<a id="m54b"></a>

## M54B · Postman, cURL and environment exchange

After [M54A](../phases/09-workflows.md#m54a). Bring existing request collections into a reviewed project.

- [ ] **M54B.1** Pin a Postman collection schema and environment subset. Map request bodies, folders, variables, examples, auth inheritance, scripts and tests to explicit supported, preserved-only and rejected categories.
- [ ] **M54B.2** Parse and export a declared cURL subset as data. Reconstruct quoting, repeated headers, forms and raw bytes. Reject shell evaluation, implicit host file access and credential import. Link OpenAPI operations to generated requests.
- [ ] **M54B.3** Produce a field-level diff and a machine-readable conversion report. Preserve original inert source, expose lossy steps and require review before activation or script execution.
- [ ] **M54B.T** Round-trip independently authored synthetic collections and cURL inputs, compare wire bytes, reject unsupported options and malformed imports, cancel midway and verify no partial activation. Include a lost variable and a disabled script as negative controls.
- [ ] **M54B.E** Publish the version matrix and known differences. Roll back a failed conversion, preserving drafts and the original collection.

<a id="m54c"></a>

## M54C · Local and explicitly granted external targets

After [M54B](../phases/09-workflows.md#m54b). Keep a testing client independent from mock routing.

- [ ] **M54C.1** Build target profiles for owned ephemeral peers and separately opted-in development services. Specify transport, TLS trust, allowed host, port, method, path, rate, data classification, expiry and cancellation policy.
- [ ] **M54C.2** Isolate outgoing requests from server handlers. Recheck redirects and resolved destinations, scope cookies and secret injection, disable ambient proxies and retries for uncertain writes. No simulator miss can trigger the client.
- [ ] **M54C.3** Show the effective destination, redacted payload, grant and expected effects before sending. Add per-run counters, immediate stop and auditable receipts. Require a separate grant for capture.
- [ ] **M54C.T** Use isolated synthetic peers and local test certificates. Test denied redirects, certificate failure, origin changes, stale grants, cancellation and a lost mutation reply. Verify zero off-target attempts independently. No real destination is mandatory.
- [ ] **M54C.E** Document the approved target matrix. Revoke every grant, close idle connections and retain loopback-only operation on hosts without the required protections.

<a id="m54d"></a>

## M54D · No-code workflow editor and middleware

After [M54C](../phases/09-workflows.md#m54c). Compose business logic visually and reuse it across endpoints.

- [ ] **M54D.1** Create a typed graph for parameters, validation, lookup, map, calculations, branch, loop, parallel join, transaction, wait, response, event and error handling. Provide reusable functions, middleware ordering and subflows with input and output contracts.
- [ ] **M54D.2** Compile graphs and source edits into the same bounded plan. Detect cycles, unbound data, resource conflicts and unreachable outputs. Provide single-step execution, breakpoints, masked variable inspection and undo.
- [ ] **M54D.3** Build a no-code shop from a schema and seed. Generate CRUD and replace checkout with the visual flow. Add source and visual diffs, accessible keyboard navigation and a machine-readable edit log.
- [ ] **M54D.T** Compare the graph and an independent scripted client on S02, S06 and S07. Reject a recursive flow and a missing join. Cancel a parallel branch during a write and reconcile a dropped response.
- [ ] **M54D.E** Publish the complete keyboard walkthrough and sample. Restore an old subflow revision without changing active runs or losing newer drafts.

<a id="m55"></a>

## M55 · Cross-service scenarios and events

After [M54D](../phases/09-workflows.md#m54d). Connect AI, data, sockets and application workflows in one run.

- [ ] **M55.1** Share only declared state and typed events between services. Map tenant, actor, run, clock and correlation identifiers. Define isolation, causality and transaction boundaries for nested calls.
- [ ] **M55.2** Build an order journey across an HTTP API, live subscription and local chat model. Resolve chat answers from permitted stored fields. Support synthetic actors, manual intervention and per-service fault injection.
- [ ] **M55.3** Show a correlated timeline, state diffs, commit points and outstanding work. Pause, fork, replay and compare an entire journey with bounded event fan-out and cycle detection.
- [ ] **M55.T** Run simultaneous buyers and subscribers, revoked access and a disconnected client. Compare the order, chat status and observed event IDs. Reject cross-project reads, runaway feedback and missing effects.
- [ ] **M55.E** Demonstrate a reproducible failed journey and a corrected run. Disable a single adapter, preserve unrelated services and reconcile pending receipts.

<a id="m55a"></a>

## M55A · Background jobs, schedules and webhooks

After [M55](../phases/09-workflows.md#m55). Keep asynchronous work correct through delays and restarts.

- [ ] **M55A.1** Add durable job state, scheduled and recurring triggers, deadlines, dependencies, cancellation, bounded retries, backoff, dead-letter inspection and clock controls. Define restart behavior for missed deadlines.
- [ ] **M55A.2** Implement local inbound and outbound webhook fixtures with schema checks, synthetic identity verification, subscription rules, delivery attempts, acknowledgment and duplicate suppression. Bind delivery to a committed event and a granted target.
- [ ] **M55A.3** Provide polling, progress streams, manual retry, reconciliation, compensation and replay. Separate application-level retries from transport delivery and from real external effects.
- [ ] **M55A.T** Run pending upload and checkout flows. Delay, duplicate and reorder callbacks, expire a subscription, restart after delivery before acknowledgment and cancel an in-flight job. Verify final state and bounded work.
- [ ] **M55A.E** Document delivery guarantees and recovery for each job category. Drain the scheduler, quarantine unresolved jobs and restore a snapshot without repeating effects.

<a id="m55b"></a>

## M55B · Sandboxed JavaScript

After [M55A](../phases/09-workflows.md#m55a). Add optional scripting for cases beyond visual expressions.

- [ ] **M55B.1** Compare isolated engines for licensing, deterministic time, resource controls and portability. Pin an approved runtime or leave the gate open. Define typed request, response, database, event, assertion and variable APIs.
- [ ] **M55B.2** Support reviewed pre-request, validation, response, mapping, workflow, socket and post-response hooks. Limit memory, instructions, output, execution time and asynchronous work. Permit only declared simulator operations.
- [ ] **M55B.3** Expose a script editor, lint, breakpoints, fixture tests, permissions, digest review and safe source exchange. Keep imported code disabled. Record differences from Postman script semantics.
- [ ] **M55B.T** Run a discount calculation and a collection assertion. Reject undeclared I/O, stale approvals and excessive resources. Stop an infinite loop, cancel pending work and compare deterministic results after restart. Check a build without the engine.
- [ ] **M55B.E** Record runtime and API versions, denial evidence and incompatible scripts. Revoke the engine and retain declarative workflows and safe exports.

<a id="m55c"></a>

## M55C · External actions and isolated commands

After [M55B](../phases/09-workflows.md#m55b). Let an API depend on a named, explicitly granted operation.

- [ ] **M55C.1** Define typed adapters for fixtures, manual answers, approved files, local service and MCP calls, pinned executables and interpreter scripts. Map stdin, arguments, output, exit code, timeout and error branches. Never compose shell source from client input.
- [ ] **M55C.2** Implement a separate worker with verified filesystem, process and network confinement, limited resources, clean environment, cancellation and child cleanup. Bind host grants to exact code, inputs, output policy and effect class. Qualify Bash, Python, Node and PowerShell separately on named targets.
- [ ] **M55C.3** Expose fixture, live, record, replay and explicit hybrid modes. Add reviewed output parsing, scoped cache keys, receipts and intervention. Support invocation by any service or collection through the same permission checks.
- [ ] **M55C.T** Run S10 with synthetic inputs and an approved read-only worker. Test denied files, changed arguments, expiry, failed parsing, timeout, interruption, unknown completion and restart. Observe child processes, destinations and cleanup independently.
- [ ] **M55C.E** Publish per-host support and exclusions. Disable live operation on unverified hosts, revoke grants and replay a sanitized result without spawning any process.

<a id="m56"></a>

## M56 · Assertions and automated suites

After [M55C](../phases/09-workflows.md#m55c). Test the real service boundary with independently defined expectations.

- [ ] **M56.1** Add assertions on status, headers, body, schema, timing, frames, order, data, receipts, absence of effects and privacy. Support eventual conditions with deadlines and human-readable first differences.
- [ ] **M56.2** Build scenario and collection suites with independent setup, seeded matrices, sharding, negative controls, reset, cancellation and bounded retries. Generate boundary drafts from contracts and require separate expected outcomes.
- [ ] **M56.3** Produce redacted terminal, JSON, JUnit and accessible local reports with case IDs, environment pins, trace bookmarks and reproducible commands. Expose job progress and failures to MCP.
- [ ] **M56.T** Execute S01–S11 through each applicable surface. Detect a wrong total, missing event, partial stream and unexpected write. Compare two shards, interrupted reports and an independent raw client.
- [ ] **M56.E** Publish an offline CI example. Restore the prior suite and rerun a single failure without retaining credentials or mutating the source project.

<a id="m56a"></a>

## M56A · Traffic analysis and contract drift

After [M56](../phases/09-workflows.md#m56). Turn an observed failure into an understandable change request.

- [ ] **M56A.1** Capture approved synthetic interactions with bounded retention and field-level masking before storage. Aggregate status, latency, validation errors, unused routes, branch coverage and unobserved schema variants.
- [ ] **M56A.2** Compare declared, generated and observed contracts. Propose drafts for inferred types and examples with confidence and sample counts. Flag ambiguous, missing and breaking changes without enabling edits automatically.
- [ ] **M56A.3** Support trace comparison, safe minimization, regression extraction and reproducible offline playback. Explain which stimuli, data or time changed the verdict.
- [ ] **M56A.T** Introduce a removed field, optional value and changed error response. Detect a deliberate drift, refuse private samples and incomplete evidence, interrupt export and verify redaction and cleanup.
- [ ] **M56A.E** Show a reviewed regression generated from a failure. Purge captured data independently of authored rules and restore the prior contract.

<a id="m56b"></a>

## M56B · Performance and resilience profiles

After [M56A](../phases/09-workflows.md#m56a). Measure server, client, database and observer costs separately.

- [ ] **M56B.1** Define repeatable local workloads for CRUD, file transfer, large collections, socket fan-out, mixed jobs and concurrent MCP editing. Freeze a manifest with target, resources, durations and error thresholds.
- [ ] **M56B.2** Build an isolated generator with separate client and service timings, warmup, slow readers, cancellation, tenant fairness and cleanup checks. Never target a production environment implicitly.
- [ ] **M56B.3** Compare throughput, tail latency, memory, descriptors, storage growth, queue depth and observer overhead. Preserve failed cases and minimize a bad schedule for replay.
- [ ] **M56B.T** Run paired baseline and instrumented sweeps. Inject stalled consumers, quota exhaustion and forced cancellation. Include a deliberately insufficient budget and detect missing requests after recovery.
- [ ] **M56B.E** Record host-specific limits and uncertainty. Restore the last safe configuration, drain all jobs and verify no persistent growth across repeated waves.
