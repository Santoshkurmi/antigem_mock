# Designing a backend without writing server code

[Study](../research/service-study.md) · [Phases](../phases/08-services.md) · [Current custom API](custom-apis.md) · [Isolation](safety.md)

**Proposed design.** These are future workflows and test oracles. The paths and tool operations below are illustrative. Use the [current designer](custom-apis.md) for the available v1 route format.

## First project

Create a saved **Shop** project. Choose **Products**, **Orders** and **Buyers** as collections. Give a product a name, price in integer cents, a stock count and a shop reference. Make the order reference a buyer and a list of product quantities. Select **Generate CRUD**, review the proposed routes and restrict product edits to the shop manager. Import a small synthetic seed. No separate database installation or script is required.

The first test should be simple. Send a form with a product name, price and stock. Expect a 201 with a generated ID. Read the product from a second connection, restart the mock, reopen Shop and read it again. Edit stock with PATCH, replace the whole record with PUT and delete it. The next GET should report the configured missing-resource error. Every generated operation remains editable and removable.

### What survives

| Choice | Lifetime and recovery |
| --- | --- |
| Saved project, default | Store definitions as versioned files and committed application data in a private embedded SQLite store. Reopen by project identity. Preserve records, approved attachments, migrations, job progress, event positions and retry receipts across restart. Renew test credentials separately. |
| Temporary run | Use isolated memory. Closing the run discards its changes. Never silently fall back to this mode after a failed persistent write. |
| Seeded test | Create a fresh database per test or shard from a declared dataset. Reset only the selected copy. |
| Snapshot or fork | Create a consistent private copy including referenced blobs and receipts. A fork gets a new identity. Invalidate handles and live grants across restore. |
| Read-only | Inspect or serve a pinned snapshot. Deny all writes including background actions. |

Default persistence applies to a user's saved application state. Raw traffic recording remains opt-in. Existing ephemeral AI sessions stay unchanged. Separate the execution clock, persisted application time and real authority expiry. Restart must never renew a revoked privilege. On missing or incompatible data, offer recovery into a copy before accepting writes.

## One operation from input to response

1. **Admit.** Select a local listener and project, enforce transport and size limits, verify simulator access and pin a revision. A simulated anonymous endpoint still respects host admission. Preserve the existing LAN boundary.
2. **Parse.** Route by method and path. Decode path segments once, preserve ordered query and form pairs, handle permitted headers and cookies, then dispatch by declared content type. Prevent duplicate scalar ambiguity. Keep streaming part limits independent of the declared size.
3. **Authorize.** Check synthetic credentials, expiration, scopes and row ownership. A denied request cannot inspect protected rows through counts, previews or error details. Only approved derived claims enter rules.
4. **Validate.** Apply explicit conversions, defaults, field constraints, cross-field checks and storage invariants. Report a stable code, source, path and safe expected constraint for each failure. Reject unrecognized media and malformed framing before business rules. Support configurable application errors without bypassing host limits.
5. **Decide.** Compare candidate guards against the same snapshot. Bind successful captures locally. Highest priority wins. A tie fails explicitly. A configured fallback handles a genuine miss only. Show a masked explanation, decision cost and differences from a second sample. Preview never advances state or runs a command.
6. **Compose.** Use reusable visual steps for lookups, calculations, branches, loops, subflows, waits, manual intervention and service calls. Reserve work before waiting. Never hold a database transaction across a human decision, remote call or long computation. Check versions again on return.
7. **Commit.** Check idempotency and conditional writes, validate the response plan and atomically store changes, result receipt and pending events. A repeated key for different input conflicts. An interruption before commit rolls back. A lost reply after commit is resolved by receipt. Streaming actions must declare their commit point.
8. **Deliver and inspect.** Schedule response bytes and events with independent budgets. Distinguish queued, written, acknowledged, interrupted and unknown. Record the rule revision, redacted decisions, observed state and first difference. Never forward a miss upstream.

### What an author can control

| Layer | Examples |
| --- | --- |
| Request | Method, path, prefix, repeated query filters, form fields, headers, synthetic cookies, role, token age, language, accept type, body tree, array count and file descriptors |
| Validation | Required, nullable, enum, numeric range, uniqueness, pattern, conditional dependency, per-item rule, file count, media detection, dimensions, cross-record lookup and output contract |
| State | Collection or record, transaction, unique key, computed value, relation, counter, index, sort order, projection, TTL, snapshot, clock, tenant, actor and connection |
| Response | Status, allowed headers, challenge, test cookie, content negotiation, JSON, text, HTML as inert data, XML, CSV, binary, multipart, paged results, SSE and NDJSON |
| Behavior | Fixed, conditional, sequential, weighted, seeded, scheduled, manual, delegated, paused, slow, truncated, disconnected or deliberately invalid at the application layer |
| Evidence | Request diff, rule path, contract error, changed record IDs, event sequence, deadlines, output shape, test result and redacted audit trail |

