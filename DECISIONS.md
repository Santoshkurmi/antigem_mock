# Decision register

[Home](README.md) · [Phases](ROADMAP.md) · [Handoff](progress.md)

**29 December 2026.** Record the decision maker, reason, date, consequences and conditions for revisiting a choice. Supersede an entry with a dated successor when evidence changes.

## Owner direction

| ID | Scope | Consequence |
| --- | --- | --- |
| D01 | Independent repository in `antigem/antigem_api_mock` | Develop separately. A user can test an unrelated application without installing AntiGem Agent. |
| D02 | Plan the full simulator before implementing it | Cover native provider formats, deep customization, user-controlled streams, tools, files, agents and testing. The planning baseline is complete. The owner has now requested implementation. |
| D03 | Commit and push after completion and testing | One phase per commit with a documented handoff. Continue to the next phase during an authorized implementation run. On 29 December the owner requested a verified push after each completed phase. This supersedes the original local-only instruction here. |
| D04 | SolidJS and TypeScript throughout the frontend. Never use React. | Includes the first inspector, dashboard, graph and timeline editors, widgets and previews. Use Solid-native or framework-independent libraries. Exclude React runtimes, wrappers, compatibility layers and embedded components. |
| D05 | MIT for original project material, selected 29 December 2026 | [License](LICENSE) and separate [Models.dev attribution](research/models-dev-LICENSE.txt). Review new third-party obligations independently. |

## Portable distribution after M49

**D06 · 31 December 2026.** The owner requested a single Rust executable, an illustrated handbook, AI access, updates and automated releases on version changes. Use the existing loopback Studio and scoped stdio MCP peer. Embed reviewed text and examples at compile time. Keep automatic installation opt-in, require a stable target-specific digest and offer an environment kill switch. Browser owners can request checks or disable the feature. The installer runs only through the CLI.

