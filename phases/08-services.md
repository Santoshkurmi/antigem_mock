# 8 · API and socket simulation

[Roadmap](../ROADMAP.md) · [Service design and cases](../docs/service-scenarios.md) · [Verification](../docs/verification.md#service-regressions) · [Progress](../progress.md) · [Open choices](../DECISIONS.md#service-proposal)

**Milestone outcome** — Let a person or an authorized AI assistant build, operate and test a local backend. A change to a request, file, permission, time or stored record can change the reply and the events other clients receive. Each decision must be explainable and reproducible. [MCP parity](../docs/service-scenarios.md#ai-and-human-control) applies at each phase.

Start from [M49 evidence](../evidence.md#run-m49) and the [portable Studio follow-up](../evidence.md#chat-checks). Preserve [M42 custom routes](../evidence.md#run-m42), [M41 realtime](../evidence.md#run-m41) and the [M44 logical runner](../evidence.md#run-m44). Verify the preceding phase's evidence before each new phase. Apply [common checks](../docs/verification.md) and the [case matrix](../docs/service-scenarios.md#cases) in addition to each checklist. A passing design review cannot close an implementation gate.

<a id="m50"></a>

## M50 · Service profiles and execution boundaries

After [M49](../phases/07-delivery.md#m49). Start a service without creating a model.

- [x] **M50.1** Inventory existing engine, routing, identity and replay interfaces. Record decisions on the [open choices](../DECISIONS.md#service-proposal). Define a versioned project with independently selectable AI, HTTP and socket services, stable IDs, isolated listeners, actor scopes and explicit feature requirements.
- [x] **M50.2** Implement a shared plan compiler and headless preview with typed inputs, validation outcomes, conditions, response actions, budgets, state reservations and redacted decision records. Give each adapter ownership of wire details. Refuse operations whose adapter is absent.
- [x] **M50.3** Provide draft, lint, diff, dry run, reviewed activation, drain and restore in Rust, CLI, authenticated local control and a scoped operator MCP profile. Pin revisions per run. Import v1 routes into a separate draft with a loss report. Preserve original v1 behavior and the existing AI startup path.
- [x] **M50.T** Start an HTTP-only local fixture with an empty catalog, then add an AI service. Compare previews and wire results. Reject colliding routes, unsupported features, stale reviews and control access from data clients. Interrupt activation and lose its acknowledgment. Recover a single active revision.
- [x] **M50.E** Document feature combinations and measured limits. Demonstrate rollback to an unchanged v1 export and default AI-only start. Keep socket operation disabled until its adapter passes.

<a id="m50a"></a>

## M50A · Portable project files and agent editing

After [M50](../phases/08-services.md#m50). Let a clean checkout describe the service completely.

- [x] **M50A.1** Define the [project layout](../docs/service-scenarios.md#git-and-github-project-boundary), version constraints, stable object IDs, typed references, migration ledger, semantic digest and explicit exclusions for private state. Support create, open, validate, clone and save in a dedicated or nested directory.
- [x] **M50A.2** Expose revision-checked patches, atomic multi-file drafts, bounded resource reads, capability discovery, impact analysis and structured receipts through operator MCP and CLI. Preserve unsupported source without silently executing or discarding it.
- [x] **M50A.3** Implement deterministic serialization, conflict detection, inert import and recovery from interrupted saves. Generate a minimal self-contained starter service, client example and portable test manifest. Keep credentials and runtime data outside the tree.
- [x] **M50A.T** Round-trip a project from an independent folder, rename an object with dependents, race two writers, abort a multi-file save and lose its receipt. Reject path escapes, duplicate IDs, broken references, future versions, executable imports and secret markers.
- [x] **M50A.E** Publish the file contract and migration procedure. Prove a clone has no inherited privileges. Recover the prior complete tree with the original draft still available.

<a id="m51"></a>

## M51 · HTTP routes and request selectors

After [M50A](../phases/08-services.md#m50a). Give rules a precise view of the incoming request.

- [x] **M51.1** Route GET, HEAD, POST, PUT, PATCH, DELETE and OPTIONS using versioned prefixes, literal and typed path segments and bounded tail captures. Specify encoding, slash, ambiguity, method fallback, preflight and content negotiation policies. Protect reserved paths and listeners.
- [x] **M51.2** Parse repeated query parameters, filter expressions, case-insensitive header names, permitted cookies, JSON trees, form fields, text and bounded binary input. Preserve order, source and multiplicity. Distinguish missing, empty, null, false, zero and invalid. Expose only approved fields.
- [x] **M51.3** Compile typed selectors, named captures and explicit conversions. Show field origins, limits and masked comparisons for two inputs without consuming a request. Expose errors for unsupported encodings, media types and conflicting values.
- [x] **M51.T** Compare independent requests with repeated tags, nested arrays, plus signs, Unicode, alternate header casing and encoded delimiters. Distinguish 404, 405, 406 and 415. Reject ambiguous paths and framing. Abort a partial body, release all buffers and reuse the service.
- [x] **M51.E** Publish the routing and parsing matrix with exact limits and examples. Disable the affected route group and confirm v1 and management paths remain isolated.

<a id="m51a"></a>

## M51A · Authentication and authorization scenarios

After [M51](../phases/08-services.md#m51). Test login, permissions and credential expiry independently of host access.

- [x] **M51A.1** Separate simulator admission from application credentials. Support synthetic anonymous, API key, Basic, bearer, session cookie and scoped token profiles. Define credential locations, conflicts, issuer, audience, roles, tenant membership, resource ownership and required scopes.
- [x] **M51A.2** Script login, challenge, token issue, virtual expiry, refresh rotation, revocation, logout and rate limits. Reuse the [local identity work](../docs/oauth.md). Keep secret material in private handles. Permit rules to use approved claims and failure classes only.
- [x] **M51A.3** Build policy composition and decision previews with explicit denial precedence, short-lived grants and configurable application errors. Check resources before disclosure or mutation. Mask sensitive input and derived values across every surface.
- [x] **M51A.T** Exercise valid, missing, malformed, conflicting, expired, revoked, wrong-audience and wrong-tenant identities. Verify 401, 403 and 429 behavior, simultaneous refresh, lost refresh reply and interrupted logout. Search traces and exports for synthetic secret markers.
- [x] **M51A.E** Record the credential and permission matrix, distinguish simulated claims from verified formats and revoke the test issuer. Prove a scenario cannot acquire owner or model access.

<a id="m51b"></a>

## M51B · Images, multipart forms and attachments

After [M51A](../phases/08-services.md#m51a). Let files influence decisions without exposing a host file path.

- [x] **M51B.1** Stream multipart fields, repeated and mixed files, raw uploads and declared base64 fields into bounded per-run storage. Limit bytes per part, request and tenant, part count, header size, decoding work and incomplete uploads.
- [x] **M51B.2** Expose safe filename metadata, part order, detected and declared type, length, digest, image format, width, height and pixel count. Support synthetic PNG and JPEG cases, opaque document fixtures and explicit fixture labels for simulated content checks.
- [x] **M51B.3** Add private attachment references, authorized download and replacement, expiry, deletion and quota cleanup. Reject traversal, active previews and remote fetches. Permit approved synthetic fixtures in reviewed packs with provenance and integrity checks.
- [x] **M51B.T** Upload JSON plus an image and two documents. Vary only MIME, bytes, dimensions, duplicate names and quota boundaries. Reject truncated or mislabeled images, excessive expansion, foreign references and unsafe filenames. Cancel between parts and lose the final reply. Verify cleanup and reconciliation.
- [x] **M51B.E** Publish a parser and storage matrix including unverified media. Purge a run, reclaim reservations after restart and prove no raw file, token or private metadata remains in reports.

<a id="m51c"></a>

## M51C · Contracts and validation

After [M51B](../phases/08-services.md#m51b). Explain precisely why a request, response or event is invalid.

- [x] **M51C.1** Define a versioned schema subset for path, query, headers, cookies, nested bodies, files, responses and message payloads. Include required and nullable fields, types, formats, ranges, patterns, enums, array and object constraints, alternatives and unknown-field policy.
- [x] **M51C.2** Add reusable cross-field, conditional, collection and identity checks, explicit defaults and coercions, error ordering, fail-fast or bounded aggregation, localized messages and status mappings. Validate output before commit. Allow clearly labeled invalid application fixtures for negative tests.
- [x] **M51C.3** Extend reviewed OpenAPI import and export with a version and feature matrix, local references, examples and round-trip diagnostics. Show unsupported or lost constraints before activation. Generate positive, boundary and one-error-at-a-time test drafts for independent review.
- [x] **M51C.T** Compare a valid request with omissions, nulls, empty values, unknown fields, invalid file combinations and cross-field failures. Assert ordered codes and paths. Block a bad response, remote or cyclic reference, unsafe pattern and unsupported constraint. Cancel import without changing active rules.
- [x] **M51C.E** Record supported keywords and deliberate deviations. Show a hand-authored case catches a weakened imported schema. Restore the previous contract and rerun both versions.

<a id="m51d"></a>

## M51D · Conditional replies, streams and failures

After [M51C](../phases/08-services.md#m51c). Make a single route answer differently on every relevant input.

- [x] **M51D.1** Extend [matching](../docs/matching.md) with nested all, any and negation, existence, typed comparisons, bounded patterns, array quantifiers, captures, request history, time and seeded choices. Explain priorities, skipped predicates, conflicts, exhausted sequences and misses.
- [x] **M51D.2** Compose dynamic status, safe headers, cookies, JSON, text, binary, multipart responses, generated collections, SSE and NDJSON. Use typed escaping, conditional fields, bounded loops and weighted or sequential alternatives. Honor HEAD, empty responses, negotiation and cache validators.
- [x] **M51D.3** Schedule latency, jitter, throttling, retries, partial delivery, stream pauses, timeouts and disconnects at named boundaries. Attach faults by route, actor, occurrence or clock. Preview the plan, estimated cost and exact first difference for a changed request.
- [x] **M51D.T** Hold the route fixed and change a filter, header, nested value, attachment or claim separately. Test a tie, miss, invalid output header, seeded retry, 304, slow consumer and cancellation before and after headers. Compare independent bytes, logical events and final dispositions.
- [x] **M51D.E** Reproduce a failure from its seed and input revision. Disable injection and replay the ordinary response. Preserve provider stream and v1 framing regressions.

<a id="m52"></a>

## M52 · Virtual data and stateful APIs

After [M51D](../phases/08-services.md#m51d). Make writes, queries and retries agree.

- [x] **M52.1** Use embedded SQLite by default for saved projects and opt-in in-memory or disposable seeded runs. Generate editable REST endpoints from isolated collections, relationships, fixture seeds, generated IDs, uniqueness, foreign keys, TTL, counters, ownership and per-actor sessions. Support CRUD, partial updates, transactional batches, snapshots, reset and independent forks.
- [x] **M52.2** Implement typed filter operators, search, sorting with a stable tie-breaker, projection, offset and cursor pagination, totals and aggregates. Scope rows and fields before filtering or counting. Bound cost and reject unknown operators and stale cursors.
- [x] **M52.3** Apply state-dependent validation and conditional writes with revisions, preconditions, idempotency keys, durable receipts for retained runs and a bounded queue for committed events. Define concurrent conflicts, expiration, cancellation and uncertain delivery.
- [x] **M52.T** Save a form POST, restart, fetch, PATCH, PUT and DELETE from another client. Contrast an ephemeral restart. Run the [order cases](../docs/service-scenarios.md#cases), including identical sort keys, cross-tenant totals, a stale update and two buyers racing for one item. Drop the response after commit, retry, restart a retained run and verify one order and one event record.
- [x] **M52.E** Compare state and receipts with independently computed results. Restore a checkpoint into a separate run, invalidate old handles and demonstrate quota recovery without touching another tenant.

<a id="m52a"></a>

## M52A · Studio and AI operator controls

After [M52](../phases/08-services.md#m52). Design and operate the same service visually or through a scoped assistant.

- [ ] **M52A.1** Build SolidJS and TypeScript forms, rule tables, branching flows, fixture and validation editors, source view, sample requests and a decision inspector. Support templates, cloning, undo, dry run, side-by-side input changes, revision history and accessible keyboard operation. Follow D04 with pnpm.
- [ ] **M52A.2** Expose equivalent versioned operations through CLI, local control and opt-in MCP with capability discovery, structured errors and audit receipts. Separate read, draft, test, activate, answer, change state and export permissions. Let owners delegate bounded automatic action or require approval of an exact diff.
- [ ] **M52A.3** Extend the [manual queue](../docs/manual.md) to pause, claim, suggest, edit, approve, reject, step, resume or cancel unsent actions. Allow takeover and immediate revocation. Save a reviewed intervention as a rule and regression case. Keep unattended tests deterministic.
- [ ] **M52A.T** Author the same order flow through Studio and a scripted assistant. Compare normalized plans and independent client output. Race two editors, revoke a lease midstream, change a draft after approval, attempt a forbidden export and inject instructions in an attachment. Verify one outcome and no privilege change.
- [ ] **M52A.E** Demonstrate a complete keyboard workflow, offline CLI parity, owner takeover and rollback after assistant loss. Record unsupported operations and run D04 on dependencies and shipped assets.

<a id="m52b"></a>

## M52B · Database Studio, migration and recovery

After [M52A](../phases/08-services.md#m52a). Manage a saved backend without operating a database server.

- [ ] **M52B.1** Provide a table and relationship editor, nested document inspector, indexes, generated and computed fields, constraints, cascade policies, aggregate views, import mapping, bulk edits and versioned schema migrations. Preview row counts and destructive changes before applying.
- [ ] **M52B.2** Add durable jobs, attachment integrity, bounded history, retention controls, read-only inspection, consistent private backups and separately screened synthetic seed export. Associate stores with project identities across moves, branches and clones.
- [ ] **M52B.3** Expose restore into a copy, snapshot comparison, isolated forks, scoped purge, reset and startup reconciliation through Studio and management tools. Reject unavailable storage explicitly. Do not downgrade persistence silently.
- [ ] **M52B.T** Run S01 and S14. Compare memory and disk results before restart. Migrate related rows and blobs, interrupt each write boundary, deny a stale restore, test exhausted space and a corrupt backup. Verify no orphan references after a crash.
- [ ] **M52B.E** Document durable and ephemeral fields, schema downgrade limits and measured storage costs. Restore a prior version independently, reopen the project and compare IDs, values, receipts and pending jobs.

<a id="m53"></a>

## M53 · General WebSocket services

After [M52B](../phases/08-services.md#m52b). Simulate a live application without a provider-specific session.

- [ ] **M53.1** Support separate WebSocket paths, upgrade policy, origin, subprotocol, synthetic auth, session lifecycle, heartbeat, close codes and expiry. Expose typed text, JSON and binary messages with validation, fragmentation limits and state per connection.
- [ ] **M53.2** Add subscriptions, rooms, targeted delivery, broadcasts, acknowledgments, ordered sequence numbers, replay windows and resume cursors. Control delays, loss, duplication, reordering, backpressure and disconnects with a virtual clock and bounded queues.
- [ ] **M53.3** Extend Studio, CLI and delegated tools with message matching, event scheduling, send and close controls, an inspectable bidirectional timeline and intervention on pending messages. Keep application events separate from protocol control frames.
- [ ] **M53.T** Use independent browser and headless peers. Exercise two rooms, unauthorized upgrade and subscription, malformed input, fragmented binary, paused reader, expiry, disconnect before acknowledgment and resume inside and outside the window. Compare recipients and event IDs.
- [ ] **M53.E** Report negotiated features and bounded cleanup. Drain sockets, revoke a subscription and disable the new adapter while preserving M41 provider behavior.