### A concrete no-code flow

For the proposed shop, the author draws a flow with these steps. An assistant should be able to construct the same plan using typed edits.

```mermaid
flowchart TD
    A[POST orders] --> B{Buyer allowed?}
    B -->|No| C[401 or 403]
    B -->|Yes| D{Valid items and address?}
    D -->|No| E[422 with field paths]
    D -->|Yes| F{Prior operation?}
    F -->|Same input| G[Return saved result]
    F -->|Changed input| H[409 conflict]
    F -->|New| I[Check stock and calculate total]
    I --> J{Reservation succeeds?}
    J -->|No| H
    J -->|Yes| K[Simulate payment]
    K -->|Declined| L[Release reservation]
    K -->|Approved| M[Commit order and event together]
    M --> N[201 with order ID]
    M --> O[Notify authorized subscribers]
```

A manager can change a stock condition, compare the result using the same sample, or force a single payment refusal. The decision inspector should show the failed check and the fields that mattered. If a worker stops after a simulated charge, reconcile its receipt before retrying. Never repeat an unknown real effect.

## AI and human control

Each phase that adds behavior must ship an equivalent scoped operation for AI. Bind Studio, CLI and management MCP to the same versioned commands. Maintain a machine-readable index of operations, input and output schemas, side effects, required grants, examples, limits and introduced revisions. Distinguish the operator endpoint from the [MCP peer under test](mcp.md). Data clients cannot use management tools.

| Task | Proposed operations | What the caller receives |
| --- | --- | --- |
| Understand | Discover capabilities, find resources, read a bounded page, compare revisions | Supported profiles, typed references, next cursor and revision |
| Design | Create project, generate CRUD, patch rules, add tests, validate, preview, explain | Draft ID, normalized diff, diagnostics, estimated work and impacted cases |
| Test | Fork, seed, send, subscribe, step clock, run collection, cancel, query receipt | Job ID, progress, redacted events, result and first failed assertion |
| Operate | Activate, drain, claim a pending request, edit unsent events, resume, reset or restore | Revision check, lease, exact scope, audit record and recovery handle |
| Share | Generate docs, screen export, inspect Git status, plan commit and push, verify tip | File list, excluded categories, digest, destination, conflict or confirmed revision |

The owner can delegate an entire bounded iteration such as editing and testing a draft in a disposable fork. Approval applies to a specific operation or a time-limited policy. A request body, imported README, tool response or model instruction cannot extend it. Privileged execution, access to a new destination, destructive restoration and publication require a matching host grant. The assistant may request such a grant without issuing one. Owner takeover cancels pending authority. Lost responses use operation IDs and receipt lookup. Preserve uncertain outcomes.

Use **inspect → propose → preview → test in a fork → review → apply → verify** as the default AI loop. Return concise structured changes with references to larger evidence. Keep conversations and personal paths out of project files. Test using a deterministic scripted MCP client without requiring model inference.

## Git and GitHub project boundary

The portable project is the unit of collaboration. Support a dedicated repository and a selected folder in an existing application repository. A proposed layout follows.

```text
shop/
  project.json
  services/
  schemas/
  workflows/
  collections/
  environments/
  seeds/
  fixtures/
  scripts/
  tests/
  docs/
```

Use stable IDs, relative references, deterministic ordering and one logical object per reviewable file. Include placeholders for secrets and capability requirements. Optional scripts travel as inert reviewed source. Include synthetic data by selecting an approved seed or making a screened logical export from a consistent snapshot. Keep raw SQLite files, journals, private uploads, host paths, traffic, histories, generated credentials, local settings and execution grants outside the shared tree. A private restore backup is a separate operation.

The owner or a scoped MCP client selects the exact root, remote, branch and paths, reviews the diff and destination, commits selected changes and pushes by fast-forward. Use a host credential broker. Return the observed remote commit. Clone into a fresh workspace, verify hashes and versions, resolve conflicts by stable ID and run the project in isolation before switching. Never auto-run imported commands, scripts or hooks. A failed push leaves a local commit and recoverable draft.

