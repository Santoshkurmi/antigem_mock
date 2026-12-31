# Verification contract

[Phase index](../ROADMAP.md) · [Evidence](../evidence.md) · [Long workloads](long-runs.md#workloads) · [Commit workflow](../AGENTS.md)

These are requirements for future work. The first [offline commands](replay.md#reproduce-the-linux-gate) apply from M01 onward.

## Before and after each phase

1. Identify the exact phase, declared scope, target, prior evidence, new and affected capabilities, dependencies, versions, allowed environment and required checks. Write expected outcomes independently of the code being tested.
2. Add a normal case, a denial or malformed case, cancellation or interruption and a lost-reply case where an effect or state change is possible. Include a deliberately wrong expectation to prove that the test detects failure.
3. Run the phase's `.T` cases, common groups below and the cumulative offline regressions through that phase. Keep fast, full, heavy and optional external checks distinguishable. Repeat affected heavy workloads when a change touches their data, scheduling, capture, storage or transport paths. M00 has a design review instead of executable checks. A check for a later capability becomes mandatory when that capability is introduced.
4. Record the final input revision or digest, fixtures, exact commands, client and host, seed, actual work, outcomes, limitations and recovery. Count blocked, unsupported and unobserved separately. No silent skip, removed test or inferred pass. A mandatory failure keeps the phase open.
5. Complete `.E` only after reviewing scope, failure modes, repeatability, documentation, unsupported behavior, recovery and updated evidence. Update the existing checkboxes and totals. Commit the tested phase and handoff together. Push the phase and verify the remote tip. Stop at the requested boundary.

## Common groups

| Group | First applies | Required behavior and negative control |
| --- | --- | --- |
| V01 · Inputs and builds | M01 | Locked offline dependencies, minimal and full builds, formatting, static analysis, tests, schemas and migration. Refuse a missing dependency and unsupported format without downloading. |
| V02 · Isolation | M01 | Fresh private home, vault, fixtures, environment and storage. Compare permitted destinations to independent observations. A controlled blocked attempt must be detected by the harness. Normal runs require zero unauthorized attempts and zero real spend. |
| V03 · Identity | M02 | Wrong, absent, expired, conflicting and cross-scope keys refused. Two tenants see different catalogs and cannot manipulate each other's state or use model keys as owner credentials. |
| V04 · Protocol | M03 | Independently authored raw success and error fixtures, native IDs, typed order, MIME, casing, version, unknowns, pagination and client reconstruction. Add an independent SDK for every declared SDK claim. |
| V05 · Rules | M05 | Stable winner, nested conditions, priority, no-match, exhausted sequence, forced branch, redacted explanation, preview without mutation and atomic revision swap. |
| V06 · Streaming | M06 | JSON and native streaming, arbitrary byte splits, malformed endings, pause, heartbeat, client interruption, slow consumer and exactly one terminal disposition. Record client and server observations separately. |
| V07 · Studio | M06 | SolidJS and TypeScript D04 gate, pnpm dependency and bundle review, offline assets, real browsers, keyboard access, bounded traces, control isolation and draft preservation. |
| V08 · Tools and state | M07 | Reference ownership and expiry, duplicate commands, partial calls, out-of-order and missing results, permission and effect receipts, races, restoration and unresolved outcomes. |
| V09 · Reproduction | M15 | Versioned seeds, actor schedules, bounded loops, repeated decisions, checkpoint integrity and first divergence. Detect a changed input with the same label. Add [L01–L08](long-runs.md#workloads) at their specified phases. |
| V10 · Data lifecycle | First retained data | Secret markers, redaction before persistence, rotation, import and export refusal, failed migration, exhausted disk, cleanup and restore. Verify basic data handling from M01, even before storage is added. |
| V11 · Work and agents | M28 | Verify observable effects, final state, authorization and cancellation in isolated worlds. Negative control shows that a text claim of success cannot satisfy a missing receipt. |
| V12 · Packaging and performance | M44 | Fresh isolated installation target or unpacked artifact as authorized, workload baselines, independent measurements, minimum features, license inventory, clean rollback and reproducible report. |

### Phase-to-regression guide

- **M01–M06** establish the test harness early. Run the checks possible at each boundary, then retain them. In M06 the user must be able to reproduce a client interaction without using the test runner.
- **M07–M13** exercise plain text, native events, failure before and after headers, usage, state, tools, refusal and malformed input across all implemented adapters. Reuse one logical scenario with different independent wire expectations.
- **M14–M20** add matching, deterministic schedules, loops, account controls and the specified L cases. Test resource accounting at exact limits, one below and one above. Repeat after a restart.
- **M21–M27** compare CLI, dashboard and imported document semantics. Run the D04 gate on every UI change. Verify observer behavior under L03–L05. Browser tests must cover owner denial, dropped connections and two concurrent editors.
- **M28–M35** use both fake and real isolated clients as named in the phase. Compare mutable world state and independent receipts. Repeat L06–L07 with a delegated task and denied approval.
- **M36–M43** add a versioned native test matrix per adapter. Run a constrained build without the optional dependency and one with it. No automatic live access.
- **M44–M49** execute the declared product matrix on pinned candidate inputs. Record any unavailable external target without claiming it. Final acceptance requires all mandatory checks, including heavy workloads for the named release scope.

## Evidence levels

| Level | What the evidence can support |
| --- | --- |
| Research | A documented route or potential provider entry exists. |
| Fixture | A controlled parser, encoder or state transition matched independent synthetic input. |
| Loopback | An actual local process exchanged bytes and passed observable assertions. |
| SDK | The named client version completed a specific operation against a pinned emulator. |
| End-to-end | The application and observed environment achieved the required state in a scoped run. |
| Live | An explicitly authorized real system was tested under recorded conditions. Never infer this from any offline result. |

A label such as “SDK” applies only to the recorded API version, client, transport and feature. Device, browser, model, region, account and deployment results do not transfer automatically. Preserve negative cases and earlier failed evidence.

## Test environment and measurement

Use synthetic inputs and explicit allowlists. Prepare dependencies before disconnecting. Guard against credentials inherited from environment variables, cloud discovery, proxies, redirects, telemetry, user profiles, real tools and untrusted callback URLs. When real sockets matter, use isolated loopback with per-run ports. Run independent egress observation in the designated environment. Separate the traced isolation pass from untraced performance runs.

Use provider-contract time for virtual deadlines, backoff and deterministic schedule checks. Use monotonic time for actual latency and throughput. Freeze numeric tolerances, number of repetitions, warmup, observer settings, concurrency, measurement windows and hardware in a manifest before qualification. Save requested versus completed work, peak versus settled memory, CPU, disk, active handles, client-side rendering costs and cancellation latency. Never hide a timeout by lowering the requested size after a failure.

## Planning-only baseline

The initial planning checkpoint was outside the original 53-phase count. Validate its internal references, heading anchors, ordered predecessor chain, unique task IDs and totals, tables, data provenance, provider-route counts, valid example syntax, scenario links, numerical loop expectations and user constraints. Review changes with Git whitespace checks. These checks prove the consistency of the documents only. M00 required its own [separate review](../evidence.md#run-m00).

<a id="service-regressions"></a>

## Service expansion checks

[PLAN-002](../evidence.md#plan-002) is a research and planning checkpoint outside the phase count. Validate the complete predecessor chain, tasks, gates, counts, anchors, table shapes, source mapping, case expectations and reviewed document inventory. Preserve every earlier acceptance. A plan alone closes no service phase.

For M50–M67 run the common V01–V12 groups and cumulative offline regressions at each phase. Extend the [case matrix](service-scenarios.md#cases) as each prerequisite becomes available. Test a correct result, a denial, cancellation, a deliberately wrong expectation and loss of the acknowledgment for any mutation. Record what was actually observed. Carry forward applicable heavy tests for changes to shared paths.

| Phases | Additional mandatory selection |
| --- | --- |
| M50–M50A | Verify minimal and full profiles, authenticated control, disabled features, independent management MCP and CLI agreement, M41/M42 compatibility, activation and restore. Test the startup and project subset of S13. |
| M51–M51D | Run parsing and matching comparisons, S03–S05 as introduced, streamed request and response interruption, validation and synthetic marker checks. Repeat L01–L04 for shared generation or transport changes. |
| M52–M53 | Run S01–S09 and S14 as each capability lands, store restart and two-tenant isolation, competing operators, native socket peers, D04 and browser tests. Repeat affected L03–L07. |
| M54–M56B | Run client, workflow, collection and effect checks, S01–S11, fresh independent local targets, observer controls, offline scripted assistant and affected L01–L08. Test both enabled and absent runtimes. |
| M57–M58 | Pin one independent peer per claimed protocol and test unsupported versions, timeouts, cross-service state and legacy regressions. Repeat S01–S11, S14 and affected L workloads at integration. |
| M59–M64 | Verify independent readers, generated documentation, fresh clone, local Git conflicts, MCP capability coverage, S12–S13 and the complete synthetic shop from a clean profile. Keep external publication and live testing separately authorized. |
| M65–M67 | Repeat all V01–V12, S01–S14 and L01–L08 for every advertised candidate scope. Record target differences, omissions, migration, data recovery, rollback and explicit release decisions. |

Every new user operation requires an equivalent management MCP operation or an explicit, tested host approval request where authority must stay with the host. Test tool discovery, schema, scoped success and denial, interruption, revision conflicts, replay and independent results. Require the CLI and Studio adapters as introduced. Use SolidJS, TypeScript and pnpm under D04 for every UI change. Never let an imported project or MCP client authorize itself.
