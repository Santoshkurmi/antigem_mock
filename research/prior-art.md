# Existing projects and adoption review

[Provider research](providers.md) · [M00](../phases/01-foundation.md#m00) · [Decisions](../DECISIONS.md)

**29 December 2026 · documentation and source review only.** These are candidates for comparison. No packages were installed or run. Recheck the pinned versions, maintenance, license, security boundaries and scope before choosing a dependency. A documented feature is an evaluation lead. It does not establish behavior in this project.

| Candidate | Relevant idea | Question for a local comparison |
| --- | --- | --- |
| [LLMposter](https://github.com/SkillDoAI/llmposter) | Rust CLI and library, fixture matching, state and streaming faults | Can a build without recording or upstream clients handle the required native discovery, test auth and isolated state? Check [features and license](https://github.com/SkillDoAI/llmposter/blob/main/Cargo.toml) and [routes](https://github.com/SkillDoAI/llmposter/blob/main/src/server.rs). |
| [AIMock](https://github.com/CopilotKit/aimock) | Combining LLM peers, tool replay, MCP, A2A, AG-UI and retrieval | What evidence distinguishes returned tool output from actions actually performed? |
| [VidaiMock](https://github.com/vidaiUK/VidaiMock) | Default responses, latency profiles, native failure shapes | Can timing profiles replay precisely and preserve interrupted tools? |
| [piyook/llm-mock](https://github.com/piyook/llm-mock) | Dashboard, live changes and fixture-based operation | How many steps to save an observed edge case with all credentials removed? |
| [AndrewFooteQA/mock-llm](https://github.com/AndrewFooteQA/mock-llm) | SDK-level assertions and provider-shaped events | Which exact versions, APIs, tools and models are exercised independently? |
| [larsakerlund/llmock](https://github.com/larsakerlund/llmock) | Provider namespaces and model-specific pacing | Can clients attach different native discovery and authentication behaviors on one port? |
| [1omega/llmock](https://github.com/1omega/llmock) | Cross-process deterministic fixtures | Can multiple test processes isolate actor and sequence state? |
| [Daviey/mockllm](https://github.com/Daviey/mockllm) | Provider spec generation from model metadata | How are renamed identifiers, unsupported capabilities and stale data handled? |
| [AgentTwin](https://github.com/dataagentsai/agenttwin) | Simulated systems with independent state-based checks | Can the same world be reset and forked without duplicating an effect? |
| [Understudy](https://github.com/gojiplus/understudy) | Simulated users and multi-turn application drivers | Can a user correction drive a test without any model-based evaluator? |
| [WireMock](https://wiremock.org/docs/stateful-behaviour/) | Stateful request definitions, [matching](https://wiremock.org/docs/request-matching/) and [faults](https://wiremock.org/docs/simulating-faults/) | What rule semantics can be expressed in a small declarative core? |
| [Toxiproxy](https://github.com/Shopify/toxiproxy) | Controlled connection-level failure | Which failures need an independent peer below the HTTP abstraction? |
| [Pact](https://docs.pact.io/) | Consumer contracts | Can an independently specified consumer catch a shared encoder mistake? |

## Evaluation

Compare an existing server as a separate test tool, a suitable library behind an adapter and a small independent implementation. Use identical inputs, resource caps, pinned client versions, observable outcomes and pass criteria. A source-only review must be marked unexecuted. Record unsuitable features, irreducible dependencies, integration cost and remaining unknowns. No use of another project's frontend stack changes D04.

1. Discover different model lists under two fake keys across the native providers. Reject an incorrect key even when the model exists.
2. Send identical requests through the four primary formats. Assemble a split Unicode reply, empty reasoning summary, two interleaved tool arguments and a valid result. Deliberately break one event.
3. Trigger a timeout after stream commitment, then a one-shot throttle. Verify no external fallback and separate retry accounting.
4. Match nested fields with a missing parameter, capture a variable and make a weighted choice. Reproduce the result with reversed concurrent actor arrival.
5. Generate a long nested response through a stalled reader. Cancel, inspect retained bytes and resume at a declared boundary. Avoid preallocating the entire response.
6. Pause an unmatched turn, edit arguments, save a reusable rule and replay without an operator. Verify no real prompt or key leaks into the export.
7. Simulate an approved edit with lost acknowledgment. Collect evidence independent of the response. Compare record-only and virtual-tool approaches.

**Decision rule.** First eliminate options that cannot meet required isolation, licensing, independent operation, SolidJS/TypeScript or fidelity constraints. For the rest, compare observed coverage, diagnostic quality, complexity of the missing features, maintenance responsibility and cost of version drift. Reuse components where their boundaries fit. Preserve native payloads, the scenario authoring contract and independent acceptance fixtures regardless of engine choice.

## Selection

**M00 · 29 December 2026.** Use an independent Rust engine. The following comparison applies the seven cases above to the [pinned sources](references.tsv). It is a design review, with no performance or runtime pass claimed. The three strongest alternatives cover different parts of the workflow. “Open” means the reviewed material did not establish the complete requirement.

| Case | LLMposter as Rust library | AIMock as separate server | mock-llm as test dependency | Independent implementation gate |
| --- | --- | --- | --- | --- |
| 1 · Key-scoped discovery | Bearer and OpenAI catalog documented. Native key views open | Native catalogs and header policies documented. Per-identity filtering open | Native models documented. Per-key revocation open | M03 tests identity changes on every page |
| 2 · Split tool events | Four dialects, frame delays and tools. Exact mixed fault sequence open | Multi-format replies and tool rounds. Precise byte splits open | Explicit chunks and SDK tests. Independent raw oracle still needed | M10–M13 check byte and event layers |
| 3 · Throttle and disconnect | Faults documented. Recording would need removal from build | Rate limits and disconnect injection. Upstream paths need isolation review | Scripted retries and error assertions. Need independent egress observer | M19 checks pre/post-header outcomes |
| 4 · Actor-dependent random replay | State and seeded faults rely on request order | Context and turn matching. Cross-actor schedule replay open | Scenario routing. Actor schedule replay open | M17–M18 save actual actor decisions |
| 5 · Giant reply under backpressure | Frame settings documented. Memory bound open | Large generated reply and restart bound open | Exact chunks documented. Bounded lazy generator open | M15A and M45A measure full output |
| 6 · Live manual takeover | Fixture reload. Edit pending events and secure export open | Recording. Human claim lifecycle open | Playground. Live claim ownership open | M23–M27 enforce a single claim and review export |
| 7 · Independent effects | Multi-turn call mocks. Durable write observation open | MCP fakes and tool tapes. Filesystem reconciliation open | Tool trajectory checks. File postimage proof open | M28–M35 compare external observations |

The other pinned projects are references for individual mechanisms in the table above. VidaiMock provides timing and injected failures, the two llmock variants cover HTTP peers, mockllm covers inventory and the dashboard project covers interaction. AgentTwin and Understudy inform independent world effects and simulated users. WireMock, Toxiproxy and Pact inform conditions, transport faults and consumer contracts. None supplies evidence of the full seven-case workflow in the reviewed material.

The independent option costs more initial implementation and ongoing adapter maintenance. A library would still require ownership of scheduling, effect evidence and resource bounds. A separate service would add another process, identity boundary and deployment runtime. Adopt the fixture concepts, use primary API contracts for the actual wire format and keep upstream projects out of the dependency graph. Do not import code or recordings. Reopen this decision if a component passes the missing gates, fits the approved licensing and can run without outbound behavior.
