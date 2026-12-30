# Runtime and interfaces

[Roadmap](../ROADMAP.md) · [Decisions](../DECISIONS.md) · [Scenarios](scenarios.md) · [Safety](safety.md)

This is the target design. See [replay](replay.md) and [local service](server.md) for implemented behavior. Keep the headless engine callable without sockets, a browser, an application checkout, an inference service or an account.

## Runtime boundaries

```mermaid
flowchart TD
    Client[Application or SDK] --> HTTP[Local data listener]
    HTTP --> Profile[Route, test identity and limits]
    Profile --> Decode[Native adapter]
    Decode --> Engine[Match and reserve]
    Engine --> Schedule[Clock and action scheduler]
    Schedule --> Encode[Native event encoder]
    Encode --> Sink[Bounded transport]
    Sink --> Client
    Studio[SolidJS studio] --> Control[Owner control API]
    CLI[CLI or test driver] --> Control
    Control --> Engine
    Control --> Schedule
    Engine --> Log[Decision log and assertions]
    Sink --> Log
    Log --> Control
    Client --> Tools[Separate test tool peer]
    Tools --> World[Virtual world or confined worker]
    World --> Log
```

| Boundary | Owns | Must be possible to test independently |
| --- | --- | --- |
| Core | Typed IDs, capabilities, state, rule selection, draws, transitions, loop cursors | Drive with a pure request value and virtual clock |
| Provider adapters | Route profiles, native request decoding, model discovery, event and error rendering | Compare raw fixtures independent of production serializers |
| Transport | Resource limits, incremental reads and writes, timeouts, framing, cancellation | Loopback peers with short reads, slow consumers and deliberate faults |
| Control | Immutable project revisions, authentication, claims, run lifecycle, event subscriptions | Race two editors, expire a lease and reconnect after eviction |
| Harness | Synthetic caller, virtual tools, clock, external observations, isolation and assertions | Fail a case even if the model reports success |
| Persistence | Optional private state, snapshots, retention, backups and portable packs | Fail during migration, truncate an artifact and restore from backup |
| Studio | SolidJS views, forms, graph, timeline and trace comparison | Operate without a CDN and reproduce a test through the CLI |
| Optional workers | Real workspace operations, extensions, local inference | Remove each worker and retain the core offline path |

Start with modules and split crates as boundaries become necessary for dependency isolation. Keep private tools, media codecs, browser assets and server dependencies out of the core. A proposed Rust interface uses independent clock, random source, profile resolver, trace sink, generator and effect-observer ports. No provider encoder imports AntiGem Agent's client code.

## A request from start to finish

1. Accept into a bounded connection pool. Validate host, method, operation, body limits, deadline and test identity. Reject oversized input during read. Authenticate before expensive processing.
2. Pin the current profile, scenario revision, clock, account and run. Resolve the conversation and actor. Unknown sessions are created only by explicit policy. Profile selection cannot be spoofed by arbitrary headers.
3. Decode the native input into ordered typed parts and a bounded native view. Keep raw data only for declared purposes. Supply matchers a safe projection. Distinguish exact protocol discriminators, raw user text and optional vendor data.
4. Validate capabilities. Select the rule and reserve a versioned decision in the actor's queue. Apply shared budget reservations atomically. Never hold a state lock across human input, disk access or socket writes.
5. Produce actions incrementally. Map a generic event to a legal sequence for that profile, a declared native extension or an explicit unsupported result. Render transport faults only on an eligible peer. Enforce per-request and shared limits.
6. Record progress, commit transitions at declared boundaries and cancel on loss. Track proposed call, reported result and verified effect separately. Release temporary resources. The recorder and inspector have independent quotas.
7. Compare against expectations, retain only authorized artifacts and expose the first failed observation. Explicit cancellation, unsupported, lost delivery and incomplete trace remain distinct outcomes.

## Proposed local interfaces

Default to one loopback data listener with an ephemeral port. Return concrete base URLs at startup. Allow dedicated loopback ports for SDKs that replace URL paths. The route prefix avoids two formats fighting over the same model-list path. Exact SDK joining behavior needs a client test.

| Application | Example route on the data listener | Fixture auth |
| --- | --- | --- |
| OpenAI-compatible | `/openai/v1/models`, `/openai/v1/chat/completions`, `/openai/v1/responses` | Scoped bearer |
| Anthropic | `/anthropic/v1/models`, `/anthropic/v1/messages`, `/anthropic/v1/messages/count_tokens` | Named test key and profile version headers |
| Gemini | `/gemini/v1beta/models`, `/gemini/v1beta/models/{id}:generateContent`, `:streamGenerateContent` | Test header or explicitly enabled test query |
| Custom | `/custom/{profile}/…` | Per-profile fake identity |
| Operator | Separate local origin or private socket, versioned `/control/v1` | Owner session, independent of any model key |

For implemented pack and CI commands use the [runner guide](runner.md). The following earlier design examples include proposed syntax. A run uses a per-run test identity delivered through a private channel. Normal logs and readiness output contain no keys.

```text
antigem-mock validate examples/hello.json
antigem-mock explain examples/hello.json --request synthetic.json
antigem-mock serve --scenario examples/hello.json --port 0
antigem-mock run examples/long-run.yaml --seed 137
antigem-mock replay reviewed.pack --strict
antigem-mock compare baseline.run candidate.run
```

Design a versioned control contract for these operation groups.

| Group | Actions | Guard |
| --- | --- | --- |
| Projects and profiles | Validate, diff, publish locally, clone, restore | Expected revision and capability check |
| Runs | Start, inspect, step, drain, cancel, archive, fork | Run scope, command ID and current generation |
| Manual | Hold, claim, preview, release, send, fail | Single-owner lease with deadline and response cursor |
| Events | Filter, subscribe from cursor, acknowledge gap, page | Bounded per-view authorization and retention |
| Assets and recordings | Stage, inspect, sanitize, export, delete | Explicit approval and content quota |
| Validation | Explain, run matrix, report, compare, minimize | Read-only evaluation or fresh isolated run |

For repeated control commands, return the original outcome for the same command ID and payload. Reject conflicting reuse. Accept optimistic updates only against the displayed revision. Define revision conflicts, validation failures, overload and expired leases as typed errors with safe locations and retry guidance. Start with SSE for read-only events plus ordinary requests for commands. Introduce full-duplex protocols only when the peer requires them.

## Data and scaling

Use bounded active session state, byte-limited event and subscriber queues, paged artifacts and cancellable producers. Track actor, account and host quotas. Refuse before admission when no capacity is available. Age inactive work by explicit TTL. Count retained history, pending network buffers and operator previews separately. A lost mandatory observation invalidates a test. A dropped UI update produces a visible gap and a way to fetch a new snapshot.

Saved projects use immutable versioned definitions plus a mutable active pointer. A checkpoint references exact versions and log offsets. Keep source drafts, user data, traces and test results separate. On startup after interruption, detect in-flight work, fence old writers and resolve only operations with authoritative receipts. Back up before migrations, refuse newer stores and test restoring a copy.

A portable scenario pack contains a manifest, schema revision, attribution, minimum capabilities, profile revisions, reviewed definitions, synthetic fixtures, optional replay material, checksums and expected outcomes. A missing item prevents strict replay. A manifest declaring an effect never grants permission to perform it.
