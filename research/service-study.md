# From a mock endpoint to a reproducible application backend

[Roadmap](../ROADMAP.md) · [Design and acceptance cases](../docs/service-scenarios.md) · [Proposal register](../DECISIONS.md#service-proposal) · [Study checks](../evidence.md#plan-002)

**31 December 2026 · Design study.** The unit a team should be able to clone is a working simulation project. It contains the service design, data model, examples, client collections, tests and documentation. It can answer a real local client without a model, database server, GitHub connection or paid account. A person or an assistant should be able to change one rule and see which requests, data, tests and documentation would change.

This study compares published documentation and existing repository interfaces. No competitor software, payment, cloud provider, repository write or benchmark was used to establish these findings. The scenarios below are original synthetic exercises. External links identify the references consulted, not frozen conformance targets.

## What to learn from existing tools

| Reference | Observed design | Consequence for AntiGem Mock |
| --- | --- | --- |
| [Postman Native Git](https://learning.postman.com/docs/use/native-git/overview) and [Bruno repository strategies](https://docs.usebruno.com/git-integration/git-strategies) | API artifacts can live in a developer's working tree. A collection can travel beside product code or in a dedicated repository. | Let a user select a project subdirectory or a standalone repo. Store ordinary reviewable files. Make a local Git workflow fully usable without account linking. |
| [Postman workflows](https://learning.postman.com/docs/tests-and-scripts/running-collections/building-workflows), [test scripts](https://learning.postman.com/docs/tests-and-scripts/write-scripts/test-scripts) and [schemas](https://schema.postman.com/) | A collection can carry reusable tests and select subsequent requests. File format and runtime behavior are separate compatibility problems. | Preserve stable request IDs, variable scope and inheritance. Show a conversion report for every script and unsupported feature. Test both file round trips and executed behavior. |
| [WireMock matching](https://wiremock.org/docs/request-matching/) and [scenarios](https://wiremock.org/docs/stateful-behaviour/) | Matchers cover multiple request sources including multipart. Prior interactions can change which reply is eligible. | Build one typed view per operation, provide a comparison inspector and separate a finite workflow state from an arbitrary number of saved resources. |
| [MCP tools, 2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) | Tool discovery, JSON schemas and structured results support machine-driven interactions. | Use a small discoverable management surface, explicit scopes, previewable changes, paginated resources and receipts. Keep the existing simulated peer separate from management authority. |
| [OpenAPI 3.1.1](https://spec.openapis.org/oas/v3.1.1.html), [JSON Schema validation](https://json-schema.org/draft/2020-12/json-schema-validation) and [AsyncAPI 3.0.0](https://www.asyncapi.com/docs/reference/specification/v3.0.0) | HTTP operations, value constraints and asynchronous messages have distinct representations. | Generate views of a single versioned plan. Carry cross-request logic, data rules and timing in a linked implementation guide. Reject silent loss on import. |

## Real workflows and the tests they imply

### Checkout, retries and concurrent stock

[Stripe's idempotency reference](https://docs.stripe.com/api/idempotent_requests) distinguishes reused requests from conflicting parameters and failures before execution. A response cache keyed only by URL would give the wrong answer. For our shop, authorize the buyer, normalize the validated body, look up a scoped operation key and compare its input fingerprint before repeating work. A fresh purchase reserves stock, creates an order and appends an event in one transaction. A failed validation consumes no stock. A disconnect after commit leaves a receipt. A retry returns that order. A competing purchase cannot sell the last item twice.

A payment simulator needs pending, approved, refused and uncertain outcomes. Keep any slow decision outside the transaction. Recheck the reservation version on return. Exercise delayed and duplicate notifications with a local receiver using [Stripe's webhook model](https://docs.stripe.com/webhooks) as a reference. Observe the order, inventory and notification count independently. A success status alone cannot prove them.

### Tenant administration and large catalogs

[Shopify's pagination guide](https://shopify.dev/docs/api/usage/pagination-graphql) shows how clients advance using a page boundary returned with the results. Use a synthetic catalog with equal prices, overlapping names, two shops and a product hidden from one role. Authorize before calculating totals. Bind an opaque cursor to a specific filter, sort, tenant and dataset revision. Define the response when a product changes between pages. Compare the full sequence of IDs against a separately sorted fixture. A reused cursor must never change tenant or widen permissions.

The same data can power an HTTP list and a GraphQL query with nested sellers. A shared data model does not imply identical errors, pagination envelopes or null propagation. Test the exact shapes a client sees.

### Media processing and asynchronous work

[HTTP semantics](https://www.rfc-editor.org/rfc/rfc9110.html) and [multipart forms](https://www.rfc-editor.org/rfc/rfc7578.html) motivate separate handling of methods, representations and repeated form parts. A seller posts a listing with repeated tags, a structured field, two images and a PDF. Reject an invalid second image without leaving the first attached. A valid upload can return a job ID. Poll status, stream progress, cancel, resume after restart and download the generated thumbnail. Check lengths and identities against reviewed synthetic bytes. Simulate the processor first. A separately authorized worker may later produce the output.

### Messaging, recovery and live dashboards

[WebSocket framing](https://www.rfc-editor.org/rfc/rfc6455.html), [server-sent events](https://html.spec.whatwg.org/multipage/server-sent-events.html) and [Socket.IO delivery guarantees](https://socket.io/docs/v4/delivery-guarantees/) describe different client contracts. In particular, ordered delivery and durable redelivery are distinct. Assign an application event ID to each committed change. Track subscriber offsets, retention and explicit recovery. Force a disconnect after delivery but before acknowledgment. Check deduplication and the full refresh path for an expired cursor. Never claim an event was displayed solely because a server write succeeded.

### Versioned collaboration

The [GitHub contents API](https://docs.github.com/en/rest/repos/contents) models updates to individual files. A project change can affect a schema, workflow, fixture, assertion and generated guide together. Prefer a single local tree and commit, with a reviewed path list and a [fast-forward Git push](https://git-scm.com/docs/git-push). Test two authors changing the same contract, a renamed route referenced by a collection and an interrupted push. Preserve both edits, fetch the actual tip and require a new review on divergence. [GitHub push protection](https://docs.github.com/en/code-security/concepts/secret-security/push-protection) supplements local screening. An export must be safe before any network call.

## What can be reused

| Existing evidence | Reuse | Gap to verify separately |
| --- | --- | --- |
| [M42 custom routes](../docs/custom-apis.md) | Declarative validation, review digest, revision swap, limited OpenAPI examples and six response formats | V1 has a fixed prefix, constrained query and header rules and finite replies. General methods, arbitrary application auth, multipart, mutable CRUD and full validation need new contracts. |
| [M14 rules](../docs/matching.md), [M16 sessions](../docs/sessions.md), [M23 queue](../docs/manual.md) | Typed comparisons, actor scope, optimistic revisions, checkpoints and time-limited intervention | A session cursor is insufficient for joins, uniqueness, multiple resource writes and retry-safe events. |
| [M41 realtime](../docs/realtime.md) and [M40 media](../docs/media.md) | Existing peer tests, controlled timing, fixture handling and bounded backpressure | General rooms, resumption, message validation and upload transactions need independent clients. |
| [M31 MCP](../docs/mcp.md) and [M44 runner](../docs/runner.md) | Stdio transport, handbook resources, deterministic selection, exit codes and reports | Give delegated operators their own authority. Exercise actual clients, storage and deliveries alongside logical replay. |
| [M30 worker](../docs/workspaces.md) and [M46 boundaries](../docs/boundary-review.md) | Explicit isolated jobs, recovery and independent observation | Existing evidence covers constrained Linux fixtures only. It gives no assurance about arbitrary shell commands, other systems or new runtimes. |

## Engineering choices to test

- **Storage.** A plain file per row makes multi-record atomicity difficult. A live database in Git creates opaque diffs and risks losing associated state. [SQLite WAL](https://www.sqlite.org/wal.html) has checkpoint and side-file considerations. Use private local SQLite by default for saved service projects, a separate deterministic export for approved synthetic data and [consistent backup](https://www.sqlite.org/backup.html) for private recovery. Compare both storage modes under the same operation sequence, failed migration and sudden shutdown.
- **Code and actions.** Prefer typed workflow nodes for common operations. Evaluate a separately isolated JavaScript engine with [QuickJS resource controls](https://bellard.org/quickjs/quickjs.html) against dependency, license, portability and interruption requirements. [Node's VM documentation](https://nodejs.org/api/vm.html) warns against relying on its contexts for security. Follow [OWASP command guidance](https://cheatsheetseries.owasp.org/cheatsheets/OS_Command_Injection_Defense_Cheat_Sheet.html) on avoiding shell composition. Treat executable approval, runtime confinement and permission to disclose a result as separate decisions.
- **Protocol scope.** Pin per-operation profiles after reviewing [GraphQL](https://spec.graphql.org/October2021/), [gRPC](https://grpc.io/docs/what-is-grpc/core-concepts/), [SOAP](https://www.w3.org/TR/soap12-part1/) and [MQTT](https://mqtt.org/mqtt-specification/). Start from incompatible cases such as a partial GraphQL result, a failing gRPC trailer, a SOAP fault or a resumed MQTT session. Preserve the native observation instead of converting every exchange to a success/failure boolean.
- **AI iteration.** Compare a person and a scripted MCP client on the same change. Measure steps, time to first successful request, changed files, context bytes, rejected actions, replay equality and whether an independent client detects a deliberately wrong answer. Freeze thresholds and target before measuring. The user's expectation that AI will drive most work is a design priority, not measured usage.

## Adoption test

Clone a synthetic shop, start it offline, create and retrieve an order across restart, reproduce a failing retry, have an assistant propose a fix, inspect and apply the diff, rerun the collection, regenerate docs and share the sanitized project through a disposable local remote. A second clean clone must run using only its declared dependencies and local test identities. The [case matrix](../docs/service-scenarios.md#cases) specifies the observable outcomes. No new software support is claimed by this study.
