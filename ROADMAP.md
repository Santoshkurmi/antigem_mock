# Roadmap

[Home](README.md) · [Progress](progress.md) · [Decisions](DECISIONS.md) · [Evidence](evidence.md) · [Phase workflow](AGENTS.md)

**Seven milestones · 53 phases · 159 numbered tasks.** The original M00–M49 numbers stay stable. Three additional phases, M15A, M18A and M45A, cover long output, long conversations and sustained testing. Each phase has its own test and exit review in addition to the numbered tasks. [The long-run design](docs/long-runs.md) specifies the target workloads.

## What to build first

Start with an isolated client that can list two synthetic models, request one response and stop midway through a stream. Make the same test explainable from the CLI and the first SolidJS inspector. That small path exercises transport, identity, matching, cancellation and observation before investing in a large editor.

| Observable result | First gate | Proof |
| --- | --- | --- |
| A model picker | [M03](phases/01-foundation.md#m03) | A revoked key sees no private models. |
| A real SDK | [M06](phases/01-foundation.md#m06) | A streamed answer assembles correctly and a truncated one fails visibly. |
| An agent loop | [M12](phases/02-providers.md#m12) | Two fragmented tool calls can complete in reverse order. |
| A giant response | [M15A](phases/03-behavior.md#m15a) | A short loop generates a large, valid document with constant-size working buffers. |
| A long conversation | [M18A](phases/03-behavior.md#m18a) | A correction survives compaction and a run can resume without repeating a tool. |
| A human in control | [M23](phases/04-studio.md#m23) | An operator edits unsent events and records that choice. |
| A shareable bug | [M27](phases/04-studio.md#m27) | A sanitized pack reproduces a failure on another offline host. |
| A whole application | [M35](phases/05-agents.md#m35) | The final file, permissions and tool receipts agree. |
| A measured limit | [M45A](phases/07-delivery.md#m45a) | Large clients, slow readers and long-lived runs have measured costs. |
| A release decision | [M49](phases/07-delivery.md#m49) | An exact candidate has complete evidence and a tested recovery path. |

## How to follow the plan

- Follow the order below, including lettered phases. The “After” links define delivery order. Some later integrations are optional in a user's build. Their scoped tests still apply when completing their phase.
- Open an ID for the authoritative checkboxes. IDs ending in `.1` through `.3` describe work, `.T` covers required checks and `.E` is the exit review and recovery decision. [Common verification](docs/verification.md) applies in addition to the phase tests.
- A preview is an internal demonstration. It grants no permission to publish. A support claim needs evidence for the named feature, client, version and target. Continue with the next phase only after the prior phase commit and push succeed and implementation is in scope.
- Current status lives in [progress.md](progress.md). An open design question belongs in [DECISIONS.md](DECISIONS.md). Retain prior test records and append fresh evidence when a phase reopens.

## Milestones at a glance

| Milestone | Phases | Outcome |
| --- | --- | --- |
| [1 · Foundation](phases/01-foundation.md) | 7 | An SDK discovers a model, receives a reply and handles a broken stream on loopback. |
| [2 · Provider fidelity](phases/02-providers.md) | 7 | Run one complete tool conversation through the four primary formats and test stateful interactions separately. |
| [3 · Programmable behavior](phases/03-behavior.md) | 9 | Reproduce a conditional, randomized, concurrent failure without a provider connection. |
| [4 · Interactive studio](phases/04-studio.md) | 7 | A non-programmer turns a live intervention into a replayable regression test. |
| [5 · Agents and environments](phases/05-agents.md) | 8 | Test a coding workflow with independent evidence of actions, permissions and final file state. |
| [6 · Extended ecosystem](phases/06-ecosystem.md) | 8 | Add compatible presets, native APIs, media and custom services with per-operation evidence. |
| [7 · Verification and delivery](phases/07-delivery.md) | 7 | Reproduce a passing or failing test on a clean offline host and review a specific release target. |

## 1 · Foundation

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M00](phases/01-foundation.md#m00) | Scope, research and adoption review | Set the first release boundary. The [source index](research/providers.md) is the starting queue. |
| [M01](phases/01-foundation.md#m01) | Rust workspace and versioned contracts | Make the core usable as a library without a listening socket. |
| [M02](phases/01-foundation.md#m02) | Loopback service and test identities | Give an external client a local endpoint with an observable lifecycle. |
| [M03](phases/01-foundation.md#m03) | Provider registry and model discovery | Let a client discover precisely the models its test key can use. |
| [M04](phases/01-foundation.md#m04) | Request inspection and normalization | Preserve the original protocol while exposing typed fields useful to the rule author. |
| [M05](phases/01-foundation.md#m05) | Basic rules and response plans | Make the first examples editable without recompilation. |
| [M06](phases/01-foundation.md#m06) | First usable Chat Completions server | Deliver the first developer preview. Run the real client against a synthetic peer. |

## 2 · Provider fidelity

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M07](phases/02-providers.md#m07) | Responses, Open Responses and continuation | Preserve ordered output items and response identity across turns. |
| [M08](phases/02-providers.md#m08) | Anthropic Messages | Make a real Messages client read content blocks and detect their boundaries. |
| [M09](phases/02-providers.md#m09) | Gemini content and interactions | Model two different conversation contracts. |
| [M10](phases/02-providers.md#m10) | Streaming scheduler and transport faults | Give authors precise control over what is sent and when. |
| [M11](phases/02-providers.md#m11) | Reasoning, summaries and opaque continuity | Let authors script the reasoning surface each client can actually observe. |
| [M12](phases/02-providers.md#m12) | Tool requests, results and parallel calls | Exercise the client's real tool loop without executing an author-supplied command. |
| [M13](phases/02-providers.md#m13) | Structured output, limits and usage | Make both valid results and deliberate application failures easy to request. |

## 3 · Programmable behavior

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M14](phases/03-behavior.md#m14) | Request matching and explanations | Select the right reply from the actual request, including cases a simple text matcher misses. |
| [M15](phases/03-behavior.md#m15) | Templates, variables and generated data | Let a rule build new responses from bounded, declared inputs. |
| [M15A](phases/03-behavior.md#m15a) | Loops and large response generation | Generate gigabytes on demand from a small recipe. Follow the [long-output contract](docs/long-runs.md). |
| [M16](phases/03-behavior.md#m16) | Sessions, state and branching | Script a whole conversation and resume it safely. |
| [M17](phases/03-behavior.md#m17) | Weighted outcomes and behavior profiles | Combine predictable tests with varied model behavior. |
| [M18](phases/03-behavior.md#m18) | Virtual time, concurrent schedules and replay | Make timing bugs reproducible even when several clients race. |
| [M18A](phases/03-behavior.md#m18a) | Long conversations and context pressure | Run the [conversation workloads](docs/long-runs.md#conversations) against a protocol client before adding full agent actors. |
| [M19](phases/03-behavior.md#m19) | Failure injection and recovery laboratory | Exercise retry and cancellation policies at named boundaries. |
| [M20](phases/03-behavior.md#m20) | Account policies, caching and virtual billing | Test how clients behave under account and capacity constraints. |

## 4 · Interactive studio

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M21](phases/04-studio.md#m21) | SolidJS dashboard and live inspector | Expand the first inspector into the [studio](docs/studio.md). D04 applies to every UI component. |
| [M22](phases/04-studio.md#m22) | Provider, account and model editors | Let users create a working profile without hand-editing a document. |
| [M23](phases/04-studio.md#m23) | Human response studio | Allow a person to act as the provider on selected requests. |
| [M24](phases/04-studio.md#m24) | Rule builder and generation controls | Expose the [scenario contract](docs/scenarios.md) visually. |
| [M25](phases/04-studio.md#m25) | Visual scenario and conversation graph | Construct an agent workflow without code. |
| [M26](phases/04-studio.md#m26) | Streaming timeline editor | Make transport and logical events individually inspectable. |
| [M27](phases/04-studio.md#m27) | Recording, replay and portable packs | Turn a single safe interaction into a regression. |

## 5 · Agents and environments

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M28](phases/05-agents.md#m28) | Tool registry and simulated results | Separate model intent, execution by the client and execution by a test peer. |
| [M29](phases/05-agents.md#m29) | Virtual filesystem and project fixtures | Create writable projects with no host filesystem dependency. |
| [M30](phases/05-agents.md#m30) | Disposable real workspaces | Test authorized operations on real files only on hosts with demonstrated isolation. |
| [M31](phases/05-agents.md#m31) | MCP tools, resources and prompts | Test an application acting as an MCP client against a versioned local peer. |
| [M32](phases/05-agents.md#m32) | Subagents, delegation and shared state | Support a real coordinator requesting model responses and a completely scripted virtual hierarchy. |
| [M33](phases/05-agents.md#m33) | Agent protocols and UI events | Provide independent protocol peers with a shared scenario engine. |
| [M34](phases/05-agents.md#m34) | Simulated users and complete workflows | Exercise a whole application with a scripted user driving it. |
| [M35](phases/05-agents.md#m35) | Behavioral assertions and verification | Turn a trace into explainable evidence. |

## 6 · Extended ecosystem

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M36](phases/06-ecosystem.md#m36) | Compatible presets and catalog maintenance | Cover the [provider queue](research/providers.tsv) by reusable profiles and exceptions. |
| [M37](phases/06-ecosystem.md#m37) | Native cloud and specialized protocols | Add adapters whose routing, framing or lifecycle differs from the primary four. |
| [M38](phases/06-ecosystem.md#m38) | Local inference server profiles | Let clients test startup, model administration and streaming without loading weights. |
| [M39](phases/06-ecosystem.md#m39) | Retrieval, document and decision services | Support deterministic applications beyond chat. |
| [M40](phases/06-ecosystem.md#m40) | Files, asynchronous jobs and media | Test apps that wait for results or move binary data. |
| [M41](phases/06-ecosystem.md#m41) | Realtime sessions and bidirectional streams | Keep two-way media contracts separate from HTTP response streaming. |
| [M42](phases/06-ecosystem.md#m42) | Custom APIs and extension capabilities | Let users model an undocumented local service without changing the core. |
| [M43](phases/06-ecosystem.md#m43) | Optional local inference bridge | Use a separately authorized local model when a human wants less scripted behavior. |

## 7 · Verification and delivery

| Phase | Deliverable | Intent |
| --- | --- | --- |
| [M44](phases/07-delivery.md#m44) | Test runner, CI and reproducible reports | Promote the development harness into a supported user workflow. |
| [M45](phases/07-delivery.md#m45) | Load generation and performance profiles | Measure simulated service behavior separately from client and environment overhead. |
| [M45A](phases/07-delivery.md#m45a) | Long-run qualification and failure minimization | Verify that large output, long history and concurrent clients can coexist. |
| [M46](phases/07-delivery.md#m46) | Isolation, privacy and resilience review | Verify boundaries across enabled surfaces, including import, replay and active clients. |
| [M47](phases/07-delivery.md#m47) | SDK and protocol compatibility matrix | Identify precisely what a support claim covers. |
| [M48](phases/07-delivery.md#m48) | Packaging, upgrades and distribution preparation | Produce reviewable artifacts for each approved host. |
| [M49](phases/07-delivery.md#m49) | Release decision and maintenance | Repeat for each named version and target. |