The initial [version file](version.json) and manual workflow dispatch rehearse builds. A subsequent reviewed version increase on main authorizes the [release workflow](docs/updates.md#cut-a-release) for that new version. Retain the original hold on the specific M49 archives. No signing or support commitment was made. Revisit this policy before adding another release source, privileged installer, platform target or signing service.

## Personal Studio and phone testing

**D07 · 31 December 2026.** The owner explicitly authorized publication of v0.1.1, an installer, automatic local sessions and a wildcard provider listener for phones. Use **AntiGem Mock** for the AI model simulator built primarily to test [AntiGem](https://github.com/antigem/antigem) chat. Retain the independent repository, executable and supported provider adapters. This updates the display name from the planning baseline.

Personal mode trusts processes on the computer. Use a private per-instance handoff, a separate same-origin Studio session, an explicit lock and `--require-key` for shared machines. Keep loopback as the default. `--host 0.0.0.0` exposes the provider and health check to private and link-local IPv4 clients. Keep owner controls local. Revisit the [network boundary](docs/safety.md#personal-computers-and-phones) before supporting untrusted networks or remote administration.

Ship the [six portable builds](docs/updates.md) with checksums, notices and a user-level installer. Verify the public installer after publication. This permission covers the new portable version only. Retain the M49 hold on the original archives and the experimental Android designation.

## M00 design freeze

29 December 2026 · Adopt R01–R09 for the [Linux preview](research/first-target.md) following the [reuse comparison](research/prior-art.md#selection). The project is **AntiGem API Mock** and the executable is `antigem-mock`. This is a local naming decision, without a public registry reservation. D04 and D05 are binding. New evidence can reopen an engineering choice without changing the owner requirements.

| ID | Proposed default | Reason and review trigger |
| --- | --- | --- |
| R01 | Rust library plus independent binary, Tokio, Axum and lower-level HTTP control for fault tests | Keep the small headless build usable without a UI toolchain. Revisit when protocol conformance or resource measurements demand it. |
| R02 | Shared typed scenario plan, adapter-owned wire format, retained native fields | Express a tool loop once and preserve provider-only behavior. A new format may need a new event type. |
| R03 | Versioned JSON data model with a safe YAML subset, JSON Schema and visual editor | One round-trip contract for humans and automation. Evaluate expression support against boundedness and diagnostics. |
| R04 | Vite build with pnpm for the SolidJS and TypeScript studio, assets embedded in an optional build | Evaluate keyboard editing, bundle size and graph library licensing before adoption. Keep a minimal text inspector available. |
| R05 | Ephemeral runs and bounded in-memory state by default, opt-in SQLite for saved projects | Reproduction should not require a database service. Introduce migration, backup and restore tests with the first persisted format. |
| R06 | Local offline execution, separate control authority, no host effects by default | Real clients can act on a response. Treat workspace execution and model integrations as distinct permissions. |
| R07 | Deterministic clocks and actor-local randomness, explicit trace replay | Reproduce concurrent bugs without relying on wall time. Verify schedule replay and version mismatches. |
| R08 | Independent protocol fixtures and pinned SDK consumers | Avoid sharing client parser assumptions with the simulated provider. Refresh evidence when an SDK, route, capability or codec changes. |
| R09 | Single-user desktop first, headless CI at the same time | Start with Linux x86_64 as a candidate reference target, add Windows, macOS, ARM64 and a container according to measured support. |

**Dependency policy.** Approve Rust standard library, Serde, serde_json, yaml-rust2, Tokio, Axum, HTTP utilities and platform entropy for the first path. Use test-only helpers for temporary storage and independent validation. Pin exact resolved dependencies and review notices before adding them. The headless binary requires no JavaScript runtime. SolidJS, TypeScript, pnpm and Vite are the first UI selection. Recheck bundle, graph libraries, licensing and keyboard behavior at M06 and M21. No external simulator is linked or copied. Keep model metadata attribution separate from the [original MIT grant](LICENSE).

**M01 · 29 December 2026.** Freeze the [reference compiler](checks/rustc.version) and [dependency inventory](release/dependencies.tsv). Pin the workspace minimum to Rust 1.97.0 and verify the full version for acceptance builds. Keep YAML optional, use Serde plus a bounded preflight for JSON, and use the event parser from yaml-rust2 before typed deserialization. The [replay contract](docs/replay.md) sets the initial limits and recovery boundary. The inventory includes the Unicode-3.0 and Zlib obligations. Revisit with package notices before distribution.

**M02 · 29 December 2026.** Use Tokio with Hyper HTTP/1 directly for this small service. A connection-level header timer, separate bounded accept loops and low-level stream tests are needed even on the first route. Defer Axum until more complex routing justifies another layer. No HTTP client dependency is enabled. Configure with monotonic TTLs, independent operator authority, generated test identities and a private Unix file as described in [the server guide](docs/server.md). Retain the headless replay in a build without server support.

**M06 · 29 December 2026.** The small inspector uses SolidJS 1.9.21, TypeScript 7.1.2, Vite 8.4.6 and the Solid Vite plugin 2.11.17. Pin the v1 Solid line for the selected plugin. The optional studio feature includes only three audited assets and uses owner bearer authorization in memory, exact same-origin requests and a restrictive content policy. Use headless Chromium via playwright-core for local tests. Review the expanded studio authentication and graph tooling again at M21.

**M14 · 29 December 2026.** Keep predicates declarative with a reviewed path subset. Use regex-lite with explicit compile and input limits and unicode-normalization for opt-in NFC. The updated locked inventory includes tinyvec and Unicode notice requirements. Do not evaluate arbitrary scripts or accept transport credentials as matchable values.

**M15 · 29 December 2026.** Use the in-tree [v1 expression evaluator](docs/templates.md). Input, depth, visit, iteration and byte ceilings bound evaluation. All operators are explicit. No runtime compilation or general scripting library is needed. Keep capture values out of explanations and provide a separate explicit preview.

**M15A · 29 December 2026.** Use bounded Rust iterators for large replies, independent payload and HTTP counters and a pinned whitespace tokenizer for exact synthetic counts. Add sha2 for streaming artifact digests. Raise the requested data send buffer from 32 KiB to 128 KiB after testing the 64 KiB chunk workload. Preserve the normal deadline and expose a separate operator timeout. [Runner instructions](docs/generators.md) and [measurements](evidence.md#run-m15a).

**M16 · 29 December 2026.** Use one in-flight reservation per key, run and actor for stateful scenarios. Persist opted-in session data with system SQLite via rusqlite and an exclusive private file lock. Old grants never reattach automatically. The independent observer owns effect verification. [Recovery contract](docs/sessions.md#optional-recovery-file).

**M19 · 29 December 2026.** Apply [indexed selection](docs/probability.md) and [virtual provider time](docs/timeline.md) to versioned fault policies. Give each campaign a separate draw domain so faults do not shift normal reply choices. Preserve the [driver's](docs/conversations.md) single-caller clock for fast protocol tests. Restrict raw protocol failures to a separate, one-shot loopback process. Normal clients cannot activate that process. Keep acknowledgment receipts independent of policy clearing to fence duplicate actions. [Fault matrix](docs/faults.md#fault-and-transport-matrix).

**M20 · 29 December 2026.** Use [integer virtual credits](docs/accounts.md) with explicit prices and opt-in durable holds. Cache metadata is per test grant, even when two keys share a wallet. Keep [OAuth fixtures](docs/oauth.md) in process memory and separate the owner decision route from public test-client exchanges. No real issuer, external callback or payment service is involved.

**M21 · 29 December 2026.** Serve the [studio](docs/dashboard.md) from the numeric loopback control origin with same-origin HTTP, explicit bearer credentials kept in memory and no query or cookie credentials. Distinguish owner and expiring viewer authority. Limit live subscriptions to two so ordinary management requests can proceed. Keep the safe summary export independent of any opted-in synthetic text. Use SolidJS signals and a bounded list with no additional frontend runtime.

**M24 · 30 December 2026.** Use the Rust parser, compiler and cursor for [authoring](docs/authoring.md). Keep safe YAML formatting round-trip checked. Embed lazy SolidJS views to keep the initial inspector under the existing 160 KiB threshold. Apply the same bound to each deferred module, audit every emitted asset for D04 and review the total at 768 KiB. No frontend compiler or assets are required by the headless runtime. A browser test verifies that the authoring module loads only when requested.

**M25 · 30 December 2026.** Keep the [workflow engine](docs/workflows.md) socket-free and fixture-only. Use stable node names, typed variables, explicit merge ownership and independently replayed checkpoint prefixes. Keep coordinates and breakpoints outside the behavior digest. Use the in-tree layout pass and accessible SolidJS outline with no additional runtime.

**M27 · 30 December 2026.** Use [bounded plain JSON packs](docs/packs.md) for logical text. Filter before retaining, require a human review and validate extracted rules against the typed source. No extraction to disk or automatic activation. Keep membership checks, integrity and attribution distinct. Unsupported artifacts and missing dependencies cannot grant new capabilities.

**M28 · 30 December 2026.** Keep the [synthetic tool registry](docs/toolbox.md) empty by default and separate from provider parsing. Use offers bound to a key, run, actor and revision. Require explicit control-plane decisions for writes. A claim from a client can never substitute for a peer receipt. Preserve ambiguous results through handler disablement and reconcile without re-execution.

**M29 · 30 December 2026.** Use key-and-run scoped [virtual trees](docs/projects.md) with canonical map keys, immutable entry references, a separate staged index, synthetic timestamps and exact operation receipts. A portable diff reconstructs both views independently of the host. No interpreter or filesystem dependency is available to fixture commands.

**M30 · 30 December 2026.** Enable the [disposable workspace CLI](docs/workspaces.md) only with the optional `effects` feature on verified Linux x86_64 hosts. Use Bubblewrap namespaces, a private tmpfs, handle-relative checks through rustix, seccompiler restrictions on leaf processes and a closed client. Keep the CLI separate from HTTP and require an explicit grant over the exact reviewed job. Other targets and unverifiable runtime ownership retain virtual mode. Review new platform profiles independently.

**M31 · 30 December 2026.** Support the [MCP peer](docs/mcp.md) over stdio and authenticated loopback HTTP. Pin stateless 2026-07-28 and initialization-based 2025-11-25 separately. Require explicit key, run and actor visibility. Keep sampling and elicitation off by default, and exclude real-file effects. Use base64 0.22.1 for binary resources and a separate pinned TypeScript SDK 2.6.0 test project outside the runtime.

<a id="m32"></a>

**M32 · 30 December 2026.** Use one [fixed virtual repair team](docs/team.md) per instance. Bind a dedicated model key to each instrumented actor generation. Keep the script and real coordinator on the same transition rules. Journal typed events separately from existing accounts and conversations so a restart can detach stale actors without retaining prompts or credentials. Revisit the graph and delegation policy before admitting user-defined roles or real effects. [Linux evidence](evidence.md#run-m32).

<a id="m33"></a>

**M33 · 30 December 2026.** Use a closed repair scenario with separate protocol authorities. Only the originating peer can settle a run. AG-UI reads existing evidence. Keep proposed diffs and approval traffic virtual. See the [method ledger](docs/agent-protocols.md#method-and-event-coverage). [Evidence](evidence.md#run-m33).

<a id="m34"></a>

**M34 · 30 December 2026.** Use the existing conversation driver for user scheduling and fact replacement. Validate app observations through JSON lines. Rebuild only the synthetic prefix and keep real application state with its owner. See [adapter and recovery](docs/journeys.md#adapter-contract). [Evidence](evidence.md#run-m34).

<a id="m35"></a>

**M35 · 30 December 2026.** Separate the reviewed expectation digest from the trace. Require complete source windows and a bound proposal, grant, receipt and probe for each verified effect. Report absent evidence separately from observed failures. [Assertion contract](docs/assertions.md). [Evidence](evidence.md#run-m35).

<a id="m36"></a>

**M36 · 30 December 2026.** Keep aliases in a reviewed overlay on the local catalog. Only an explicit presets scope plus an OpenAI test label selects that provider. Preserve existing Chat controls and isolate versioned JSON additions. An intentional stream abort must wait for its preceding HTTP/1 bytes to flush. [Coverage](research/preset-coverage.tsv). [Evidence](evidence.md#run-m36).

<a id="m37"></a>

**M37 · 30 December 2026.** Bind each cloud profile to one dedicated key and tenant. Require a local signing scope and separate model schemas for Bedrock. Use independently decoded finite frames and an inert async destination. [Reference matrix](docs/cloud.md). [Evidence](evidence.md#run-m37).

<a id="m38"></a>

**M38 · 30 December 2026.** Use one virtual node per local-only key with a shared provider clock. Reserve memory before warming, evict only idle instances and bind continuations to live instance IDs. [Profile ledger](docs/local-models.md#tested-route-subsets). [Evidence](evidence.md#run-m38).

<a id="m39"></a>

**M39 · 30 December 2026.** Use deterministic coordinates and per-key collection revisions. Require a current UTF-8 byte span for each verified citation. Separate the scenario draw from response confidence and keep [decision contracts](docs/retrieval.md#documents-and-decisions) distinct. [Evidence](evidence.md#run-m39).

<a id="m40"></a>

**M40 · 30 December 2026.** Confine references to the issuing key and local origin. Keep media bytes in bounded memory with no runtime disk store. Separate callback delivery from render outcome and checkpoint only synthetic pending intent. [Asset inventory](docs/media.md#asset-provenance-and-checks). [Evidence](evidence.md#run-m40).

<a id="m41"></a>

**M41 · 30 December 2026.** Gate duplex support behind the optional realtime feature and explicit transport switches. Use a bounded application window, virtual event deadlines and independent peer tests. Keep WebRTC separate from JSON socket profiles. [Transport matrix](docs/realtime.md#revision-and-transport-matrix). [Evidence](evidence.md#run-m41).

<a id="m42"></a>

**M42 · 30 December 2026.** Keep the declarative API independent of extensions. Use portable Wasmi dispatch, deny start functions, imports, tables and floats, and cap module bytes, integer interface, memory, execution fuel, concurrency and deadline. Approve the exact module bytes through owner control. [Extension contract](docs/custom-apis.md#optional-webassembly). [Evidence](evidence.md#run-m42).

<a id="m43"></a>

**M43 · 30 December 2026.** Place optional inference in a non-default workspace member with its own bridge feature. Require an empty environment, exact loopback address and request review, separate result approval and explicit identity consent. Proposals are inert text and never tool grants. [Boundary](docs/inference.md). [Evidence](evidence.md#run-m43).

<a id="m44"></a>

**M44 · 30 December 2026.** Keep scheduling and comparisons in the socket-free Rust library. Separate ephemeral hosts from logical matrix cases. Report attempts and capability exclusions explicitly. Use SolidJS for interactive review and a script-free accessible HTML export. [Offline recipe](docs/runner.md#pinned-offline-ci-recipe). [Evidence](evidence.md#run-m44).

<a id="m45"></a>

**M45 · 30 December 2026.** Measure service, caller and renderer separately. An owned ephemeral target and a closed [manifest](checks/load.json) keep load generation scoped. Enforce IPv4-only sockets in the Linux browser checks after detecting a blocked Chromium IPv6 reachability probe. [Evidence](evidence.md#run-m45).

<a id="m45a"></a>

**M45A · 30 December 2026.** Require the paired network audit and timing run on a single machine with one pinned executable and plan. Use the four-vCPU Linux runner for the [qualification](evidence.md#run-m45a). Keep measurements made under other host restrictions separate. Descriptor sampling may classify a denied read as teardown only after observing child exit. Keep live denials fatal. [Procedure and limits](docs/qualification.md).

<a id="m46"></a>

**M46 · 31 December 2026.** Reserve private migration backups exclusively, keep incomplete snapshots for operator review and inspect all Studio downloads before creating a file URL. The [boundary review](docs/boundary-review.md) limits acceptance to synthetic single-user operation on Linux. [Evidence](evidence.md#run-m46).

<a id="m47"></a>

**M47 · 31 December 2026.** Check exact request bodies before comparing decoded fields. Keep version-specific iterator counts and errors explicit in the [client matrix](docs/clients.md). Maintain separate SDK, raw protocol and unverified external rows. [Evidence](evidence.md#run-m47).

<a id="m48"></a>

**M48 · 31 December 2026.** Use unsigned, offline review archives for Linux x86-64. The Studio profile enables server, YAML, realtime and extensions while the real workspace worker and inference companion stay separate. Record Linux ARM64 as a native packaging rehearsal and Windows and macOS as source checks only. [Target boundaries](docs/packaging.md#platform-boundaries) follow R09. A checksum identifies a build without authorizing distribution. [Evidence](evidence.md#run-m48).

<a id="m49"></a>

**M49 · 31 December 2026.** Hold distribution of 0.1.0 for Linux x86-64. The [candidate](release/candidate.json) passed the declared offline gates. Keep internal evidence limited to these two unsigned builds and their pinned clients. The [decision and maintenance queue](docs/release.md) cover unresolved notice and provenance review, native platform limits, withdrawal, support scope and the recovery owner. Only the owner-requested source commit and push are in scope. [Evidence](evidence.md#run-m49).

## Service project direction

**D08 · 31 December 2026.** The owner requested the [study](research/service-study.md), a phased expansion and sequential implementation with one verified source commit and push per completed phase. Saved projects must persist by default without a separately managed database. Support no-code authoring, conditional services, live events, validation, a collection client, optional scripts and approved commands, documentation and user-owned GitHub storage. Make all workflows accessible to authorized AI assistants through MCP. Preserve D01, D03, D04 and the existing AI demo. The source push instruction applies to this repository. It grants no publication, execution or unrelated repository access to a user project.

<a id="service-proposal"></a>

## Service design proposals

**31 December 2026 · Pending implementation review.** [Design](docs/service-scenarios.md) and [checks](docs/verification.md#service-regressions). The following choices are proposals. Record each resolution with its evidence and recovery procedure.

| Review point | Proposed default | Question to resolve |
| --- | --- | --- |
| [M50](#m50) | Opt-in service profile and separate management transport | Revisit when an additional adapter is ready for qualification. |
| [M52](#m52) and M52B | Private SQLite per saved project | Verify moves and migration before permitting changes to a saved store layout. |
| M51–M53 | Typed adapters, explicit matching and bounded event delivery | Which inputs and failure paths can be represented losslessly and which require an unsupported result? |
| M54–M56B | Shared typed commands, isolated client, optional JS and per-action workers | Which runtimes and host boundaries can be independently verified, disabled and recovered? |
| M57–M58 | Independently selectable protocol profiles | Which versions, client libraries, transports and feature subsets pass the matrix? |
| M59–M67 | Generated contracts, user-controlled Git, scoped GitHub adapter and independent MCP review | What is safe to export, which external grants exist and which builds have enough evidence to distribute? |

<a id="m50"></a>

## M50 service profile

**31 December 2026.** Use [a separate launch profile](docs/services.md) with a default key limited to the service namespace, an explicit AI switch, no general socket adapter and the established loopback data and owner listeners. Share the M42 parser and encoder for declarative routes. Keep its model and extension bindings in the original API pending a separate capability decision. Pin named service runs to a revision and reject stale continuations. A single atomic swap and one rollback slot keep interrupted draft review independent of live operation.

The [operator](docs/services.md#mcp-operator) uses a separate stdio invocation, the already reviewed local handoff, a fixed management route and read-only tools by default. The original fixture MCP peer cannot make an operator request. M50A adds portable files. M52 adds persistent application data. Restart currently forgets active service revisions. See [verification](evidence.md#run-m50).

<a id="m50a"></a>

## M50A portable design files

**31 December 2026.** Adopt a [dedicated project folder](docs/service-files.md) within a trusted parent on the Linux profile. Make service, request and test IDs independent of their local slot. A checked copy preserves identity and definitions. File revision and runtime revision are separate. Recheck the graph and exact reviewed result under a directory lock before installing a complete generation. Keep interrupted drafts separate. Require owner credentials on the control listener when a file root is bound. Keep project tools opt-in on the operator.

Store only screened declarative synthetic input. Runtime SQLite, credentials and local leases have no representation in this format. Use a typed migration for each future file version. Revisit locking on other filesystems or for untrusted concurrent writers and revisit data export before sharing records. [Checks](evidence.md#run-m50a).

<a id="m51"></a>

## M51 typed HTTP inputs

**31 December 2026.** Keep [typed HTTP](docs/service-http.md) opt-in through the nested `antigem.routes/v2` schema. Retain M42's separate v1 validation and wire behavior. Compile per-service methods, typed patterns, conversions and named selectors. Reject ambiguous matches and repeated scalars. Decode path separators separately from form and query data. Reserve authentication headers for host admission. Use an allowlist for client headers and fixture cookies. An input comparison reports names, shapes and differences without returning response bodies. [Evidence](evidence.md#run-m51).

Revisit accepted forms and binary descriptors at M51B and response composition at M51D. The filter syntax extracts operands. Row filtering requires the M52 store.

<a id="m51a"></a>

## M51A application identity

**31 December 2026.** Separate [host admission and application authentication](docs/service-identities.md) using the dedicated service key header on local service paths. Reuse the test-key generator and virtual clock. Bind an application identity to one named service, reviewed revision and host key ID. Short-lived opaque login, access, refresh and session material never represents an owner grant. Expose synthetic principal aliases in preview and management handles through opt-in MCP. Keep one-time credential retrieval on the owner listener only.

Prefer explicit invalidation on a revision change to accidentally carrying authorization into a changed policy. Revisit this rule before persistent application sessions. Keep provider OAuth and application claims separate. [Evidence](evidence.md#run-m51a).

<a id="m51b"></a>

## M51B private attachment batches

**31 December 2026.** Use [bounded upload batches](docs/service-uploads.md) for explicit v2 routes. Check split boundaries during transfer, verify the complete batch before storage and isolate file handles by service, key, run, actor and subject. Keep opaque downloads inert. An identical operation can recover the original files until modification or expiry. A new registration always receives fresh random references. The embedded synthetic chart is the only approved portable image reference in this profile. Extend the catalog only with reviewed provenance.

Adopt PNG 0.18.1 and jpeg-decoder 0.3.2 without parallel JPEG workers. Limit image dimensions, decoded memory, bytes and count independently. Revisit workloads and preservation when connecting uploaded records to M52. The initial store is process-local. [Evidence](evidence.md#run-m51b).

<a id="m51c"></a>

## M51C request and response contracts

**31 December 2026.** Keep [service validation](docs/service-contracts.md) separate from model output generation. Use one bounded schema compiler for input, output and inert event checks. Preserve null presence and report ordered paths without echoing unknown names. Validate input before extraction and output before committing application changes. Require an explicit negative fixture for deliberate output violations. Keep normalization opt-in.

Accept only the [documented OpenAPI profile](docs/service-contracts.md#openapi-feature-matrix) and reject an export that loses supported constraints. Emit examples as review drafts and compare against independent cases. Revisit the restricted exchange at M59. [Evidence](evidence.md#run-m51c).

<a id="m51d"></a>

## M51D reply selection and transfer

**31 December 2026.** Apply the existing bounded matcher to explicit service bindings and simulation hints. Preserve separate AI guard compilation. Scope history by owner, service and route. Reserve a successful selection before delivery so a lost reply can exercise a retry. Revisions reset history. Ties, misses and exhausted sequences never choose a fallback implicitly. A pull-driven body reports local production, interruption and cancellation separately from client evidence. Keep delays outside the registry lock. [Guide](docs/service-behavior.md) · [Evidence](evidence.md#run-m51d).

<a id="m52"></a>

## M52 persistent service records

**31 December 2026.** Apply D08 to generated application records. Use [private SQLite](docs/service-data.md#storage-and-sharing) by default, with explicit memory and seeded alternatives. A named startup slot chooses a portable design and a distinct storage identity. Keep the server's host-selected location outside project data. Preserve existing AI session defaults and ephemeral file grants.

Store bounded run images with counters, visible records, receipts and event groups in one SQLite transaction per accepted mutation. Authorize rows before query operations. Reuse the schema checker for record constraints and reserve the mount to prevent ambiguous custom routes. Fork a verified snapshot under a fresh run and invalidate earlier preconditions. Make incompatible definitions a visible migration requirement. Revisit image storage for larger workloads after measurements. [Evidence](evidence.md#run-m52).

<a id="m52a"></a>

## M52A API Studio and named delegation

**31 December 2026.** Use the [service editor](docs/api-studio.md) as the start page only for service-mode owners. Keep a single compiled plan across the forms, source, CLI and assistant. Load the API and original manual editors lazily and retain D04. Require a trusted launcher and a generation-bound server grant for named operators. Treat approved actions as single use. Retain only a bounded operation audit. The first held-response profile controls unsent synthetic text on declared branches. Avoid overlapping manual control and scheduled delivery faults. [Evidence](evidence.md#run-m52a).

<a id="m52b"></a>

## M52B database recovery

**31 December 2026.** Use [Database Studio](docs/database-studio.md) for scoped operations, reviewed table changes and synthetic seed selection. Keep private backups separate from seed export. Bind each restore to a matching model and an unused run. Restore job uncertainty explicitly. Keep attachment content and references inside the same durable transaction. Use targeted indexes and computed fields on bounded records. Migrate all datasets for one service in one commit. Record the approved successor definition in SQLite so a named startup can reconcile an interrupted handoff. [Recovery tests](evidence.md#run-m52b).

<a id="m53"></a>

## M53 general WebSockets

**31 December 2026.** Require the existing optional realtime feature, a reviewed service profile, scoped host identity and an explicit application subprotocol. [General WebSocket sessions](docs/service-sockets.md) own their sequence, room membership, queue, command and replay windows. Use the data listener only. Keep the operator console and application control events separate. Use the browser's protocol list for a short-lived synthetic key only on the exact local data origin. Keep recordings free of credential material. Revisit on a new framing version or any remote grant. [Evidence](evidence.md#run-m53).

<a id="m54"></a>

## M54 interactive test client

**31 December 2026.** Give the owner and each named grant generation an isolated, bounded [client](docs/api-client.md). The owner chooses an optional disposable peer at startup. Delegates can use only service routes on the simulator. Keep previews free of network effects and use the same prepared request for the actual transport. Return raw bytes as base64, consume the default response once and compare only explicitly kept results. Use a shared CLI, Studio and management MCP surface for cancellation and cleanup. Revisit destination policy before adding development services. [Evidence](evidence.md#run-m54).

<a id="m54a"></a>

## M54A portable collections and local execution

**31 December 2026.** Store inert [v1 collections](docs/collections.md) alongside existing request examples. Use stable IDs, explicit loop budgets and synthetic per-case identity bindings. Resolve public string variables separately from private credential handles. Keep each iteration on a fresh database copy unless it explicitly starts from a fork. Retain copies on request or for unresolved mutations. Refuse to replay a write after an interrupted transfer. Use only an existing actor-scoped receipt to continue. Keep jobs and checkpoints in memory. [Evidence](evidence.md#run-m54a).

<a id="m54b"></a>

## M54B checked request exchange

**31 December 2026.** Target an explicit [Postman 2.1.0, environment, cURL and OpenAPI subset](docs/collection-exchange.md#version-and-conversion-matrix). Stage conversion in the caller's private client with a bounded source, conversion report and field changes. Require an unchanged draft and review digest to accept. Treat cURL as data, deny implicit files and credential import, and preserve scripts only as inert source. Keep project saving, testing and service activation separate. [Evidence](evidence.md#run-m54b).

<a id="m54c"></a>

## M54C owner-granted development targets

**31 December 2026.** Keep the [approved target client](docs/client-targets.md) separate from simulator handlers. Use an owner-only startup file and two distinct approvals for access and capture. Restrict development profiles to explicitly opted-in TLS with private CA and numeric address pins. Use the existing rustls provider and add tokio-rustls 0.26.4 as an optional async adapter. Bind short-lived reviews to exact payloads. Reject all redirects and never retry uncertain writes. Leave private target files disabled on unqualified hosts. Keep single-peer inspection and retention opt-in too. [Evidence](evidence.md#run-m54c).

<a id="m54d"></a>

## M54D typed service workflows

**31 December 2026.** Compile the [workflow graph](docs/service-flows.md) alongside the service model while retaining an independent schema digest. Use deterministic simulated lanes and reject conflicting access before activation. Stage a whole graph in private memory, release the store while waiting and reevaluate the pinned program against the current authorized records before committing. Protect replaced operations against bulk bypass. Keep the debugger on synthetic seeds and compare with real client outcomes. [Evidence](evidence.md#run-m54d).

<a id="m55"></a>

## M55 linked order journeys

**1 January 2027.** Declare the project, producer, event schema, room, model and projected read fields in one [journey link](docs/service-journeys.md). Bind a synthetic run to a specific service credential, tenant and actor. Permit a separately bound model key only for a fixed local status request. Validate post-commit effects, require observed acknowledgments and distinguish them from the database receipt. Keep adapter faults independent. Recover committed work explicitly into a paused run, preserving event identity. [Evidence](evidence.md#run-m55).

<a id="m55a"></a>

## M55A durable scheduling and webhook receipts

**1 January 2027.** Record [scheduled work](docs/service-jobs.md) and delivery intents in the same private transaction as the producing event. Use a monotonic application clock and bounded background advances. Keep the earlier manual job records independent. Require a new host review for every loopback POST. Only a matching acknowledgment establishes success. Quarantine uncertain attempts and disable delivery on restored copies. Restrict inbound callbacks to a separate synthetic service account and a bounded ordered inbox. [Evidence](evidence.md#run-m55a).

<a id="m55b"></a>

## M55B opt-in JavaScript hooks

**1 January 2027.** Pin QuickJS-NG 0.18.0 through the MIT rquickjs 0.15.0 bindings in a separate restricted child on Linux x86-64. Expose the [versioned simulator API](docs/service-scripts.md) through JSON only. Disable startup execution and automatic owner login. Separate fixture approval from live assignment. Check owner decisions against the entire declaration, revision and fresh nonce. Keep editor imports and Postman source inactive. Remain usable without scripting. Rhai remains a possible additional expression language. [Evidence](evidence.md#run-m55b).

<a id="m55c"></a>

## M55C host-granted external actions

**1 January 2027.** Require private host profiles and a separate exact, expiring decision for each live [action](docs/service-actions.md). Any service or collection can invoke a named profile. Allow only synthetic fixtures and manual adapters through session registration. Pin interpreter and executable versions, use separate read-only workers with Landlock and seccomp, and keep loopback HTTP and MCP effects separate from commands. Commit each intent before delivery and preserve unknown outcomes in a private journal. [Evidence](evidence.md#run-m55c).

<a id="m56"></a>

## M56 independent service test oracles

**1 January 2027.** Run [API suites](docs/service-suites.md) on the same local wire client as collections, with a fresh dataset per attempt and separate status and field expectations. Leave generated statuses unassigned. Pin revision, environment, case order, seed and binding identity. Confine retries to read-only cases. A control passes only on its expected failure. Preserve uncertain writes for reconciliation and make partial JUnit results fail explicitly. [Evidence](evidence.md#run-m56).

<a id="m56a"></a>

## M56A scoped synthetic traffic evidence

**1 January 2027.** Bind [trace capture](docs/service-traces.md) to an explicit host decision, a synthetic key scope and a bounded field projection. Observe producer completion and exclude interrupted responses from inference. Compare definition, stimulus, response, timing and branch changes independently. Keep required-field candidates advisory. Require a separately reviewed oracle before handing off an inert regression to Suites. Retain records across design changes in memory only. [Evidence](evidence.md#run-m56a).

<a id="m56b"></a>

## M56B bounded performance profiles

**1 January 2027.** Pin [service workloads](docs/service-performance.md) separately from long-run qualification. Measure client completion and actual server response readiness in a reviewed suite. Require a full count before comparing rates. Keep warmup samples separate and disable load profiles where a host action policy is installed. Verify process, storage, peer, queue and observer costs with independent synthetic clients and an isolated disk-backed workload. [Evidence](evidence.md#run-m56b).

<a id="m57"></a>

## M57 Socket.IO messages and transport recovery

**1 January 2027.** Layer a bounded [Socket.IO protocol 5 service](docs/service-socketio.md) on Engine.IO 4 within the authenticated data listener. Keep the raw WebSocket adapter independent. Bind recovery to the role, service key, run, actor, revision, private namespace ID and retained offset. Deduplicate only explicitly keyed events. Fan out committed workflow messages independently of database receipts. Use the official client solely as a separately pinned test dependency. [Evidence](evidence.md#run-m57).

## Decisions still needed

| When | Question | Evidence to gather |
| --- | --- | --- |
| Before claiming signed or supported builds | Which signing identities and support dates does the owner authorize? | Keep the [review queue](docs/release.md#next-review-queue) for the original candidate separate from [portable releases](docs/updates.md). |

<a id="m57a"></a>

## M57A Dedicated local device listeners

**1 January 2027.** Keep the [byte protocol adapter](docs/service-peers.md) in the realtime build. Each listener starts on an explicit control request, chooses its own loopback port and follows a live service key. A short-lived admission ticket binds each independent client to its source port. TCP consumes it before the first frame. UDP checks it on every datagram. Only the owner can issue a raw ticket. Built-in playback has no host or port option. Retain metadata only. Dispose of sessions and buffered replies on withdrawal. [Independent tests](checks/service_peers.py).

<a id="m57b"></a>

## M57B Private MQTT sessions

**1 January 2027.** Exercise [MQTT 3.1.1](docs/service-mqtt.md) with a real loopback socket, independent Paho clients and a constrained device profile. The host starts the listener separately and generates per-device logins. Sessions, retained topics and checkpoints are tenant-local and volatile. A repeated QoS 1 publication can be delivered twice. Never use a packet ID as proof of an application effect. [Wire and recovery tests](checks/service_mqtt.py).

<a id="m57c"></a>

## M57C Typed shop resolvers

**1 January 2027.** A [GraphQL service](docs/service-graphql.md) binds reviewed SDL signatures to one generated shop. It inherits the shop’s tenant, actor, filtering, cursor and checkout behavior. No user resolver code is loaded. Query and mutation validation precedes execution. Only the host may run operations through a numbered service key. Live subscriptions use one bounded SSE connection each. The editor previews the first result. [Independent comparison and recovery](checks/service_graphql.py).

<a id="m57d"></a>

## M57D Private gRPC station

**1 January 2027.** Use a separate loopback HTTP/2 port, explicit service-only grant and ephemeral client ticket. Resolve a reviewed FileDescriptorSet in process and reject any other contract before decoding. Only the isolated test harness compiles the checked-in sensor definition. Return the original message bytes after typed validation to preserve optional presence and unknown fields. [Profile](docs/service-grpc.md) · [Independent checks](checks/service_grpc.py).

<a id="m57e"></a>

## M57E Inert documents and literal SOAP

**1 January 2027.** Use a single reviewed local WSDL with two literal bindings, a bounded UTF-8 parser and position-based CSV assertions. Only declared identifiers may reference binary content. Downloads remain inert in Studio. The adapter shares grant and revision checks with the typed shop and performs no fetch, script or persistent mutation. [Mappings](docs/service-documents.md) · [Independent clients](checks/service_documents.py).

<a id="m57f"></a>

## M57F Separate HTTPS origin

**1 January 2027.** Serve browser and native compatibility fixtures on a private TLS port with a fresh in-memory identity. Pin ALPN, require a service grant and fixture ticket, restrict CORS to one approved loopback origin and retain the ordinary operator and data listeners. Extra methods select static fixtures. The native client cannot override credentials or follow redirects. [Method matrix](docs/service-compat.md) · [Independent tests](checks/service_compat.py).

<a id="m58"></a>

## M58 A single checkout with four views

**1 January 2027.** Use the workflow as the only checkout path in the connected shop. Expose its committed order ID and total via a fixed GraphQL query under the same actor, tenant, run and service grant. Block reset or replacement of the live run until revocation. Keep secondary listeners independently stoppable. [Matrix and recovery](docs/service-mixed.md) · [Trace comparison](checks/service_mixed.py).

<a id="m59"></a>

## M59 Versioned service reference

**1 January 2027.** Generate a deterministic reference from the active compiled design. Keep candidate, current and previous selections in memory. Publish stable IDs, local references, explicit losses and workflow links. Allow a supported collection example only in a fresh memory store with rollback. The exported HTML contains no service credentials or live try controls. [Reference guide](docs/service-reference.md) · [Independent readers](checks/service_reference.py).

<a id="m60"></a>

## M60 Testable developer handoff

**1 January 2027.** Derive public operation contracts from a live reference. Keep local mounts separate and pass an explicit application transport into a fixed sample client. Link test IDs and related operations to source changes. Preserve screened notes by operation ID and use a base digest for each new generation. A restored bundle has no activation authority. [Build instructions](docs/service-handoff.md) · [Independent consumer](checks/service_handoff.py).

<a id="m61"></a>

## M61 · Version a portable design as one reviewed change

**1 January 2027.** The simulator maintainers chose an explicit Linux working tree, a separate staging index and a complete manifest-bound commit. Partial staging aids review. Requiring a complete set prevents a contract from referring to an earlier schema. Git plumbing keeps unrelated staged files out of a commit and preserves their index entries. Ref movement is conditional on the reviewed base. Local Git never contacts a remote. Named operators need an additional host decision before every repository or restore mutation.

Restore verifies the manifest and reconstructs the design in a fresh slot. Source remains disabled and synthetic seeds are opt-in. Only declared synthetic rows travel. Generated artifacts reflect the export's canonical initial revision. Keep private recovery and runtime data separately. See [the Git guide](docs/service-git.md) for interrupted writes, trusted-directory assumptions, supported config and object limits. Revisit after independent evidence for other Git implementations, object formats or filesystems.

<a id="m62"></a>

## M62 · Separate credential custody, local review and transfer

**1 January 2027.** The simulator maintainers selected a host broker for one GitHub account, repository and enumerated branches. The Rust executable never requests a GitHub token. The optional [host adapter](support/github_broker.py) accepts an authenticated upstream supplied by the owner. Only its in-process simulated GitHub API, loopback smart HTTP and real disposable Git backend enter this qualification. Live account access and public repository creation are outside it.

A fetch is inert. A new review binds account, repository, ref, visibility, head pair, direction, allowed changes and saved test results. Delegated application requires an additional host decision. Preserve both conflicting commits, allow a new branch and refuse forced updates. Confirm the result with the repository API and an independent Git advertisement even after losing a response. See [limits and recovery](docs/service-sync.md). Revisit after qualification of other upstream providers, history formats or live credentials.

<a id="m63"></a>

## M63 · Share service commands and isolate each assistant grant

**1 January 2027.** Use one [management catalog](docs/service-inventory.md) in Studio, CLI and MCP. An independent check derives the denominator from the wire handlers. Narrow roles by operation as well as scope and keep authorization on the server. A trusted host owns decisions, launch flags and the ready file. Reading a resource grants no additional authority.

Reserve an optional operation ID under the authorization lock before dispatch. Record status, digest and selected numeric job IDs in the same generation. Returning a receipt instead of replaying private bodies avoids retaining credentials or repeating effects. Reconcile uncertain writes from independent state after grant loss or restart. Revisit durable recovery only with explicit retention, expiry and privacy decisions.

<a id="m64"></a>

## M64 · Open synthetic starter projects without replacing saved work

**1 January 2027.** Keep the original chat and pricing entry points. Add seven [guided projects](docs/starters.md) to the existing template and project commands. A preview is inert. Only a newly named folder can receive the complete starter. Explicit activation, isolated collection runs and named persistent storage remain separate. The assistant runner role binds synthetic identities for private collection runs. Host-only decisions stay outside its grant.

Use the AntiGem API Mock name in Studio and the [README](README.md). The screenshots show real local Chromium sessions with synthetic examples. Document API, AI and network workflows separately, including the loopback restriction for device protocols. The source build is the reproducible path while release assets are unavailable.

<a id="m65"></a>

## M65 · Keep host authority outside portable service projects

**1 January 2027.** Apply the [service boundary review](docs/service-boundaries.md) to the Linux source profiles. Require both positive and deliberately failing observations. Compare generated bytes with private storage after losing the writer. Restore into a separate run and check an independent design clone before reuse. Treat a missed denial, duplicate effect, unaccounted destination or incomplete observer as a failed gate.

Keep live providers, upstream GitHub credentials, automatic maintenance and distribution outside offline qualification. A synthetic peer cannot qualify a live service. Record the tested host, build and workload for each claim. Preserve existing user update preferences and the personal login option. The audited service session uses explicit authentication and a private home.

<a id="m66"></a>

## M66 · Compare the same work across builds, storage and clients

**2 January 2027.** Freeze the [client and project matrix](docs/client-qualification.md) before qualification. Compare ordered response hashes across full and server-only builds with two concurrent projects. Preserve field names until independently checking each version's response. Only the known v2 rename can be normalized. Rehearse rollback in a separate copy, retain the original and reject in-place downgrades.

Keep the minimal replay profile separate from HTTP tests. Measure observed and baseline results independently and retain the first differing index. A budget violation, incomplete schedule or unexpected effect invalidates that profile. Live accounts, external publication, unsupported platforms and unmeasured feature combinations remain outside these results.

<a id="m67"></a>

## M67 · Qualify the portable download separately from optional workspace effects

**2 January 2027.** The full Linux archive uses the distribution feature set with bundled SQLite and the same executable as the service, client and endurance checks. Retain a separate effects-enabled control for workspace isolation. Keep the offline replay profile available for review. Validate both archives, their help, embedded documentation and examples before accepting the [target review](docs/portable-review.md). Hold any target that misses its stated checks.

The owner approved publishing one version from the successful six-platform run while the Linux endurance check continues. See the [v0.2.0 download record](release/reviews/portable-0.2.0.json). Keep phase acceptance, release and verification of the public installer separate. Preserve the reviewed bytes and their digests. Publish unsigned downloads only for the listed targets with matching checksums. Do not replace a tag or assume a prior public release is available. A prior installation must remain recoverable with its matching data.
