# Evidence ledger

[Progress](progress.md) · [Roadmap](ROADMAP.md) · [Verification contract](docs/verification.md)

This ledger separates planning checks from executed software tests. Retain failed or superseded records and link the replacement. Never put credentials, local user paths or private transcripts here.

<a id="run-m00"></a>

## RUN-M00 · 2026-12-29 · Freeze MIT scope and audit native provider contracts

**Accepted** — Reviewed the first seven operations, three SDK source trees and 13 comparison projects. Selected independent Rust, scoped test identities, SolidJS/TypeScript and MIT. See [the contract](research/first-target.md) and [decisions](DECISIONS.md).

All 41 documentation inputs returned HTTP 200. Verified their downloaded bytes against recorded SHA-256 and the 16 source revisions against the reviewed repositories. Ran `python3 -B checks/review.py` with and without a private source-cache directory. Checked the 338 IDs, 762 provider/route pairs, 29 labels, 57 pins, ledger and local links. A deliberately changed route count must fail. Reviewed a successful turn, rejected key, interrupted tool proposal and denied effect by hand. Reviewed D01–D05 against the phase order and controls. `git diff --cached --check` passed.

**Limits** — Design evidence only. No SDK, vendor endpoint or competing simulator was executed. Source snapshots may change. No release or real model access.

**Recovery** — Pin the audited sources and reopen the affected decision if a contract diverges.

<a id="plan-001"></a>

## PLAN-001 · 2026-12-29 · Planning baseline

Scope is the documentation and draft sample data only. This entry does not close M00 or establish any server behavior.

**Result** — The planning checks passed. Python 3 and PyYAML 6.0.3 were used for an independent, temporary document and arithmetic review. No product code, SDK, provider, browser, agent or live tool was exercised.

| Check | Result |
| --- | --- |
| Navigation and formatting | 28 files, 22 Markdown pages. All 291 relative links including anchors resolved. Checked table columns, unique headings, closed fences, file reachability, whitespace and absence of personal paths or credential markers. External links are research references. No claim that each URL is reachable or frozen. |
| Roadmap integrity | Seven milestone pages, 53 unique ordered phase IDs, 159 numbered tasks and 106 separate test and exit gates. All open. Predecessors, index links, totals, D04, 12 verification groups and eight long-run workloads agree. |
| Inventory | Compared all 338 projected records and the attribution notice with the source. 328 shared IDs, two v1 only, eight v2 only, 10,508 v2 chat records, 762 provider/route pairs and 29 unique operation labels. Matrix counts and phase references matched. A source-hash transcription error found on first review was corrected and rechecked. |
| Example data | Parsed one JSON and three YAML files with duplicate-key rejection plus the weighted YAML snippet. Checked expected match, wrong model, case mismatch, missing tool, temperature boundary, approval, denial, terminal state and synthetic file expectations with independent example logic. |
| Long conversation | Enumerated the 10,000 driver inputs and checked 9,990 ordinary selections and 10 report selections. For one report, independently expanded shortest and longest possible labels. Both produced 280,000 loop steps, 10,000 headings, 80,000 rows, 10,000 closing markers and the expected final marker. Payload bounds were 3,120,092 and 4,000,092 UTF-8 bytes. |
| Large response | Generated the design example's 1,048,576 numbered ASCII lines incrementally into a counting hash sink, 1,024 bytes each including LF. The 1,073,741,824 decoded bytes produced SHA-256 `e25d8f719da1f672a853e5765928c5f92f338bcb25c8c4441c33868030f7e55a`. The payload was never stored in the repository. |

**Repeat the arithmetic** — For the fixed-line case iterate from 1 through 1,048,576. Encode `entry=<decimal index> ` and ` end=<decimal index>` in ASCII. Insert enough lowercase x bytes between the two strings to reach 1,023 bytes and append one LF. Feed those bytes in order to a SHA-256 sink without a BOM, HTTP framing or JSON escapes. For the variable case, use each possible label length at its minimum and maximum and substitute one-based counters into each string. Count the rule hit at every multiple of 1,000. Repeat the document checks against the exact staged tree and run `git diff --cached --check`.

**Limitations** — The counting pass validates example arithmetic only. It measures no network throughput, streaming fidelity, memory plateau, actual conversation retention or SDK compatibility. The per-endpoint source audit, test infrastructure, product license decision and all implementation gates remain open.

## Template for phase results

- **Identity** — Stable evidence ID, date, phase and step IDs, target OS and architecture, build features, candidate digest, dependency versions, profile and client versions.
- **Inputs** — Synthetic case names, revision, seed, workload dimensions, schedule, expected outcomes, numeric thresholds and isolated environment.
- **Execution** — Reproducible commands, actual run scope, observer method, requested and completed work, attempts, failures, skips and cancellation.
- **Results** — Counts, resource measurements, observed effects, unsupported combinations, unresolved risks, independent network evidence and real spend.
- **Review** — Verdict, affected claims, regressions, cleanup, recovery, invalidated evidence and next action. Mark missing or unrun checks explicitly.
