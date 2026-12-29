# 1 · Foundation

[Roadmap](../ROADMAP.md) · [Design](../docs/architecture.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — An SDK discovers a model, receives a reply and handles a broken stream on loopback.

<a id="m00"></a>

## M00 · Scope, research and adoption review

After [planning handoff](../progress.md). Set the first release boundary. The [source index](../research/providers.md) is the starting queue.

- [x] **M00.1** Assign all provider IDs and operations a disposition, source, evidence gap and owner phase. Audit each in-scope endpoint and version against primary references, SDK behavior, schemas, example success and failure, auth, pagination, transport and continuation. Document unresolved routes explicitly.
- [x] **M00.2** Compare [existing simulators](../research/prior-art.md#evaluation) using the same test cases. Decide build versus reuse, approved dependencies, third-party notices, name and project license with the owner. Preserve the provenance of any adopted data.
- [x] **M00.3** Freeze the first client, OS, provider API version and exclusions. Resolve R01–R09 or assign a dated experiment and decision point. Draw trust boundaries for clients, fixture authors, dashboard and execution helpers. Review the first transcript and failure oracle.
- [x] **M00.T** Reconcile inventory counts and route owners, verify primary links and pin sources, review a valid turn, a refused key, an interrupted tool call and an unapproved effect by hand. Check the plan against all owner requirements. No runtime pass is implied.
- [x] **M00.E** Record a signed-off scope, licensing decision, research comparison and measurable exit criteria in the decision and evidence registers. Revert an unproven adoption to an open candidate.

<a id="m01"></a>

## M01 · Rust workspace and versioned contracts

After [M00](../phases/01-foundation.md#m00). Make the core usable as a library without a listening socket.

- [x] **M01.1** Create a locked workspace, headless CLI, pure engine, provider interfaces and test support. Pin the toolchain and document offline preparation. Separate development-only peers from the minimal build.
- [x] **M01.2** Define typed IDs, versioned request, event, action, fault and receipt envelopes. Specify capability negotiation, unknown-field behavior, stable diagnostics and JSON Schema. Accept JSON and a bounded YAML subset through one decoder.
- [x] **M01.3** Build the isolated test harness, clock and identity interfaces, event sink and small reference run. Set numeric memory, input, output, concurrency, recursion, disk and duration limits. Reserve a versioned release manifest.
- [x] **M01.T** Run clean and cached offline builds, minimal and full tests, deterministic event round-trips, invalid versions, duplicate keys, YAML expansion, oversized values and canceled sink tests. Record baseline size and memory.
- [x] **M01.E** Publish the first schema fixtures and reproducible commands in-tree. A bad schema stays inactive. Preserve the previous reader or reject newer input without changing files.

<a id="m02"></a>

## M02 · Loopback service and test identities

After [M01](../phases/01-foundation.md#m01). Give an external client a local endpoint with an observable lifecycle.

- [x] **M02.1** Bind numeric loopback on an assigned or requested port. Return machine-readable readiness, health, capabilities, instance ID and a shutdown path. Bound body reads, headers, queues, connection lifetime and shutdown drain.
- [x] **M02.2** Create independent test-key and owner credentials. Support bearer and named API-key headers, explicit test-only query credentials where required, scoped roles, revocation and expiry. Hide secrets in errors, traces and process arguments.
- [x] **M02.3** Separate data and control routes. Enforce allowed hosts, origins, content types and management authority. Disable remote dialing, implicit proxies, redirects, wildcard binds and accidental provider fallback. Provide content-free metrics.
- [x] **M02.T** Run two isolated servers, invalid and expired keys, duplicate auth, unauthorized control, hostile origin, oversized and slow bodies, occupied port, interrupted startup, shutdown in flight and independent egress checks.
- [x] **M02.E** Save a local lifecycle trace with zero outside attempts. Stop accepting requests on a failed check, drain or cancel once and release listeners and temporary state.

<a id="m03"></a>

## M03 · Provider registry and model discovery

After [M02](../phases/01-foundation.md#m02). Let a client discover precisely the models its test key can use.

- [x] **M03.1** Define versioned profiles for provider, endpoint family, model or deployment alias, context, feature support, modalities, defaults, test prices and overrides. Start with synthetic IDs and a manual model. Validate alias loops and path conflicts.
- [x] **M03.2** Implement native list and detail routes for OpenAI, Anthropic and Gemini with namespace or port separation. Cover cursor shape, filtering, permission, ordering, empty pages and unknown models. Avoid advertising unimplemented generation behavior as tested.
- [x] **M03.3** Load reviewed local catalog snapshots with explicit precedence, including user additions and removals. Validate a candidate atomically, pin a revision per run and provide diff, export and rollback with redacted identity data.
- [x] **M03.T** Use independent native discovery examples, two accounts with different results, missing model, invalid cursor, duplicates, revoked key during pagination, failed reload and a large synthetic catalog.
- [x] **M03.E** Demonstrate an isolated model picker and rollback to the prior revision without changing active sessions. Record which SDKs actually listed models.

<a id="m04"></a>

## M04 · Request inspection and normalization

After [M03](../phases/01-foundation.md#m03). Preserve the original protocol while exposing typed fields useful to the rule author.

- [x] **M04.1** Parse method, route, safe headers, query, body, ordered roles, content parts, tools, generation settings and prior references. Distinguish missing, null, false, empty and defaulted. Keep bounded native data separately from the normalized view.
- [x] **M04.2** Validate advertised capabilities and request structure under strict and exploratory policies. Locate failures by field path and return native errors. Preserve unknown extensions for explicit use without deriving authority from them.
- [x] **M04.3** Create an in-memory inspector with origin, timing, request ID, field source and redacted diff. Apply a retention limit before storage, with metadata only by default and explicit synthetic body inspection.
- [x] **M04.T** Test role order, multimodal placeholders, duplicate fields, invalid UTF-8, unknown enum, null versus absent, malicious metadata and truncated upload. Confirm secrets never appear in errors, inspection or logs.
- [x] **M04.E** Freeze a corpus of independent raw requests and expected views. Return a controlled validation failure if a decoder cannot safely normalize.

<a id="m05"></a>

## M05 · Basic rules and response plans

After [M04](../phases/01-foundation.md#m04). Make the first examples editable without recompilation.

- [x] **M05.1** Implement provider, model and exact or literal last-message matching, explicit priority and catch-all. Explain the winning rule and rejected candidates. Reject ambiguous ties, exhausted required steps and accidental universal matches.
- [x] **M05.2** Plan static text, JSON, fixed usage, a bounded sequence and native error. Keep rendering separate from matching. Implement dry-run evaluation with no counter, draw or state mutation.
- [x] **M05.3** Add validate, explain and serve interfaces. Reload only a fully checked revision. Use a strict unmatched-request error in tests and an explicit fallback in demo mode. Supply a minimal [sample](../examples/hello.json).
- [x] **M05.T** Prove the sample matches, the wrong model misses, priority wins, ties fail, a failed edit leaves prior behavior intact and simultaneous requests consume distinct sequence slots.
- [x] **M05.E** Document matching and sequence exhaustion with exact examples. Disable the offending rule or pin the previous revision without silently answering a miss.

<a id="m06"></a>

## M06 · First usable Chat Completions server

After [M05](../phases/01-foundation.md#m05). Deliver the first developer preview. Run the real client against a synthetic peer.

- [ ] **M06.1** Serve Chat Completions JSON and SSE with stable IDs, model, role, text, choice indexes, finish reasons, optional usage and completion markers. Return native key, input and model errors. Advertise later capabilities as unavailable.
- [ ] **M06.2** Add a small SolidJS and TypeScript local inspector built with pnpm showing request metadata, redacted matching reasons and stream completion. Supply one command for launch and explicit SDK base URL instructions with a fake key. Include a terminal-only workflow.
- [ ] **M06.3** Pin at least one official SDK plus an independent raw client. Establish request and response fixtures, cancellation handling, retry counts, streaming timing and server shutdown. Specify how to isolate a real application before pointing it at the server.
- [ ] **M06.T** Verify the D04 dependency and bundle gate. Run discovery → plain reply → streamed reply → wrong key → unknown model → deliberate truncation → reconnect. Verify a Unicode split, usage, no duplicate terminal, isolation and zero external attempts on a clean offline host.
- [ ] **M06.E** Record the first client/version matrix and limitations. A failed UI can be disabled independently. Keep a JSON-only route if streaming regresses and withdraw its claim.