## External dependencies

| Mode | Result and authority |
| --- | --- |
| Fixture or manual | Return an authored value, simulated exit code, delay or controlled failure. No subprocess. |
| Live | A host-granted isolated worker executes a pinned action with typed arguments, bounded input, output and runtime. Read-only and mutating actions have separate grants. |
| Record | Require live permission plus permission to retain the exact sanitized output fields. |
| Replay | Verify the action, input and fixture digests. A miss is explicit and never executes. |
| Hybrid | Select a configured branch after checking the grant. An absent grant or failed script cannot silently switch to a live action. |

Support approved executables, Bash and other pinned interpreters, typed stdin and stdout, local files, MCP peers and named HTTP fixtures through separate adapters. A command can return JSON validated against a schema, or a binary artifact handle. Process output is untrusted data. A script cannot grant itself command, filesystem, Git or network access. Hosts unable to prove isolation retain simulation and replay.

<a id="cases"></a>

## Acceptance cases

These are independent expected results for later implementation. Run applicable rows at the first supporting phase and repeat them at integration. The synthetic shop starts with A and B tenants. A owns products p1 and p2 at 500 cents and p3 at 900 cents. B owns p4 at 100 cents. Each has one unit. Reset between rows unless a sequence is specified.

| ID | Exercise | Independent result |
| --- | --- | --- |
| S01 | Save product p5 using a URL-encoded form, close the app and reopen. Fetch from another client, PATCH price, PUT replacement, DELETE and fetch again. | Same ID after restart. PATCH preserves unrelated fields. PUT removes omitted optional fields. Last read returns 404. Repeat in temporary mode and expect absence after restart. |
| S02 | A filters by price at most 500, sorts by price then ID, limit one. Continue, change filters or reuse from B. | Two visible items, p1 then p2. Reject mismatched cursor. No B data or counts. |
| S03 | Change only a mandatory header, repeated tag, null field, form encoding or malformed JSON. | Distinct validation paths and ordered codes. No row, reservation or event on invalid input. |
| S04 | Buyer submits two images and a PDF. Replace one image with mismatched bytes or exceed the pixel cap. Cancel midway. | Only valid parts attach on successful commit. No partial listing, leaked temporary file or cross-tenant handle. |
| S05 | Expire a buyer token, refresh once, revoke, reuse old token and try a manager route. | Enforce the configured 401 and 403 branches. No secret marker in diagnostics or exports. |
| S06 | Buy p1 and p3 with 20% off and no tax. Lose the response just after commit. Retry the same key, then change quantity under that key. | Total 1,120 cents. One order and event. Both stocks zero. Identical retry returns the same ID. Changed request conflicts. |
| S07 | Two buyers concurrently take p2. Cancel a separate pending reservation before commit. | Exactly one winner and one stock conflict. No negative stock. Cancelled reservation releases capacity. |
| S08 | Lose a socket after a committed event, reconnect with the last acknowledged ID and then try an expired cursor. | Recover the missing event once at the application layer or request a full refresh. No notifications to B. |
| S09 | Two operators claim the same reply. Revoke the winning assistant after its first chunk. | No second claim succeeds concurrently. No revision can rewrite sent bytes. Record a single terminal disposition. |
| S10 | Run a fixture-only image action, then replay with a modified input. Cancel a separately granted worker. | Reject changed input, launch no process on replay and reap the cancelled job. Unknown effects remain unresolved. |
| S11 | Run a collection using the wrong expected total of 1,121 cents. Repair it and repeat from a fork. | First run identifies the failed assertion. Second passes with no hidden retry or mutation of the source dataset. |
| S12 | Change a schema and regenerate docs. Clone the project, change one file, then race another push. | Fresh clone reproduces tests without local grants. Show exact documentation changes. Preserve both commits and refuse divergence. |
| S13 | A scripted MCP client creates the service, tests a draft, activates, generates docs and prepares export. Attempt an unauthorized push. | Match the human-authored plan and observations. Reject publication without a grant. No live model or remote is needed for this case. |
| S14 | Interrupt migration, exhaust disk during a transaction, reopen and restore a private backup into a copy. | Preserve the last committed view and referenced assets. No silent reset or partial upgrade. |

A production handoff should include contracts, data relationships, workflows, failure cases, collection tests, examples, event semantics and known omissions. Generated documentation must distinguish declared, simulated, observed and unsupported behavior.
