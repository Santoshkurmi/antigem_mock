# 3 · Programmable behavior

[Roadmap](../ROADMAP.md) · [Design](../docs/scenarios.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — Reproduce a conditional, randomized, concurrent failure without a provider connection.

<a id="m14"></a>

## M14 · Request matching and explanations

After [M13](../phases/02-providers.md#m13). Select the right reply from the actual request, including cases a simple text matcher misses.

- [x] **M14.1** Implement all, any, not, grouping, equality, ranges, membership, presence, exact type, bounded regex and safe JSONPath selectors. Support message role, index, attachments, tool definitions, raw field, normalized parameter, route, account label and history conditions.
- [x] **M14.2** Add keyed captures, negative assertions, explicit case, language hint and Unicode normalization options. Define empty selection and missing versus null behavior. Limit expression depth, data visits, regex resources and captures.
- [x] **M14.3** Explain evaluation with safe paths, typed comparison summaries, priority, skipped rules and tie diagnostics. Lint obvious unreachable rules, overlapping fallbacks and sensitive selectors. Include dry-run input comparisons.
- [x] **M14.T** Test nested negation, absent temperature, false stream, literal substring versus enum, multiple matches, hidden header, oversized pattern, wildcard expansion and priority changes under reload.
- [x] **M14.E** Show why two near-identical requests take different branches. Disable an unsafe expression and preserve the old rule set.

<a id="m15"></a>

## M15 · Templates, variables and generated data

After [M14](../phases/03-behavior.md#m14). Let a rule build new responses from bounded, declared inputs.

- [x] **M15.1** Define typed parameters, defaults, captured variables, scenarios calling reusable subflows, fixtures, lists and bounded iteration. Add scoped values and immutable snapshots. Prevent variable shadowing and recursive expansion errors.
- [x] **M15.2** Provide context-aware JSON construction, text interpolation, timestamps, IDs, fake datasets, multilingual text, Unicode, Markdown and code samples. Keep user strings as data. Allow generated data from a declared schema subset.
- [x] **M15.3** Select and pin a constrained expression evaluator. Permit only deterministic functions and the injected clock and random source. No arbitrary file, environment, network or process access. Enforce input, runtime and output budgets.
- [x] **M15.T** Round-trip strings containing braces and quotes, numeric types, absent captures and large arrays. Reject recursive templates, data overrun, secret expansion, external schema references and a runaway expression.
- [x] **M15.E** Ship a reusable snippet library with preview and precise diagnostics. Disable generation independently of literal replies.

<a id="m15a"></a>

## M15A · Loops and large response generation

After [M15](../phases/03-behavior.md#m15). Generate gigabytes on demand from a small recipe. Follow the [long-output contract](../docs/long-runs.md).

- [x] **M15A.1** Compile repeat, range, for-each, while, until, break, continue and nested loops to resumable iterators. Give each block an index, local scope and limits. Reject unbounded recursion and zero-progress cycles. Preview expanded counts with checked arithmetic.
- [x] **M15A.2** Use deterministic fixtures for variation until M17 adds weighted choices. Build incremental text, Markdown, source, table, CSV, JSON and JSON-line writers with counters, rotating samples, grammar choices, Unicode, code fences and named markers. Support exact payload bytes, item counts, approximate tokens and exact tokens with a pinned tokenizer where feasible. Preserve valid structure or reject impossible targets.
- [x] **M15A.3** Generate through bounded pull-based buffers into JSON, SSE, NDJSON and artifact sinks. Apply backpressure and cancel at every loop boundary. Separate model output limits from transport overhead. Expose progress, digest and a regeneration cursor without retaining the whole output.
- [x] **M15A.T** Run L01–L04 with nested loops, strict cap precedence, a large valid JSON document, split UTF-8, zero iterations, impossible sizes, early cancellation and slow consumption. Compare output and digest across chunk sizes and verify a memory plateau.
- [x] **M15A.E** Publish the units, peak working set and maximum verified payload by route. Kill the producer on cancellation or budget exhaustion and remove incomplete artifacts unless explicitly retained.

<a id="m16"></a>

## M16 · Sessions, state and branching

After [M15A](../phases/03-behavior.md#m15a). Script a whole conversation and resume it safely.

- [x] **M16.1** Resolve identity through explicit run and actor IDs, scoped test keys, versioned provider references or configured request fields. Declare isolation and fallback for stateless clients. Bound histories, variables and pending calls with TTLs.
- [x] **M16.2** Implement named states, guards, transitions, entry actions, waits, loops with limits, expected calls, state assertions, failures and reset. Distinguish reservation, sent, observed result and verified effect. Persist a selected branch before sending.
- [x] **M16.3** Support checkpoints, explicit forking, optimistic version checks, concurrent turn policy, stale reply handling and run pinning. Add optional private persistence with schema migration and rollback when required. Make ambiguous recovery visible.
- [x] **M16.T** Race two requests, restart during a pending action, return an old result, expire a session, reset one of two keys and fork at a breakpoint. Prove no duplicate state change or cross-conversation contamination.
- [x] **M16.E** Walk through the [lost confirmation](../docs/scenarios.md#lost-confirmation) decisions against synthetic effects using a test observer. Add archived replay in M18. Restore from an immutable state snapshot or mark the run indeterminate.

<a id="m17"></a>

## M17 · Weighted outcomes and behavior profiles

After [M16](../phases/03-behavior.md#m16). Combine predictable tests with varied model behavior.

- [x] **M17.1** Provide fixed, once, ordered, cyclic, shuffled without replacement and weighted selection. Define finite nonnegative integer weights, exhausted sequence behavior, zero cases and validation. Let a guard select a distribution by attempt, load or state.
- [x] **M17.2** Version the random algorithm. Derive independent streams by scenario, run seed, actor, rule and purpose. Record draw ordinal, eligible choices and winning ID. Provide force-branch testing and repeatable fault campaigns.
- [x] **M17.3** Model latency distributions, occasional refusal, bursts, correlated regional outages, load thresholds and retry-specific recovery. Specify whether each choice is per operation, attempt, request, event or session.
- [x] **M17.T** Assert exact decisions for fixed seeds and algorithm versions. Test zero weight, overflow, invalid totals, actor isolation, forced branches, correlated outages and statistical behavior using a documented sample and tolerance.
- [x] **M17.E** A failed run can be reproduced from selected decisions. Freeze a draw tape or select a fixed reply when the algorithm changes.

<a id="m18"></a>

## M18 · Virtual time, concurrent schedules and replay

After [M17](../phases/03-behavior.md#m17). Make timing bugs reproducible even when several clients race.

- [x] **M18.1** Add step, pause, advance, run-to-idle and run-until interfaces. Schedule deterministic timers, named barriers, actor dependencies, retries and expiry. Detect stalled waits, lost participants and step-limit exhaustion.
- [x] **M18.2** Save a versioned decision log with rule, profile, clock, draw, schedule, manual intervention, fault, artifact and state revisions. Record causal ordering, independent outcomes and buffered output commitments. Distinguish content-free diagnostics from replay material.
- [x] **M18.3** Provide strict replay, semantic comparison and fork from a checkpoint. Normalize only declared volatile values while preserving ID links. Explain the first divergent input, event, configuration or missing artifact. Never re-execute a recorded real effect during playback.
- [x] **M18.T** Reproduce reversed agent completion, a deadline tie, missing barrier, crash during logging, reordered independent events and changed input. Replay the same archived test twice and compare semantic and application byte outputs as declared.
- [x] **M18.E** Store the minimal shareable reproducer and report unsupported timing guarantees. Reject incompatible trace revisions without editing the original.

<a id="m18a"></a>

## M18A · Long conversations and context pressure

After [M18](../phases/03-behavior.md#m18). Run the [conversation workloads](../docs/long-runs.md#conversations) against a protocol client before adding full agent actors.

- [ ] **M18A.1** Build a turn driver with generated role scripts, templates, repeated exchanges, periodic facts, corrections, tool loops, scripted user choices, branching, think time and stop conditions. Separate driver-supplied history from what a real app forwards.
- [ ] **M18A.2** Model full-history, rolling-window, summary, retrieval and provider-reference continuations. Insert uniquely identifiable facts, update or delete them and probe inclusion, stale recall and tenant leaks. Count original, forwarded, dropped, summarized and cached units separately.
- [ ] **M18A.3** Page transcripts, bound active state, rotate diagnostic data and checkpoint turn, rule, pending call, generator position, seed streams, schedule and content digests. Support fast-forward to a checkpoint, fork and resume with explicit version checks. Never silently replay a committed tool.
- [ ] **M18A.T** Run L05–L07 including exact context boundaries, stop on a repeating tool cycle, canceled turn, forced restart, stale summary and conflicting correction. Verify isolation and matching final digests after resume.
- [ ] **M18A.E** Report context inclusion separately from apparent recall. Restore the last consistent checkpoint, identify unknown deliveries and reject missing dependencies or a changed recipe.

<a id="m19"></a>

## M19 · Failure injection and recovery laboratory

After [M18A](../phases/03-behavior.md#m18a). Exercise retry and cancellation policies at named boundaries.

- [ ] **M19.1** Define a versioned catalog of auth, invalid input, throttling, overload, timeout, DNS, TLS, redirect, loss, reset, delayed body, invalid encoding and post-success faults. Classify each as provider, stream, transport or harness only.
- [ ] **M19.2** Compose occurrence, probability and state triggers with precedence, duration, recovery and affected accounts. Generate native error envelopes, retry hints and request IDs. Limit deliberate invalid framing to isolated test peers.
- [ ] **M19.3** Implement local synthetic transport peers for eligible cases. Require explicit harness capabilities for pre-connection faults. Verify idempotency tracking, delivery ambiguity, cooldown, cancellation, backpressure and retry budgets.
- [ ] **M19.T** Run fail twice → succeed, throttle with retry delay, refusal without retry, lost acknowledgment after a committed action, timeout during a tool call and a stream error after success headers. Observe the client and exclude outside connections.
- [ ] **M19.E** Publish a fault-by-transport matrix with unsupported cells. Clear the active fault policy and return to the last validated profile.

<a id="m20"></a>

## M20 · Account policies, caching and virtual billing

After [M19](../phases/03-behavior.md#m19). Test how clients behave under account and capacity constraints.

- [ ] **M20.1** Add per-key and shared quotas, scopes, expiry, refresh fixtures, revocation, requests and tokens per window, simultaneous stream limits, refill and budget caps. Support selectable mock OAuth flows with a loopback issuer and synthetic identities only.
- [ ] **M20.2** Implement fixed and versioned estimated usage, cache-prefix rules, expiry, reads, writes, model and tenant partitioning, explicit invalidation and cached versus fresh pricing. Distinguish usage emitted to the client from simulator ledger entries.
- [ ] **M20.3** Reserve and settle virtual cost using exact units, release unused reservations and account for failure, cancellation, retries, background jobs and agent children. Configure when a simulated provider charges. Never infer a price for missing data.
- [ ] **M20.T** Race the last credit, expire a token during a stream, advance beyond refill, change one prefix byte, test a shared child budget and isolate identical prompts under different keys. Reconcile reservations after restart.
- [ ] **M20.E** Show a transaction history with no actual billing and no cross-key cache hit. Reset this test ledger without touching other accounts.
