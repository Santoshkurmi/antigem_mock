# 0.1.0 review for Linux x86-64

[Candidate](../release/candidate.json) · [Load](performance.md#010-package-measurement) · [Long runs](qualification.md#010-packaged-studio) · [Package record](../release/reviews/m48.json) · [Client matrix](clients.md) · [Operator instructions](../release/PACKAGE.md) · [Recovery](#recovery-and-withdrawal)

**Decision for 31 December 2026 — hold public distribution.** Keep the two unsigned archives as offline developer builds. The source revision under review is [afa507f](https://github.com/Santoshkurmi/antigem_mock/commit/afa507fcbc7a23098cf23b1a3f0d0ef4d588d621). The candidate file identifies the exact minimal and Studio binaries, archives, fixtures, checks, dependencies and support boundaries. The manifest retains an empty public claims list. This review grants no permission to sign, tag, upload or install a release.

For newer source changes, see the [portable release workflow](updates.md#cut-a-release). The following evidence remains specific to the archived revision above.

## Verified checks

[Final workflow](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713) · [Machine-readable decision](../release/reviews/decision-0.1.0.json) · [Long-run report](../release/reviews/m49.json)

| Job | Result | Independent network checks |
| --- | --- | ---: |
| [Offline](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713/job/163839642447) | 79 minimal and 89 all-feature Rust cases, CLI and protocol regressions, workspace isolation, recovery, package instructions, SDK and Studio | 61 |
| [Performance](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713/job/163737930550) | All 14 workloads in both modes, repeated with a separate trace | 2 |
| [Long](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713/job/163737929998) | L01–L08 including both 100,000-turn virtual schedules and both 7,200-second passes | 7 |

All six identity records matched. The 70 network checks counted 321,302 scoped connections and zero outside attempts. The blocked probe used to test the observer is separate. No mandatory case was skipped. The first offline runner timed out while downloading Ubuntu dependencies. Only that job was retried, using the same source and limits. All three jobs passed.

## What a developer can use

| Area | Evidence boundary |
| --- | --- |
| Minimal | JSON validation, typed replay, reviewed logical-text packs, offline suites and virtual project checks. No listener or YAML. |
| Studio | The [local server](server.md), YAML scenarios, [embedded Studio](studio.md#primary-navigation), realtime and extensions. Use the [client and protocol table](clients.md) for exact SDK versions, operations, unsupported behavior and reference peers. |
| Startup | [Build on a clean host](packaging.md), verify both archive and file digests, then run the [bundled replay](../release/PACKAGE.md#verify-and-unpack). For the client tutorial use the [preview scenario](preview.md#start) and the checkout's [Python caller](../examples/client.py). |
| Operation | [Key separation](server.md#data-and-owner-routes), [keyboard navigation](dashboard.md#keyboard-and-layout), [v1 rule syntax](rules.md#author-a-rule), [example scenarios](scenarios.md#examples) and [first-run troubleshooting](preview.md#troubleshooting-a-first-run). |
| Safety | Follow [isolation requirements](safety.md) and the [boundary review](boundary-review.md). Use disposable state and synthetic data. Keep real execution and inference separate. No upstream fallback, provider spend or live service claim. |

The optional real workspace worker is exercised in a separate source build. The Studio package rejects attempts to preview real-file jobs. The export can be reviewed with the separate worker without changing files. An external client could still perform actions on its own. Restrict that client independently.

The Linux ARM64 rehearsal and the x86-64 container smoke test do not extend the support scope. Windows and macOS have [compile evidence only](packaging.md#platform-boundaries). The external AntiGem Agent remains unverified. Coverage is bounded to the named synthetic fixtures and client versions. There is no production support window. The internal evidence applies to this exact pair from 31 December 2026 until replacement or withdrawal. Reopen the affected check immediately if a dependency, feature, target or behavior changes.

## Reproduce the review

Start each job from the same clean checkout on a separate Ubuntu 22.04 x86-64 runner with four vCPUs. Use the [test toolchain](packaging.md#build-from-reviewed-inputs) and the [pinned client dependencies](clients.md#reproduce). Complete dependency preparation before isolation. At setup record the actual CPU model in both measurement plans without changing any limits. Preserve that value with the raw plan digests. This [checker](../checks/candidate.py) computes SHA-256 over sorted path-to-file-hash maps of tracked inputs. For comparisons it canonicalizes the two measurement documents, omits just the host CPU name and removes the runner-specific tool directory from wrapper paths. The drivers verify the actual CPU model and count before measurement.

1. In the **offline** job run `bash checks/offline.sh`. Preserve the all-feature executable as target/preview-worker for the separate worker preview. Run the [failure reducer](qualification.md#reduce-an-assertion-failure) on examples/history-failure.json.
2. In **each** job run `bash checks/packages.sh` and `python3 -B checks/candidate.py start`. A changed executable, archive, file group or fixture fails the check. Recheck that identity at the end of every job. Keep the jobs on disposable machines with no release credentials.
3. Finish **offline** with `bash checks/container.sh`, `bash checks/candidate.sh`, the [SDK gate](clients.md#reproduce), `PACKAGE_REVIEW=1 OBSERVE=1 bash checks/studio.sh` and `python3 -B checks/candidate.py offline`. The [maintenance tests](../checks/candidate.sh) also reproduce the package instructions and sample conversation from disk.
4. For **performance**, run `bash checks/load.sh > target/load.log`, `python3 -B checks/load_report.py target/load.log` and `python3 -B checks/candidate.py performance`. Keep the [load ceilings](../checks/load.json). Measure without tracing first and repeat independently under observation.
5. For **long**, use the [eight-workload sequence](qualification.md#run-all-eight-workloads) with a new target/long directory for its output and /dev/shm for temporary state. Keep every workload on the same host with one binary and [one budget](../checks/qualification.json). Execute both complete 7,200-second windows. Finish with `python3 -B checks/candidate.py long`. A rehearsal, partial log or shorter run is insufficient.

Compare all six `M49 verified` records. The initial and final identities in each job must agree with one another and with the pinned candidate. Compare executable receipts from the load and long reports with the corresponding archive entries. Keep the [verification contract](verification.md) in force. A failure, a missing mandatory measurement or outside traffic invalidates the affected claim.

## Maintenance rehearsals

- **Provider revision.** The [preset test](../checks/presets.py) imports a reviewed synthetic update, previews the DeepSeek model replacement, rejects a modified document with a stale review, activates the reviewed revision and verifies the old alias disappears. Rollback restores it without changing a user-created model. Expired and quarantined entries fail independently of other providers. This exercises a local compatibility preset.
- **Pack retirement.** The [candidate test](../checks/candidate.py) simulates a retired text-v0 adapter with an internally consistent manifest. Inspection identifies the missing version pin. Running the pack and extracting its rules both fail. Review the original synthetic recording, seal a separate replacement, compare its bytes with the known text-v1 pack and replay all three turns. The retired input must remain byte-identical. No currently supported pin was retired by this exercise.

## Recovery and withdrawal

The project maintainer owns withdrawal and recovery. Stop affected instances, isolate suspect archives and preserve the last verified installation, configuration, recordings and database backup. Keep private evidence local. For an interrupted migration use [the backup procedure](../release/PACKAGE.md#upgrade-and-rollback), validate schema and checksums, restore into a new path, reattach only reconciled sessions and verify the known replay and both health identities. Revoke stale handoffs. Never automatically repeat a tool action whose delivery is uncertain.

Withdraw the failed operation or target until its negative control, recovery test and affected cumulative gates pass again. A new source or package digest requires a fresh candidate and a new decision. If the previous package is unavailable, return to the verified source baseline in an isolated environment. Rebuild before accepting any client traffic.

## Next review queue

| Priority | Trigger and action | Required evidence |
| --- | --- | --- |
| Immediate | Any failed test, off-target operation, exposed marker or data loss | Minimized reproducer, quarantined scope, restoration proof and clean rerun |
| Before distribution | Owner selects a channel and target | Review system libraries and third-party notices, signing and provenance, installation and withdrawal, support dates and explicit owner authorization |
| Next client update | API drift, renamed models, deprecations or a new SDK pin, including reconsideration of openai 7.83.0 under the normal package-age policy | Independent wire fixtures, paired client versions, dated retirement or retained pin and regression results |
| On request | Additional language SDKs, provider profiles, external AntiGem Agent, a new operating system or architecture | Pinned, independently isolated client or native host, negative controls, complete target tests and a scoped decision |
