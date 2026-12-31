# 7 · Verification and delivery

[Roadmap](../ROADMAP.md) · [Design](../docs/verification.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — Reproduce a passing or failing test on a clean offline host and review a specific release target.

<a id="m44"></a>

## M44 · Test runner, CI and reproducible reports

After [M43](../phases/06-ecosystem.md#m43). Promote the development harness into a supported user workflow.

- [x] **M44.1** Expose headless validation, dry run, ephemeral server, run, replay, compare, reset, coverage, minimization and export via CLI, typed Rust library and authenticated local management API. Define documented exit codes and graceful interruption.
- [x] **M44.2** Support seeded matrices over provider, parameters, accounts, versions and faults, pairwise selection plus mandatory high-risk combinations. Shard independent runs with fresh state. Include capability-based exclusions, test timeouts, fixed budgets and retry reporting.
- [x] **M44.3** Produce concise terminal summaries, redacted JSON, JUnit XML and a local accessible report. Offer a SolidJS viewer with trace bookmarks, diff and replay instructions. Export optional local spans and counters without background telemetry.
- [x] **M44.T** Run the same pack via each interface and two isolated CI shards. Verify exact failed case IDs, no hidden reruns, deterministic comparison, escaping of hostile output, zero external attempts, interruption and partial report recovery.
- [x] **M44.E** Publish one copyable offline CI recipe with pinned dependencies and failure artifacts. Keep local text and JSON reports available without a browser.

<a id="m45"></a>

## M45 · Load generation and performance profiles

After [M44](../phases/07-delivery.md#m44). Measure simulated service behavior separately from client and environment overhead.

- [x] **M45.1** Implement fixed rate, closed loop, ramp, burst, concurrent conversations, slow readers and mixed provider distributions against an owned local test target only. Separate warmup, measurement, cooldown and cancellation.
- [x] **M45.2** Measure accepted and completed requests, time to first byte and content, inter-event gaps, percentiles, throughput, queue wait, missed arrivals, outstanding jobs, connection counts, CPU, memory and disk. Account for work dropped before admission.
- [x] **M45.3** Publish baseline profiles for the minimal binary, studio, scripts, parallel tool streams and long-chat driver. Compare with and without observation overhead. Establish reproducible target-specific thresholds before accepting results.
- [x] **M45.T** Run steady load, burst, overload, recovery, slow client, early abort and a noisy tenant. Check fairness, cleanup, stable resource ceilings, lag and independent external connection counts.
- [x] **M45.E** Save the environment, actual duration, samples and limitations. Provide a stop switch and drain work without waiting indefinitely on stalled clients.

<a id="m45a"></a>

## M45A · Long-run qualification and failure minimization

After [M45](../phases/07-delivery.md#m45). Verify that large output, long history and concurrent clients can coexist.

**Accepted 30 December 2026.** The [paired qualification](../evidence.md#run-m45a) repeated the [checkpoint](../evidence.md#run-m45a-checkpoint) on one build and added both 7,200-second windows. [Reproduction guide](../docs/qualification.md#resume-on-another-pc).

- [x] **M45A.1** Run the full [L01–L08 matrix](../docs/long-runs.md#workloads). Measure separate counters for logical output, wire bytes, working memory, retained trace, active observers, requested versus forwarded context and durable storage. Declare thresholds and free-space checks first.
- [x] **M45A.2** Exercise multiple day-scale virtual schedules and a separate real-time soak. Add client stalls, periodic interruptions, clock jumps, cancellation, delayed tool results, forced restarts and checkpoint comparisons. Preserve exact workload size and duration.
- [x] **M45A.3** Minimize a failing case by shrinking loop counts, history segments, actor sets and scheduled faults while preserving dependencies, triggering predicate and assertion failure. Export the reduced example with an explicit comparison against the original.
- [x] **M45A.T** Use a known failure fixture to prove reduction. Repeat seeded runs from a clean host and from a checkpoint. Compare idle baselines, peak and settled memory, handle counts and cleanup after cancellation.
- [x] **M45A.E** Publish verified sizes and costs by build. A smaller or truncated run never substitutes for a larger declared gate. Preserve failures for replay and apply lower advertised limits only after a new review.

<a id="m46"></a>

## M46 · Isolation, privacy and resilience review

After [M45A](../phases/07-delivery.md#m45a). Verify boundaries across enabled surfaces, including import, replay and active clients.

- [x] **M46.1** Audit control authentication, origin checks, bind controls, route separation, revocation, log redaction, storage permissions, private artifacts, renderer escaping, tool mediation, workspace boundaries and extension restrictions against [safety requirements](../docs/safety.md).
- [x] **M46.2** Review malformed input handling, deterministic property tests, duplicate delivery, restart recovery, disk-full behavior, scheduler fairness, large uploads, loop limits and stale approvals. Test migrations and restoration on disposable state.
- [x] **M46.3** Inspect dependency and data inventories, build features, packaged assets, telemetry, update paths and default process permissions. Capture actual network isolation independently of the simulator's report.
- [x] **M46.T** Use a throwaway environment to repeat all boundary cases from V01–V12 and L01–L08 as applicable. Search every export for synthetic sentinels, verify zero off-target effects and repeat after forced restart.
- [x] **M46.E** Block affected releases on exposure, unintended actions, unexplained escape attempts or data loss. Record remediation, withdrawal and rerun requirements.

<a id="m47"></a>

## M47 · SDK and protocol compatibility matrix

After [M46](../phases/07-delivery.md#m46). Identify precisely what a support claim covers.

- [x] **M47.1** Pin official Python and TypeScript clients for the four primary API families and reference clients for native and agent protocols. Add Rust, Go, JVM, .NET and additional SDK targets explicitly by user demand and isolation feasibility.
- [x] **M47.2** Compare request bytes, parsed responses, assembled text and tools, usage, retry behavior, error classes and cancellation against independent reference fixtures. Add differential testing across SDK versions and profile revisions with reviewed normalization.
- [x] **M47.3** Review upstream drift, deprecations and known differences. Test AntiGem Agent as an optional external client on an isolated project without coupling the products. Preserve exact version and feature evidence, failures and retirement dates.
- [x] **M47.T** Run the full declared client matrix, with positive, unsupported, malformed, lost delivery and long-stream cases. Deliberately break an expectation to prove detection. Record disabled and unverified surfaces separately.
- [x] **M47.E** Publish a dated operation-level matrix with evidence links. Pin the last compatible revision or withdraw a broken row.

<a id="m48"></a>

## M48 · Packaging, upgrades and distribution preparation

After [M47](../phases/07-delivery.md#m47). Produce reviewable artifacts for each approved host.

- [x] **M48.1** Build minimal and studio-enabled packages for selected Linux, Windows and macOS architectures, with ARM64 evidence per host. Prepare a non-root container with explicit private networking and writable test storage. Keep optional workers separate.
- [x] **M48.2** Bundle SolidJS assets, help, schemas, example packs, third-party notices and an inventory of components. Document offline deployment, port selection, CI readiness, credentials, local data, backup, uninstall and recovery.
- [x] **M48.3** Prepare reproducibility records and artifact checksums. Test configuration and workspace migration, version refusal, backed-up downgrade, interrupted upgrade and restoration of older recordings. Separate publication credentials from build jobs.
- [x] **M48.T** On each target, use an isolated clean host for startup, SDK smoke, browser launch, no-network operation, data migration, rollback and shutdown. Compare package contents and D04 dependencies to approved inventory.
- [x] **M48.E** Attach target-specific results. Withdraw failed artifacts, retain verified backups and leave distribution to explicit authorization.

<a id="m49"></a>

## M49 · Release decision and maintenance

After [M48](../phases/07-delivery.md#m48). Repeat for each named version and target.

- [ ] **M49.1** Freeze the candidate revision, exact packages, supported operations, client matrix, security boundaries, measured budgets and known issues. Reconcile README, examples, tutorials, API docs, scenario reference, keyboard guide and troubleshooting against actual behavior.
- [ ] **M49.2** Run the cumulative offline gate and separate performance and soak jobs on that candidate. Compare source, fixture, dependency and package digests across reports. Rehearse introduction of a new provider revision and deprecation of an old pack.
- [ ] **M49.3** Record release, hold or rollback with unresolved risks, support window, migration path and recovery owner. Create the next review queue for API drift, compatibility updates, user-requested profiles and failed tests.
- [ ] **M49.T** Require zero skipped mandatory cases, zero unintended external calls, zero real spend, verified restoration and all V and L gates for advertised scope. Reproduce an in-tree example on a clean target from its written instructions.
- [ ] **M49.E** Record the local review decision and commit with target and version. No push, tag publication, upload, install or distribution follows automatically.
