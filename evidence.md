# Evidence ledger

[Progress](progress.md) · [Roadmap](ROADMAP.md) · [Verification contract](docs/verification.md)

This ledger separates planning checks from executed software tests. Retain failed or superseded records and link the replacement. Never put credentials, local user paths or private transcripts here.

<a id="run-m00"></a>

## RUN-M00 · 2026-12-29 · Freeze MIT scope and audit native provider contracts

**Accepted** — Reviewed the first seven operations, three SDK source trees and 13 comparison projects. Selected independent Rust, scoped test identities, SolidJS/TypeScript and MIT. See [the contract](research/first-target.md) and [decisions](DECISIONS.md).

All 41 documentation inputs returned HTTP 200. Verified their downloaded bytes against recorded SHA-256 and the 16 source revisions against the reviewed repositories. Ran `python3 -B checks/review.py` with and without a private source-cache directory. Checked the 338 IDs, 762 provider/route pairs, 29 labels, 57 pins, ledger and local links. A deliberately changed route count must fail. Reviewed a successful turn, rejected key, interrupted tool proposal and denied effect by hand. Reviewed D01–D05 against the phase order and controls. `git diff --cached --check` passed.

**Limits** — Design evidence only. No SDK, vendor endpoint or competing simulator was executed. Source snapshots may change. No release or real model access.

**Recovery** — Pin the audited sources and reopen the affected decision if a contract diverges.

<a id="run-m01"></a>

## RUN-M01 · 2026-12-29 · Add offline Rust replay and bounded v1 contracts

**Accepted** — Created a locked Rust workspace with a socket-free engine, typed events and receipts, a JSON/YAML CLI, [schema and examples](docs/replay.md), independent network checks and the candidate manifest.

Linux x86_64, Rust 1.97.0. Ran `bash checks/offline.sh --clean` then the same gate with the normal target cache, including repeated locked offline release builds. Both feature sets passed eight Rust tests each on both runs, CLI smoke and negative tests, rustfmt, Clippy with warnings denied, empty dependency-cache rejection, metadata and dependency review. Independent strace 7.4 in isolated network namespaces detected the blocked control and zero IP peers for the actual tests. Zero provider spend. The temporary tracer was extracted outside the checkout after matching the distribution package digest. `python3 -B checks/schema.py` passed against jsonschema 4.26.0 for the script and four output records with ten negative controls. The README command, YAML validation and staged whitespace checks passed.

| Selection | Release bytes | Clean VmHWM KiB | Cached VmHWM KiB |
| --- | ---: | ---: | ---: |
| JSON only | 563344 | 2400 | 2408 |
| With YAML | 702200 | 2596 | 2572 |

An earlier clean check hit a shell offset error after the runner was changed during execution. A draft reference check caught a missing guide. Both final runs used the completed guide and unchanged runner. Measurements use the CLI's own Linux VmHWM before exit, outside tracing, under a 64 MiB address-space limit. The two builds shared a host, so no timing claim is made.

**Limits** — Synthetic single-turn replay only. No provider socket, SDK or live effects. The reference resource figures are specific to the small sample.

**Recovery** — Reject an invalid replacement before activation. Omit the YAML feature to retain only JSON. Restore the pinned contract if a migration fails.

<a id="run-m02"></a>

## RUN-M02 · 2026-12-29 · Serve isolated loopback endpoints with scoped test keys

**Accepted** — Added separate HTTP data and control listeners, private credential handoff, expiry, revocation, resource bounds, readiness, metrics and drain. See [the server guide](docs/server.md).

On Linux x86_64 with the M01 toolchain, `bash checks/offline.sh` passed eight Rust tests per selection, CLI regressions, format, Clippy, dependency, offline and observer checks. Repeated release builds passed. The [independent client](checks/server.py) observed two live instances → separate IDs → correct-key 200 → invalid, expired and revoked 401 → wrong provider 403 → wrong media 415 → known and chunked oversized requests 413 → oversized header 431 → slow body 408 → failed second bind and interrupted readiness without artifacts → 32 occupied data slots and usable control → signal drain and owner shutdown 202 → closed ports and removed credentials. Confirmed no secret values on startup or logs. The syscall observer saw 78 scoped connections and zero outside attempts. Real spend zero.

The first oversized-body test wrote after the server rejected a declared size. Switched to Expect: 100-continue and separately tested an over-limit chunked body. A 17 KB header passed the HTTP buffer setting during initial tests. Added a parsed-field limit and reran the full suite. Inventory reviewed for 46 locked third-party packages.

**Limits** — Linux single-user HTTP only. This phase checks identity and lifecycle. No SDK generation or real provider was tested.

**Recovery** — Stop the process, discard its keys, or build without the server feature.

<a id="run-m03"></a>

## RUN-M03 · 2026-12-29 · Add native model discovery and atomic catalog revisions

**Accepted** — Added native lists and details, scoped test-key model views, alias checks, catalog preview, export, activation and rollback. Immutable catalog pins let an existing run keep its view. [Local instructions](docs/catalog.md).

Linux x86_64. The locked minimal and full selections passed `bash checks/offline.sh`, including eight Rust tests each, release builds, CLI, static analysis, independent isolation checks, service lifecycle (78 connections) and raw picker (95 connections). The picker verified hidden aliases, stale and cross-account cursors, revoked key between pages, duplicate and invalid input refusal, failed reload, pinned revision, rollback, and exactly 1,000 ordered synthetic models in batches of 37. Independent trace showed zero outside attempts.

The separate `bash checks/sdk.sh MODULE_DIRECTORY` run with CPython 3.14.7 and test-only wheels passed list and detail calls in openai 3.76.1, anthropic 2.25.0 and google-genai 3.12.0. Anthropic and Gemini followed two pages. OpenAI retrieved a limited first page with extra_query. Confirmed 14 loopback connections including lifecycle checks, zero outside attempts and zero provider spend. No real keys involved.

**Limits** — Discovery only, model metadata is synthetic. No generation, user account, cloud routing or live interoperability is implied.

**Recovery** — Roll back with the expected revision or restart with a saved local snapshot. Revoke keys to withdraw pinned views.

<a id="run-m04"></a>

## RUN-M04 · 2026-12-29 · Normalize Chat inputs and retain redacted inspector metadata

**Accepted** — Implemented strict and exploratory normalization of Chat Completions inputs and a 64-record owner-only window. Added structural inspection for explicitly supplied synthetic data, field sources and bounded diffs. [Guide and corpus](docs/inspection.md).

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed 11 Rust tests per feature selection, format, static analysis, dependency, build, CLI and network controls. Matched the independently written corpus, preserved role order and image placeholders, tested unsupported capabilities and malformed roles, duplicate fields, UTF-8, interrupted upload, omitted, null, false, zero and empty values. Credentials and sentinel text were absent from retained metadata, validation errors, diffs, startup and exit logs. Verified record eviction. Lifecycle, inspection and discovery checks observed 78, 88 and 95 scoped connections respectively. `bash checks/sdk.sh MODULE_DIRECTORY` repeated the three pinned SDK discovery checks over 14 scoped connections. Zero outside attempts and zero spend.

**Limits** — Chat dialect only. Structural previews retain no raw content. Full tool exchange semantics and additional native formats remain scheduled.

**Recovery** — Use strict validation, stop the instance to clear its inspector, or run only offline replay.

<a id="run-m05"></a>

## RUN-M05 · 2026-12-29 · Select editable response plans with isolated sequences

**Accepted** — Added the [rules format](docs/rules.md), validation and non-mutating explanations, explicit demo fallback, account-local sequences, response plans and atomic replacement.

Linux x86_64. `bash checks/offline.sh` passed 15 minimal and 16 full Rust tests, two release builds per selection, formatting, Clippy, CLI and negative tests. Verified wrong-model miss, literal case, tie rejection, explicit fallback, reported slot, fixed JSON and usage, native error plan, 16 distinct concurrent reservations, isolation by key and retained cursor after a refused edit. The network observer recorded 78 lifecycle, 37 rules, 88 inspection and 95 discovery connections. The three SDK discovery regressions passed via `bash checks/sdk.sh MODULE_DIRECTORY` with 14 scoped connections. No outside attempts or real spend.

**Limits** — Static and sequential plans on the initial Chat format. The diagnostic result is not a native generation response. State lasts for this process and scenario revision.

**Recovery** — Restore the prior rule content under a higher revision or restart with the approved file.

<a id="run-m06"></a>

## RUN-M06 · 2026-12-29 · Serve Chat Completions and embed the SolidJS inspector

**Accepted** — Delivered the [first preview](docs/preview.md) with one-choice JSON and paced SSE, optional usage, native errors, retry fixtures and a local control-port inspector. Built from SolidJS and TypeScript using pnpm.

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh --clean` passed 15 minimal and 16 full Rust tests, format, Clippy, dependency audit, validation, raw HTTP and CLI regressions. Minimal and full release sizes were 707,624 and 1,853,112 bytes. Observed 78 lifecycle, 23 raw chat, 37 rules, 88 inspection and 95 discovery connections. The independent HTTP reader verified discovery, JSON, paced chunks (75 ms minimum to completion for the sample), split Unicode, fixed usage, one terminal, wrong key and model, unsupported tools, incomplete transfer, reconnect, cancellation, disabled streaming and shutdown. Trace checks showed zero outside attempts.

`bash checks/sdk.sh MODULE_DIRECTORY` passed the [pinned SDK matrix](docs/preview.md#local-support-matrix) on 21 scoped connections. With automatic retries off, six chat requests included one throttle and one explicit retry. `pnpm --dir studio run build` passed strict TypeScript and D04 manifest, dependency and emitted bundle checks. 28,047 bytes of local assets. `CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed on Chromium 156.0.8078.4 in an isolated namespace. Verified invalid login, file login, lock, no browser storage, pause, filters, keyboard, mobile viewport, hostile content and same-origin application requests. Inspected light and dark screenshots. Also ran the documented single launch and terminal client in isolation. No actual provider traffic or spend.

**Limits** — Only the named synthetic profiles and SDK versions were exercised. Stream completion means producer completion. Browser isolation and page request observation are separate from server syscall evidence. No vendor acceptance or package distribution.

**Recovery** — Disable the studio feature, pass --no-stream for JSON only, or restore a prior scenario file.

<a id="run-m07"></a>

## RUN-M07 · 2026-12-29 · Add Responses streams and opt-in scoped continuation

**Accepted** — Implemented [two Responses profiles](docs/responses.md) with ordered item events, bounded storage, separate common profile, incomplete and failed outputs, cancellation and independent branches.

Linux x86_64. `bash checks/offline.sh` passed 15 minimal and 16 full Rust tests, release builds, CLI, lint, dependencies, studio build, isolation and prior service cases. [Raw Responses cases](checks/responses.py) observed 180 scoped connections. Verified literal and typed turns, two branches with distinct items, omitted and false storage, prior instruction isolation, wrong owner, TTL, malformed ID, delete, capacity eviction, disabled store, event parity, incomplete item, terminal failure, canceled and missing terminal. No marker retained in inspector. Earlier raw suites passed across 321 connections. `bash checks/sdk.sh MODULE_DIRECTORY` passed openai 3.76.1 create, retrieve, continuation, deletion and 404 plus earlier SDK cases on 26 scoped connections. The initial SDK assertion expected the wire deletion object. Corrected after confirming the client's None return type and independently verified the acknowledgment. `bash checks/studio.sh` passed Chromium checks. Zero outside attempts observed in server and SDK traces and zero provider spend.

**Limits** — One text item per result, no hosted or background operations. Storage is limited to test data in this process. The Open Responses profile is stateless.

**Recovery** — Start with --response-ttl 0 and send explicit history to disable stored continuation.

<a id="run-m08"></a>

## RUN-M08 · 2026-12-29 · Stream versioned Anthropic Messages and tool block fixtures

**Accepted** — Added [Messages](docs/messages.md) native and gateway paths, synthetic token counts, cumulative usage, content blocks, server search results, pause, refusal and malformed event controls.

Linux x86_64. `bash checks/offline.sh` passed 15 minimal and 16 full Rust tests, formatting, Clippy, inventory, both builds, SolidJS assets and independent loopback regressions. The new reader exercised 29 connections. Checked missing, invalid, legacy and current version headers, gateway credentials and beta refusal. Verified ordered mixed blocks, declared tool enforcement, tool result identity, hosted search, partial arguments, duplicate indexes, unexpected event, bad order, overload before and after headers and abrupt close. Switched the test reader from line iteration to whole-transfer completion checks because EOF alone masked a missing HTTP terminator. `bash checks/sdk.sh MODULE_DIRECTORY` passed 40 scoped connections with anthropic 2.25.0 token count and message streams plus OpenAI and Gemini regressions. Confirmed cache and usage parity, future-event visibility in the raw iterator, SDK errors for overload and interruption, and completed tool input. Chromium preview smoke passed via `bash checks/studio.sh`. Zero outside attempts observed in the HTTP and SDK suites. No real spend.

**Limits** — Synthetic subset, two versions on the common paths. Resumable beta is explicitly unsupported. No actual hosted tool ran.

**Recovery** — Select the supported stable header and remove an invalid wire override. Revert the scenario with a fresh revision.

<a id="run-m09"></a>

## RUN-M09 · 2026-12-29 · Implement Gemini content, cached prefixes and Interactions

**Accepted** — Added [Gemini v1 and v1beta](docs/gemini.md) profiles for content, counts, safety, multiple candidates and version-specific streams. Added typed interaction steps, optional scoped continuations, cache fixtures and deadlines.

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed 15 minimal and 16 full Rust tests, static checks, studio build, CLI and prior HTTP suites. The independent Gemini reader exercised 66 scoped connections including omitted role, encoded and invalid paths, count, three candidates, no-candidate block, empty length stop, function parts, cache ownership, expiry, API selection, disabled store, transfer truncation and deadline cutoff. `bash checks/sdk.sh MODULE_DIRECTORY` passed on 57 scoped connections including google-genai 3.12.0 v1 and v1beta generation, SSE, blocked prompt, two candidates, counts, v1beta Interactions steps and stored continuation. The first SDK run exposed a stream=false retrieval query and string-valued interaction error code. Corrected the adapter and repeated both suites. Prior OpenAI and Anthropic cases, Chromium inspector smoke and D04 audit passed. No outside attempts recorded by service and SDK traces. No provider spend.

**Limits** — Only declared fixture profiles. No live media, real inference, actual hosted tools or vendor signature authenticity.

**Recovery** — Select --gemini-api v1 or v1beta, disable storage with --response-ttl 0, or restore a prior snapshot.

<a id="run-m10"></a>

## RUN-M10 · 2026-12-29 · Schedule native stream records and measure transport pressure

**Accepted** — Shared timing and transfer path across supported adapters. Added [schedule controls](docs/streaming.md), byte-level chunking, deterministic jitter, named pauses, heartbeat comments, injected damage and counters. The raw short-body peer is test only.

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed 19 minimal and 20 full Rust tests, both release builds, static checks and prior suites. Fixed-clock tests included seed 71, group timing, target validation and deterministic ordering. In the independent 36-connection [transport run](checks/timing.py) the 911-byte reference arrived as 911 one-byte slices. All two-way splits reassembled identically. The data socket accepted 5,687 HTTP bytes including framing. Wall-clock delay was inside the declared 0.25–4 s range. Verified pre-header EOF, missing, repeated, swapped, unknown, malformed and invalid JSON events, cut bytes, mid-stream abort, seven cancellation boundaries, parallel readers, partial arguments via Messages and an observed stall before the 600,000-byte response completed. The reader also rejected an intentionally short Content-Length body. SDK checks across three providers passed via `bash checks/sdk.sh MODULE_DIRECTORY` on 57 scoped connections. Chromium and D04 checks passed. Zero outside attempts in traced suites and zero actual spend.

**Limits** — Regular authored streams prepare at most 8 MiB of rendered records and deliver them on demand. This is not the later large generator. Receiver observations and server socket counters have different units. No claim about TCP resets or packet boundaries.

**Recovery** — Remove wire.schedule for the standard stream or use --no-stream. Keep malformed length tests confined to the independent peer.

<a id="run-m11"></a>

## RUN-M11 · 2026-12-29 · Simulate visible reasoning and scoped continuation handles

**Accepted** — Added [reasoning fixtures](docs/reasoning.md) for summary, redaction, answer-only, budget and timing variants, and per-run continuity checks.

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed both build selections (19 minimal, 20 full Rust tests), static checks, studio build, CLI, prior protocol and scheduling regressions. The [independent fixture tests](checks/reasoning.py) passed over 53 scoped connections. Verified missing and empty summaries, interleaved tool and thought blocks, masked content, interruption and budget stops. Rejected modified text, mismatched, shifted, missing, replayed and expired handles and reuse by a different test key, instance, model or provider. No protected placeholder appeared in retained inspector history. `bash checks/sdk.sh MODULE_DIRECTORY` passed the pinned Python SDK matrix on 66 scoped connections, including Responses summaries, Messages thinking and signature deltas and Gemini thought parts. `bash checks/studio.sh` passed browser checks. Zero outside attempts in traces and zero spend.

**Limits** — Synthetic visible data only. No genuine vendor signature or access to private model reasoning. A test key scopes the run. Use separate test keys for isolation.

**Recovery** — Remove wire.reasoning for plain fixtures. Revoke affected keys or restart to clear the registry.

<a id="run-m12"></a>

## RUN-M12 · 2026-12-29 · Correlate parallel tool calls across four API formats

**Accepted** — Added [portable tool proposals](docs/tool-calls.md), independent call and item IDs, split arguments, bounded pending groups, checked result matching, refusal and explicit malformed cases. No execution authority is attached.

Linux x86_64. `bash checks/offline.sh` passed 19 minimal and 20 full Rust tests and all prior build and loopback checks. The 30-connection [tool reader](checks/tools.py) verified required and forbidden choice, named mismatch, missing offers, schema denial, reverse delivery, mixed and partial groups, error receipts, binary references, duplicate, late and truncated results. A first regression pass revealed a no-op M03 edit after enabling tools on demo-b. Toggled the existing setting to keep the two-change expectation and repeated the whole suite. `bash checks/sdk.sh MODULE_DIRECTORY` passed the three pinned SDKs on 79 scoped connections including text → two calls → reversed synthetic results → text on Chat, Responses, Messages and GenerateContent. Verified independent item and call IDs, alternating argument indexes, exact client arguments and final text. Chromium smoke and D04 passed. Zero observed outside attempts or real spend.

**Limits** — A key is one run scope. The current result group must be complete in one request. Calls are synthetic and do not establish that an external tool executed. No host effect observed or required.

**Recovery** — Revoke the test key, restore the last valid rule and start a fresh isolated group. Never replay an uncertain real effect.

<a id="run-m13"></a>

## RUN-M13 · 2026-12-29 · Generate schema-constrained output and reconcile usage

**Accepted** — Added [structured reply profiles](docs/output.md), a bounded local schema resolver, negative fixtures, multiple choices, probabilities, citations and a [provider matrix](research/compatibility.md).

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed 22 minimal and 23 full Rust tests and all cumulative builds, static checks and raw protocol regressions. The new [reader](checks/structured.py) observed 26 scoped connections and checked exact and generated JSON, escaped Unicode, missing usage, mismatch, content filter, partial object, refusal, extra choices, recursive and remote schema rejection and context overflow. The first parity check caught the estimator counting SSE options. Changed estimation to normalized input and repeated both paths. `python3 -B checks/schema.py` passed the independent draft schema and invalid object controls. `bash checks/sdk.sh MODULE_DIRECTORY` passed on 89 scoped connections. All four primary adapters returned the expected structured object through their pinned clients. `bash checks/studio.sh` and D04 passed. Zero outside attempts in traces and zero actual provider spend.

**Limits** — Explicit schema subset, fixture log probabilities and estimated counts. No claim of general schema satisfiability, vendor tokenization or live support.

**Recovery** — Supply an exact user object if bounded generation fails, use plain text, or restore the previous rule version.

<a id="run-m14"></a>

## RUN-M14 · 2026-12-29 · Match nested request conditions with safe capture and comparison

**Accepted** — Implemented [conditional routing](docs/matching.md) with typed selectors, bounded paths, regex, NFC, keyed captures, labels, comparison summaries, short-circuit counts and lint checks.

Linux x86_64. `bash checks/offline.sh` passed 25 minimal and 26 full Rust tests, CLI, build, dependency, formatting, static and protocol checks. [Raw guard checks](checks/matching.py) passed on 22 scoped connections. Compared omitted temperature against explicit null and confirmed different winners. Tested nested negative conditions, zero versus false, Unicode, missing values, wildcard cardinality, excess expansion, case handling, rejected selectors, capture isolation and priority edits. Unsafe reloads kept the prior revision. `bash checks/sdk.sh MODULE_DIRECTORY` passed the three pinned SDK regressions over 89 scoped connections. Chromium and D04 passed. Traces showed zero outside attempts and no provider spending.

**Limits** — Deliberate JSONPath subset, case options for text only, hints are not permissions. Inspectors omit captured data.

**Recovery** — Remove the unsafe predicate or revert to the last reviewed scenario under a new revision.

<a id="run-m15"></a>

## RUN-M15 · 2026-12-29 · Render typed templates with bounded reusable snippets

**Accepted** — Added the [v1 evaluator](docs/templates.md), declared parameters, immutable fixture data, scoped iteration, schema samples, deterministic IDs, multilingual text, local preview and opt-out.

Linux x86_64. `bash checks/offline.sh` passed 28 minimal and 29 full Rust tests, lint, CLI, dependency and prior protocol suites. The [template loopback checks](checks/templates.py) passed on 13 scoped connections. Covered typed numeric values and null, literal braces, captured template-like text, escaped quotes, emoji, Markdown, code, missing bindings, deterministic output, 1,024-item lists, blocked credentials and disabling templates. Negative tests rejected cyclic snippets, shadowing, unknown operations, external references, step and memory overrun. The three SDKs passed cumulative checks via `bash checks/sdk.sh MODULE_DIRECTORY` on 89 scoped connections. Chromium and D04 passed. No outside attempts recorded by service or SDK traces, no real provider spend.

**Limits** — Small template expressions with a 64 KiB final limit. Preview intentionally returns rendered data. Large streamed generation has a separate gate.

**Recovery** — Disable templates in a reviewed revision, retain static responses and revert to a known literal fixture.

<a id="run-m15a"></a>

## RUN-M15A · 2026-12-29 · Stream large generated replies with resumable bounded loops

**Accepted** — Added [generator controls](docs/generators.md), local CLI checkpoints and artifact mode, live cancellation and inspector progress. Four [small recipes](examples/loops.yaml) cover zipped CSV, typed JSON, Markdown and nested code loops.

Linux x86_64, release build. `bash checks/offline.sh`, `bash checks/sdk.sh MODULE_DIRECTORY` and `bash checks/studio.sh` passed 33 minimal and 34 full Rust tests, short L variants, existing raw and SDK checks, lint, D04 and Chromium including the new output digest display. All four small recipe measurements passed. `bash checks/large.sh` passed the full L01–L04 sequence untraced and under independent syscall tracing with 103 scoped connections, zero outside attempts and zero provider spending. No generated payload was committed.

| Untraced run, decoded payload | Seconds | Sampled RSS KiB | Linux VmHWM KiB | RSS at completion KiB |
| --- | ---: | ---: | ---: | ---: |
| Fresh Chat SSE, 1 GiB numbered ledger | 3.568 | 4840 | 4840 | 4840 |
| Same-instance ladder, Chat SSE 1 MiB | 0.009 | 5328 | 5448 | 5448 |
| Chat SSE 64 MiB | 0.293 | 5292 | 5476 | 5476 |
| Chat SSE 1 GiB | 3.617 | 5308 | 5504 | 5504 |
| NDJSON 1 GiB varied, 64 KiB chunks | 5.438 | 5580 | 5532 | 5528 |
| NDJSON 1 GiB varied, 16 KiB chunks | 5.552 | 5336 | 5556 | 5556 |

RSS samples and VmHWM are distinct Linux counters. Their maximum was 5,580 KiB versus the 65,536 KiB gate. Settled growth was under 8 MiB and high-water growth under 16 MiB. After cooldown the server returned to 12 descriptors. Timings describe this host and client only. Two preliminary high-variation attempts timed out with the original smaller send buffer, including a 300 s retry. Switched the counting reader to incremental block reads and increased the bounded write buffer. The full runs above passed without reducing target sizes. Repeated the stalled consumer test.

- L01 checked 0, 1, 4,095, 4,096, 4,097, 1 MiB and 64 MiB bytes, combining characters, pressure and artifact cleanup. The Chat, Messages and Gemini plain JSON and Unicode streams used a 448-byte sample, including the beta array. CLI chunk replay preserved bytes, a changed cursor failed and an existing artifact survived. Exact whitespace counting is independent of the estimated model boundary.
- L02 incrementally parsed 100,000 JSON objects at two chunk sizes, SHA-256 `7fa1dd0df2ad5797b5709ce35064f465f277894526751401ffd018daacfd096e`. Verified 10,000 headings, 80,000 rows, 10,000 markers and 280,000 loop steps. Field report digest `94d1e68567319004a2679fb000796bc4e8838afd361c5a54717df5650e000b19`.
- L03 verified 1,073,741,824 bytes by CLI and Chat SSE against the original [planning digest](#plan-001). Both varied NDJSON sizes yielded `898a2a6eb7aeb0436e9eba746253f68da4cd1aa0421e59ddf754946bb7347d8b`.
- L04 checked first, middle, final, paused and stalled termination with an independent observer disconnect, no abandoned output and an active-job limit. Longest measured wait for the empty active registry was 0.001 s untraced and 0.002 s traced against 3 s.

**Limits** — 1 GiB evidence applies only to CLI counting, Chat SSE and local NDJSON. Native streamed Responses and Interactions and arbitrary vendor tokenizers are outside the large path. No throughput guarantee for another machine.

**Recovery** — Stop the active generator or abort the client. Use verified CLI prefix regeneration or discard an incomplete response. A force-killed process may leave an artifact requiring inspection.

<a id="run-m16"></a>

## RUN-M16 · 2026-12-29 · Pin conversation state and recover interrupted reservations

**Accepted** — Added [stateful sessions](docs/sessions.md), guarded transitions, scoped runs and actors, waits, protected checkpoint forks, optimistic updates, optional private SQLite recovery and the [lost confirmation](examples/lost-confirmation.yaml) example.

Linux x86_64, system SQLite 3.53.4. `bash checks/offline.sh` passed 33 minimal and 34 full Rust tests and the prior checks. The [session observer](checks/sessions.py) used 86 scoped connections. It confirmed isolation by actor and test key, pinned revisions across reload, operation deduplication, version refusal, a concurrent reservation conflict, reference inheritance and stale-reference refusal, expired run removal, reset isolation and fork independence. Verified one approved dictionary edit after an interrupted confirmation and zero declined writes. Terminated a second process with a pending reservation, reattached only on owner request, refused indeterminate replay and continued from settled state. Verified private file handling, v1 backup, transactional migration, exclusive writer, synthetic marker absence and newer schema refusal. SDK and browser checks passed via `bash checks/sdk.sh MODULE_DIRECTORY` and `bash checks/studio.sh`. Full `bash checks/large.sh` passed untraced and traced L01–L04 including both 1 GiB patterns, 6,376 KiB largest untraced RSS sample in the ladder, 12 settled descriptors, 103 scoped connections and zero outside attempts. No live provider access or spend.

**Limits** — The observation is a synthetic data test. Delivery is local producer completion. The trusted owner verifies actual effects. Recovery retains state metadata only and cannot recreate volatile grants or live connections.

**Recovery** — Stop the service and use a compatible private backup copy. Inspect detached sessions and reconcile indeterminate outcomes before a fresh run.

<a id="run-m17"></a>

## RUN-M17 · 2026-12-29 · Add repeatable weighted outcomes, latency and regional faults

**Accepted** — Added [weighted replies](docs/probability.md), finite and shuffled sequences, force and tape controls, versioned draws scoped by actor, attempt, event, operation, session or region and inspector details.

Linux x86_64. `bash checks/offline.sh` passed 37 minimal and 38 full Rust cases and the cumulative CLI, API, trace and D04 gates. With seed 42 the indexed-v1 [choice tests](crates/core/tests/choice.rs) matched a 16-draw vector, 7,053 answers, 1,989 throttles, 958 refusals and zero disabled outcomes over 10,000 draws, within ±150 for nonzero weights, unchanged under independent jitter. Invalid weights, overflow, zero total, malformed library calls, tape exhaustion and mode boundaries passed. The [independent reader](checks/probability.py) checked 111 scoped connections including reversed actor arrivals, forced refusal, disconnected stream, load, retry and 24 shared regional windows. Ran the documented curl example in isolation and saw 429 with Retry-After 2 then 200. `bash checks/sdk.sh MODULE_DIRECTORY` passed 89 connections. `bash checks/studio.sh` passed on Chromium 156.0.8078.4. `bash checks/large.sh` passed L01–L04 including the 1 GiB chat and direct reader checks, largest untraced sample 6,408 KiB, 12 settled descriptors and 103 audited connections. No outside attempts or live spend.

**Limits** — Replaying a label tape fixes the branch only. Use fixed timing and explicit time hints for independent timing comparisons. Regional choices share one draw by design.

**Recovery** — Remove any force header or tape and start a fresh run. Use the recorded seed, scope, algorithm and pinned definition for comparison.

<a id="run-m18"></a>

## RUN-M18 · 2026-12-29 · Control virtual time and replay causal decision archives

**Accepted** — Added a [virtual scheduler and live clock](docs/timeline.md), a [two-agent race](examples/timeline.json), private versioned archives, strict and semantic comparison, checkpoint forks and committed byte playback without effect callbacks.

Linux x86_64. `bash checks/offline.sh` passed 40 minimal and 41 full Rust tests, D04 and the cumulative local protocol checks. The [timeline reader](checks/timeline.py) used 60 scoped connections. It controlled simultaneous JSON latency, separate stream headers and text, owner command deduplication and stale commands. It recorded actual synthetic draw metadata and replayed an interrupted confirmation twice after server shutdown. One dictionary edit occurred. The application bytes matched, unsent bytes stayed out, and missing artifacts, an altered input, changed profile, broken ID reference, unsupported revision, truncated file and a real 512-byte file limit were detected. The [core tests](crates/core/tests/timeline.rs) exercised paused step and advance, deadline and expiry ties, barrier failure, cycles, loss, budget and checkpoint conflicts. Repeated `python3 -B checks/timeline.py target/release/antigem-mock` after adding a seeded independent oracle. Matched 80 schedules of 42 events at seed 2613 and recorded 59 scoped connections. `bash checks/sdk.sh MODULE_DIRECTORY` and `bash checks/studio.sh` passed with 89 SDK connections and Chromium 156.0.8078.4. `bash checks/large.sh` passed both L01–L04 runs, largest untraced sample 6,564 KiB, 12 settled descriptors, 103 audited connections. All network checks found zero outside attempts. No live spend.

**Limits** — Only reviewed synthetic material is replayable. The server uses a shared provider clock. Live step releases the next due timestamp. The pure scheduler steps one event. Socket timing and client observations remain independent.

**Recovery** — Resume the provider clock or restart the instance. Keep an unmodified sealed archive, reject incomplete or incompatible logs and fork a validated prefix to a new private file.

<a id="run-m18a"></a>

## RUN-M18A · 2026-12-29 · Drive long chats with isolated history, probes and durable checkpoints

**Accepted** — Added a [Rust protocol driver](docs/conversations.md), five history policies, role and choice scripts, fact probes, private transcript pages, recoverable streamed prefixes and synthetic tool receipts. Includes [ten thousand turns](examples/long-run.yaml), [correction and deletion](examples/memory.yaml) and [a tool journey](examples/tool-driver.json).

Linux x86_64, SQLite and Rust versions as in M16. `bash checks/offline.sh --clean` rebuilt from a fresh target. Passed 44 minimal and 45 full Rust cases, including [periodic facts](crates/core/tests/conversation.rs), CLI validation, D04, all raw protocol checks through M18 and short L05–L07. Audited the locked dependency inventory after enabling the Hyper client feature. Both new transitive packages use MIT. `cargo build --offline --locked --release --all-features` produced the binary used by `bash checks/sdk.sh MODULE_DIRECTORY` and `bash checks/studio.sh`, both passed with 89 SDK connections and Chromium 156.0.8078.4. Full `bash checks/large.sh` L01–L04 passed, including 1 GiB streams, 7,064 KiB largest untraced sample, 12 settled descriptors and 103 audited connections.

The [L05–L07 checks](checks/conversations.py) ran via `bash checks/conversations.sh` using the seed-137 field report (SHA-256 of the YAML file `6f07698ce0906c518a3f0c2920bcacfce33c4b195711c212288123861ec88bbd`). The final untraced pass completed 10,000 exchanges in 9.620 seconds, 406,750 simulated milliseconds, 32,324,853 logical output bytes, 11,100 KiB sampled process high-water mark, 15 descriptors and an 8,249,344-byte SQLite main file. The predeclared test limits were 180 seconds, under 80 MiB of memory, 32 descriptors and under 64 MiB of storage. The independent reader walked every receipt in pages and verified 9,990 short replies, ten reports, 100,000 headers, 800,000 rows, 100,000 markers, the 63-message peak and every timestamp. Verified a fork from 9,800, context limit ±1 and exact, dual accounts, updates and deletion, canned recall without inclusion, compaction, stale summaries, incorrect revisions, missing and damaged checkpoints, reference restart, cancellation, operator drain, repeated tool calls, and process termination after reservation, mid-stream and after a synthetic effect. The observer recorded one committed tool. The traced pass and the fork reproduced `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. The full audit counted 11,199 scoped connections across all cases. `python3 -B checks/rotation.py target/release/antigem-mock` in isolated loopback rotated 16 of 16,400 receipts across four accounts, then reproduced the final digest from turn 16,350. Its independent trace counted 16,450 connections. No outside attempts or live spend.

**Limits** — These are direct protocol-client observations against an ephemeral local Chat or Responses listener. The driver uses synthetic tool results, no real project writes, a bounded text prefix and an estimated context unit. Its clock advances through configured waits. No live provider, third-party app or sustained L08 claim.

**Recovery** — Drain with Ctrl+C. Inspect the last durable turn using `transcript`, preserve the journal and use a retained checkpoint in a new fork. Resolve unknown delivery explicitly. Reuse a pending synthetic tool receipt only after matching its fingerprint.

<a id="run-m19"></a>

## RUN-M19 · 2026-12-29 · Inject scoped failures, retry windows and lost acknowledgments

**Accepted** — Added an [owner-controlled fault catalog](docs/faults.md), [example campaign](examples/faults.yaml), scoped deterministic triggers, stream errors and stalled tools, a fenced acknowledgment register and separate one-shot harness peers. See the [transport decision](DECISIONS.md).

Linux x86_64. `bash checks/offline.sh` passed 46 minimal and 47 full Rust cases, D04 and cumulative local checks. `python3 -B checks/faults.py target/release/antigem-mock` in isolated loopback initially passed 155 connections and passed 559 after adding the scoped trigger, startup refusal, rotation and redaction cases. An early check found the wrong Gemini 503 status and the shared mapping was corrected. The [negative controls](checks/faults.py) covered missing capabilities, stale policies, ineligible campaigns, raw TCP reset, incomplete length, invalid UTF-8, a fixed DNS name error, TLS alert, delayed headers versus body, canceled partial tool calls and four native stream errors after HTTP success. An operation raced during reservation, lost its acknowledgment and rejected the duplicate and different input without advancing a second time. A second account remained independent. Clearing the campaign restored the underlying response.

`bash checks/sdk.sh MODULE_DIRECTORY` exercised 119 scoped connections, including the pinned OpenAI Python client's two throttles and successful retry, retry delay, exhausted budget, no retry after refusal and explicit no-retry hint, plus the Anthropic overload ID. `bash checks/studio.sh` passed on Chromium 156.0.8078.4. `bash checks/large.sh` passed L01–L04 with 103 scoped connections, including slow readers, cancellation and both 1 GiB delivery paths. `bash checks/conversations.sh` passed L05–L07, 10,000 turns in 9.666 seconds untraced and identical M18A digest on both passes. The audit counted 11,198 connections. No outside network attempts or actual spend.

**Limits** — The acknowledgment register is process-local and covers plain Chat. The harness simulates one fixed local peer at a time. DNS uses a direct test question and TLS uses a fixed alert. No host-wide network disruption, client-side packet timing guarantee or real effects.

**Recovery** — Clear the owner policy against its current revision. Retain and inspect outstanding operation receipts. Reapply a previously reviewed policy with a fresh version or end the isolated instance.

<a id="run-m20"></a>

## RUN-M20 · 2026-12-29 · Enforce scoped quotas and reconcile virtual account charges

**Accepted** — Added [virtual budgets, prompt cache and recovery](docs/accounts.md), [mock OAuth](docs/oauth.md), key scopes, issuance and expiry controls, job holds and [an account fixture](examples/account.json). The [design register](DECISIONS.md) distinguishes billing from provider usage.

Linux x86_64. `bash checks/offline.sh` passed 49 minimal and 50 full Rust tests, the dependency and bundle reviews, prior CLI and HTTP coverage, and the new [account checks](checks/accounts.py) over 252 scoped connections. The [integer ledger tests](crates/core/tests/billing.rs) exercised exact limits, rejected price gaps and checked atomic group reservations across refill and window changes. Two callers raced for four remaining credits. One was admitted. A one-byte change missed the cache and another key on the same wallet also missed. Invalidation, independent reset, failure, cancellation, retry, child, job and lost-ack charges were observed separately. The owner example ran unchanged and verified 71 held, 51 charged and 20 released on creation, then 47, 27 and 20 on a hit. Both OAuth flows, approval, denial, slow polling, refresh rotation, reuse rejection, live expiry and revocation while paused passed. A forced process stop left a fenced reservation, followed by explicit reattachment and reconciliation. The store refused a competing writer and a newer version. `bash checks/sdk.sh MODULE_DIRECTORY` passed with 119 scoped connections. `bash checks/studio.sh` passed on Chromium 156.0.8078.4. `bash checks/large.sh` repeated L01–L04 including both 1 GiB delivery paths, 7,600 KiB largest untraced sample, 12 settled descriptors and 103 scoped connections. `bash checks/conversations.sh` repeated L05–L07 with identical M18A digest, 8.821 seconds untraced for 10,000 turns, and 11,200 scoped connections across the audit. Zero outside attempts and zero real spend.

**Limits** — These profiles are local synthetic exchanges. Ledger usage uses integer fixtures or a versioned body-byte estimate. Real tokenizers, payments and external identity providers are outside this test. Prefix entries and credentials expire with the process.

**Recovery** — Inspect pending reservations and reconcile against independent receipts before reattaching a key. Restore a private backup if the store is damaged. Invalidate a prefix or reset an individual wallet after settling its holds.

<a id="run-m21"></a>

## RUN-M21 · 2026-12-29 · Build the SolidJS studio with resumable request inspection

**Accepted** — Expanded the [dashboard](docs/dashboard.md) with typed management access, an expiring viewer role, virtualized traffic, request details, timing, state transitions, synthetic text opt-in, safe export, run controls, account and project views and a finite-run observer. Recorded the loopback-origin [decision](DECISIONS.md).

Linux x86_64, Rust 1.97.0. `bash checks/offline.sh` passed 49 minimal and 51 full Rust tests and prior client checks. The [independent feed reader](checks/live.py) exercised 212 scoped connections including observer limits, expired permissions, rejected model keys, gap recovery, metadata-only inputs, shape and role comparison, and a lost-confirmation transition. `bash checks/sdk.sh MODULE_DIRECTORY` passed 119 connections. The SDK campaign also checks the six separately recorded early errors and two normal decisions.

The D04 gate built the 81,543-byte local bundle with strict TypeScript and audited the pnpm graph and emitted code. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` exercised the [owner and viewer](studio/test.mjs), cursor replay after an aborted connection, 95 arrivals while paused, untrusted markup, safe downloads, keyboard navigation, dark mode, narrow width and reduced motion. The [layout check](studio/layout.mjs) covered 12 views at 13 widths from 320 through 1,680 pixels. A finite driver originally looked disconnected at the end. A terminal feed update now displays its final virtual clock and stop reason. The [observed workload](studio/observe.mjs) verified a 1 GiB digest, browser cancellation, all 10,000 turns and their final digest with at most 16 mounted rows in the test viewport. An earlier heavy audit process terminated before completion. A subsequent session regression exposed stale expired rows between housekeeping ticks. Listing and state lookup now expire synchronously. The deterministic regression and three isolated repetitions of `python3 -B checks/sessions.py target/release/antigem-mock` passed with 258 connections. The feed also passed 212 connections on a default-feature headless build. The complete rerun of `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 with 103 and 11,200 audited connections and an unchanged 10,000-turn digest. No outside network attempts, foreign page requests or live spend.

**Limits** — The dashboard runs on the control listener. Browser evidence is limited to the named Chromium build. Ordinary inspection retains redacted structures and 64 summaries. Selected synthetic text requires owner consent and client marking. A viewer has no mutation authority.

**Recovery** — Use the compact inspector, lock the tab or revoke a viewer. Use the control snapshot and headless CLI if browser assets are unavailable. Restart the finite driver with a fresh viewer-file path if its initial observer wait expires.

<a id="run-m22"></a>

## RUN-M22 · 2026-12-29 · Edit provider profiles, models and scoped test accounts

**Accepted** — Added [profile editors](docs/profiles.md) in SolidJS and TypeScript, native and compatible SDK connection examples, catalog reviews, three-way conflict handling, identity previews, transactional key rotation, wallet policy updates and label-specific failure controls.

Linux x86_64. `bash checks/offline.sh` ran the locked Rust builds, D04 and all prior protocol checks. The [identity observer](checks/profiles.py) used 50 scoped connections and verified preview without traffic or billing, hidden and pinned models, stale revisions, account-preserving rotation and actual stream completion through disable and rollback. A first editor test saw 429 instead of 503 when a slow ledger reload overtook an unsaved request limit. A 400 ms intercepted refresh reproduced the failure. The form now stays unavailable through the complete write and reload. The [browser regression](studio/profiles.mjs) passed three consecutive focused reruns, including an explicit check of the saved quota, two simultaneous tabs, a custom model used over HTTP, a rejected negative price, a one-request cap, retained charges, the injected 503 and successful restoration. The final combined pass had 49 minimal and 51 full Rust cases. `bash checks/sdk.sh MODULE_DIRECTORY` verified the Python profiles across both Responses paths, both Messages routes at two versions and both Gemini versions, 127 scoped connections total. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed on Chromium 156.0.8078.4 with D04 assets of 118,851 bytes, responsive layout, two-editor conflict, revoked credential and L03–L05 browser observations. `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 with 103 and 11,200 scoped connections and an unchanged full-run digest. No outside attempts or live spend.

**Limits** — The SDK selector configures local client examples. Save a catalog snapshot to retain it after server restart. Identity previews exercise model visibility and a single-message rule selection. Separate real HTTP and SDK calls cover actual traffic. A key rotation invalidates active authorization. Catalog changes preserve active plans.

**Recovery** — Review both sides of a stale draft, keep selected changes or reload the active catalog. Confirm rollback to restore the preceding snapshot. Reissue a missing secret with a new ID.

<a id="run-m23"></a>

## RUN-M23 · 2026-12-30 · Compose, claim, step and replay live provider replies

**Accepted** — Added a [manual studio](docs/manual.md) with automatic, manual and hybrid routing, versioned operator claims, rotating action tokens, native previews, schema-checked tool calls, synthetic thinking, editable unsent text, explicit faults and opt-in exports. The [example client](examples/client.py) supports longer operator waits.

Linux x86_64. The [queue exercise](checks/manual.py) verified two operators racing, reused and expired capabilities, hold, release, decline, explicit timeout, hybrid misses, claim abandonment, caller disconnection, malformed arguments, premature tool results, native thinking, delayed stored response visibility, last-event interruption and replay. It matched the edited application bytes exactly. The full test after adding a 16-client capacity probe and stale-suggestion refusal audited 312 scoped connections. The first cumulative pass stopped when an older stalled-tool test raced a host-time delay. Eight focused attempts passed, then the check isolated the provider wait with a paused virtual clock while preserving the real client timeout and rejection assertion. All eight repeats with the explicit clock stopped after four records. `bash checks/offline.sh` passed 49 minimal and 51 full Rust tests, D04 (138,026 bytes) and cumulative protocol checks. `bash checks/sdk.sh MODULE_DIRECTORY` passed 169 loopback connections including manual streamed text, function arguments, a thinking block and Gemini content. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed Chromium 156.0.8078.4, two tabs including a reload and reclaim, role changes, a live unsent edit, saved timeline replay and L03–L05 observations. `bash checks/large.sh` passed with 103 scoped connections. The combined process was terminated during the conversation audit. A separate full `bash checks/conversations.sh` rerun passed both L05–L07 passes with the original digest and 11,200 scoped connections. No external connections or real spend.

**Limits** — Controls apply to one process. Explicit answers are independent of the automatic session graph. The client can still act on an approved proposal. Only supported queued text deltas are editable after delivery begins. A byte replay carries synthetic application records without re-executing tools.

**Recovery** — Release before delivery, explicitly interrupt an active stream or wait for the hard timeout. Return to automatic routing for subsequent requests. Reconcile uncertain client effects separately and discard reviewed recordings from the owner view.

<a id="run-m24"></a>

## RUN-M24 · 2026-12-30 · Build a visual rule editor with safe large-output previews

**Accepted** — Implemented [visual scenario authoring](docs/authoring.md), guarded paths and captures, template snippets, weighted alternatives, nested generation controls, three-region sampling, protected extensions, draft history, diff, JSON and YAML transfer, and a read-only browser fallback for unsafe integers. The [decision register](DECISIONS.md) records the lazy SolidJS module and per-module budget.

Linux x86_64. `bash checks/offline.sh` passed 51 minimal and 53 full Rust cases and the cumulative protocol tests. [Editor tests](checks/editor.py) checked the four design examples plus templates and probability, JSON and YAML fingerprint stability, snapshot preservation, selected and missing fields, a disabled zero-weight branch, duplicate rejection, dry-run isolation and actual synthetic lost-confirmation observer behavior. Reran `python3 -B checks/editor.py target/release/antigem-mock` including an exact CLI comparison and shadowed-rule warning, 60 controlled connections. The indexed 1 GiB recipe needed 3,072 sample bytes. The variable report scan matched the existing full digest. The browser initially revealed a squeezed preset picker on narrow screens. Its responsive layout was corrected.

`bash checks/sdk.sh MODULE_DIRECTORY` passed 169 scoped requests. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed on Chromium 156.0.8078.4. [Browser assertions](studio/author.mjs) verified an on-demand module request, fixing a missed match, undo, redo, invalid source, navigation, rebase, real activation, zero probability and bounded previews. The D04 audit found 143,837 initial bytes and 181,392 total with one deferred module. `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 with 103 and 11,202 scoped network connections. The 10,000-turn semantic digest stayed unchanged. No outside attempts, external assets or provider spend.

**Limits** — YAML comments are outside the round-trip contract. Advanced actions stay editable in source. Direct indexing covers independent fixed-width lines. Other generators may need a bounded worker scan. Sampled success alone cannot establish full delivery.

**Recovery** — Discard invalid source, use undo or reopen the saved revision. Resolve concurrent edits against the active server document before review. Preserve a local export before locking or reloading.

<a id="run-m25"></a>

## RUN-M25 · 2026-12-30 · Edit and replay typed workflow graphs with checkpoints and joins

**Accepted** — Added the [workflow canvas and outline](docs/workflows.md), a socket-free graph engine, typed ports, reusable flows, fixture events, priority-independent layout, conditional saves, breakpoints, undo, forks, comparison, port coverage and [two-actor](examples/join.graph.json) and [repair](examples/repair.graph.json) examples. See the [graph decision](DECISIONS.md).

Linux x86_64. `bash checks/offline.sh` passed 55 minimal and 57 full Rust cases plus previous HTTP checks. The [core tests](crates/core/tests/graph.rs) covered merged variables, deadlines, rebasing and diverged prefixes, link remapping, recursion, unbounded cycles, invalid types, overlap, dead ends and exhausted budgets. `python3 -B checks/graph.py target/release/antigem-mock` used 36 audited connections and 67 on the expanded rerun with 30 timing combinations and explicit denial. CLI and API agreed on the 37 ms join and 41 ms bounded repair, including step-by-step checkpoint recovery, manual denial paths, fixture order, timeout ties, invalid and stale updates and layout-independent comparison. `bash checks/sdk.sh MODULE_DIRECTORY` passed 169 scoped connections. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed Chromium 156.0.8078.4 with 14 screens at 13 widths. [Workflow checks](studio/workflow.mjs) covered mouse and keyboard movement, focus, unchanged digests, single step, alternate endings, conflicting tabs, broken links, timeout, restore, group duplication, JSON import and authoring a fresh three-node wait flow. D04 passed with 147,276 initial and 218,438 total local bytes. The L03–L05 browser run and `bash checks/large.sh` plus `bash checks/conversations.sh` passed L01–L07 with 103 and 11,200 scoped connections, original 10,000-turn digest and no outside attempts or spend.

**Limits** — This phase evaluates synthetic tool and operator events. Concurrent fixture lanes have deterministic virtual timestamps. The graph does not launch subagents or authorize real filesystem changes. A separate coordinator and actual observation belong to later phases.

**Recovery** — Use the outline to repair dangling links or undo the change. The server keeps the prior active graph on failure. Reimport an exported graph and restore a verified checkpoint. A changed prefix cannot be resumed.

<a id="run-m26"></a>

## RUN-M26 · 2026-12-30 · Design, damage and verify native streaming timelines

**Accepted** — Implemented the [stream timeline editor](docs/stream-editor.md), native event rendering, bounded lanes with keyboard and drag controls, explicit fault mode, bookmarks, prefix locks, a loopback comparison, socket write sampling and replayable application bytes.

Linux x86_64. `bash checks/offline.sh` ran 58 minimal and 60 full Rust tests and all previous raw checks. The [independent timeline client](checks/streams.py) used 58 scoped connections and compared byte counts, SHA-256, exported CLI playback, actual body bytes and measured HTTP writes. It covered Chat, Responses, Messages and Gemini, tied times, usage after stop, heartbeat, grouping, a cut inside UTF-8, partial tool arguments, swap, duplicate, drop, a deliberate disconnect, stale publication, valid restoration and unsupported JSON byte editing. [Core cases](crates/core/tests/streams.rs) also preserved an invalid UTF-8 prefix through a sealed archive. A narrow browser test exposed a stale event selection when replacing a long stream with one body. Project and playhead now change together. `bash checks/sdk.sh MODULE_DIRECTORY` passed 169 connections. `OBSERVE=1 CHROMIUM=LOCAL_EXECUTABLE bash checks/studio.sh` passed Chromium 156.0.8078.4, 15 screens at 13 widths and L03–L05 observer checks. The [timeline suite](studio/timeline.mjs) covered keyboard and drag changes, marker search, delivered-prefix locks, confirmed schedule activation, transfer cancellation, unsupported byte controls, a 48-event display window and offline replay. D04 accounted for 150,767 initial and 242,704 total bytes. `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 with 103 and 11,200 scoped connections. Zero external attempts or spend.

**Limits** — The HTTP fixture returns to its current owner socket. Socket write timestamps include HTTP transfer overhead. They cannot prove client consumption or packet timing. The preview restricts edits to supported transports and bounded event counts.

**Recovery** — Reset the playhead, restore the validated project and review its schedule before publishing to a rule. Keep the original project and a byte timeline for comparisons.

<a id="run-m27"></a>

## RUN-M27 · 2026-12-30 · Record, review and replay portable synthetic conversations

**Accepted** — Added [replay packs](docs/packs.md), bounded opt-in capture, filtered recording import with v0 migration, versioned manifests, required human review, CLI and Studio comparison, rule extraction, offline playback, branches, failure reduction and rejection metadata. Published [a synthetic sample](examples/conversation.pack.json) with its source and completed milestone 4.

Linux x86_64. `bash checks/offline.sh` passed 63 minimal and 65 full Rust tests, locked builds, static checks, inventory, denial controls, CLI and cumulative raw cases. `bash checks/sdk.sh <pinned-module-directory>` passed the pinned Python matrix (170 scoped connections). `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed Chromium, keyboard and multi-owner checks, 16 screens at 13 widths and observed L03–L05. D04 verified 151038 initial and 253979 total bytes. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass, peak 8920 KiB in the untraced pass. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass, digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Independent network audits saw 103 and 11199 scoped connections respectively, zero outside attempts.

[Pack checks](checks/packs.py) passed with 75 scoped connections. Verified rejection of traversal, links, executables, malformed and oversized inputs, false expectations, invalid checksums, stale versions, unauthorized capabilities, cross-role access and unresolved text. Missing artifacts and incompatible pins stayed inspection only. Observed stream interruption, stale capture disposal, filtered native inputs, concurrent operators, identical CLI download and unchanged active rules. An additional offline exercise at seed 2701 passed 64 mixed-provider conversations with text segments, Unicode and 429/502 cases.

The release executable (SHA-256 `ae58c04a7d85768b3c6406234d7b62fe2b26f4fa595a4bc0642c5bc59b596318`) passed `python3 -B checks/guest.py target/release/antigem-mock <local-linux-kernel>` in 29.00 s inside a separate IP namespace with a network syscall trace. The QEMU TCG guest booted a local x86_64 Linux kernel (`c593ddde107a98e63c55b28da0b291ac036654f90fe7727171c4ca491eeb9dd2`) with no NIC, host share or disk. The sample file `770d04c4c384f37ae44a87ad2784893da1548ce504b65047c38b8518b8fbe6a0` matched host inspection, rule bytes, re-sealing and both replay digests `9ca04763c02b260455c60f5b15350f716628ee3e46aaedbf214f7f2ab8eec552`, with zero IP attempts.

**Limits** — The second host was a separately booted virtual machine. Only the logical text profile is portable. Automated redaction remains heuristic, owner review is required and checksums cannot prove authorship.

**Recovery** — Purge capture and clear each review desk. Keep the original recording private, restore missing dependencies from trusted copies, review and reseal to a new filename. Never activate rejected data.

<a id="run-m28"></a>

## RUN-M28 · 2026-12-30 · Bind discovered tools to approvals and synthetic receipts

**Accepted** — Delivered the [tool registry](docs/toolbox.md), scoped discovery, pure handlers, hosted progress, owner approval and disablement, receipt reconciliation, a native Chat bridge, a SolidJS desk and [four sample client modes](examples/tool_client.py).

Linux x86_64. `bash checks/offline.sh` passed 68 minimal and 70 full Rust tests, locked builds, static checks, inventory, denial controls, CLI and cumulative raw cases. `bash checks/sdk.sh <pinned-module-directory>` passed the pinned Python matrix (169 scoped connections). `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed Chromium, keyboard and multi-owner checks, 17 screens at 13 widths and observed L03–L05. D04 verified 151383 initial and 264161 total bytes. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass, peak 9096 KiB in the untraced pass. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass, digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Independent network audits saw 103 and 11198 scoped connections respectively, zero outside attempts.

[Independent coordinator](checks/toolbox.py) used 176 scoped connections with release `914887a16e1dc83237278f830a16c30030cc4a7bee86fc93b3215ce10194f652` and [sample inventory](examples/toolbox.json) `7520755aecd29efdecc2aab4c6e8de82694c6bac68b30033311e438156c95612`. It rejected unoffered tools, bad schemas, expiry, duplicate or cross-scope IDs, partial argument delivery and swapped native receipt contents. Four concurrent invocations produced one result. A denied calendar task persisted through a 16-turn two-actor summary and checkpoint restore with no effect. A revoked delay never completed. Disabling the inventory handler left the lost result unknown until owner reconciliation. Tested two editors, exact argument review, safe download and stale drafts in [Chromium](studio/toolbox.mjs). The interruption fixture originally lacked note 9. Adding that invented lookup allowed the check to reach the actual cut in the stream. Additional isolated release checks approved both the calendar and unverified client demos (33 connections) and filled all 512 offers and 512 jobs (1,041 connections). Entry 513 was refused in each case. After 511 expirations the first result still deduplicated. Zero outside attempts.

**Limits** — All registry handlers are synthetic. Client-owned actions have no independent receipt. Jobs live only in the current service instance. Provider linkage here is verified over Chat Completions. Actor labels are scoped to a key, so separate credentials are essential for distinct trust boundaries.

**Recovery** — Disable a faulty handler and reconcile any outstanding ambiguous job. Correct and increment the tool and inventory revisions. Rediscover using the same authenticated identity before making new requests.

<a id="run-m29"></a>

## RUN-M29 · 2026-12-30 · Add revisioned virtual projects and verifiable staged diffs

**Accepted** — Delivered [virtual projects](docs/projects.md), a portable CLI script, key-and-run scoped storage, an owner editor, permissions and binary reads, atomic edits and recovery, snapshots, simulated Git and conditional command fixtures. Exported diffs reconstruct the working and staged trees from the reviewed source.

Linux x86_64. `bash checks/offline.sh` passed 74 minimal and 76 full Rust tests, locked builds, static checks, inventory, denial controls, CLI and cumulative raw cases. `bash checks/sdk.sh <pinned-module-directory>` passed the pinned Python matrix (169 scoped connections). `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed Chromium, keyboard and multi-owner checks, 18 screens at 13 widths and observed L03–L05. D04 verified 151700 initial and 278356 total bytes. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass, peak 9488 KiB in the untraced pass. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass, digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Independent network audits saw 103 and 11201 scoped connections respectively, zero outside attempts.

The first minimal build detected that the CLI used a server-only derive dependency. Moving the script contract into core fixed the feature boundary. The interrupted cumulative run was repeated from the beginning after restoring the 31 pinned SDK wheels and tracer. Verified the CLI script in the minimal release and full release `85c92c50c217bed2914dabca6d6ad405a3b1595c4816213beeb5b4a3f80ea2da`. [Fixture](examples/project.json) SHA-256 `87731a79dc22ab52c58546aae787c1b7a146bd20887802a5675c612873c131fe` and [steps](examples/project-steps.json) SHA-256 `2e064a43e2a8a23f07e371b2a7389253207c1da6de3d7f68dee39acd2c0d9915` yielded diff checksum `7bb55eb98989719a6badda44c0847af2c8faa3f91ac089014a2dade870191340` from CLI, browser and owner API. [Client checks](checks/projects.py) passed over 71 scoped connections including two tenants with matching paths, interrupted delivery, deduplicated retry, one successful concurrent writer, permission changes, partial pages, simulated checks, rollback and discard. The separate `%file` syscall observer detected its control and no host accesses to the distinct virtual marker. [Studio tests](studio/projects.mjs) retained conflicting drafts and verified a CLI-importable download. An additional exercise at seed 2904 repeated 40 Unicode additions and three out-of-order snapshot restores with byte-identical reports and 20 expected paths, zero IP attempts.

**Limits** — All work occurs on in-memory data. Named test output and Git status are simulated. Logical stamps count edits. Exported diffs may contain synthetic text. Data vanishes at service shutdown and each client with its own tools needs separate isolation.

**Recovery** — Check operation receipts before retrying, resolve revision conflicts by re-reading the changed file, restore an owner snapshot or discard the run. Use a separate run name to restart and verify exported diffs against the original fixture.

<a id="run-m30"></a>

## RUN-M30 · 2026-12-30 · Confine reviewed real-file jobs to disposable Linux workspaces

**Accepted** — Added the opt-in [workspace CLI](docs/workspaces.md), isolated fixed client, bounded Linux worker, per-step grants, handle checks, atomic replacement, assertion and restore, journal-based restart reconciliation and a data-only Studio handoff. Kept real effects out of the HTTP server.

Linux x86_64. `bash checks/offline.sh` passed 74 minimal and 79 full Rust tests, locked builds, static checks, inventory, denial controls, CLI and cumulative raw cases. `bash checks/sdk.sh <pinned-module-directory>` passed the pinned Python matrix (169 scoped connections). `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed Chromium, keyboard and multi-owner checks, 18 screens at 13 widths and observed L03–L05. D04 verified 151700 initial and 279991 total bytes. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass, peak 9496 KiB in the untraced pass. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass, digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Independent network audits saw 103 and 11201 scoped connections respectively, zero outside attempts.

Target Linux 7.2.3-zen1-2-zen x86_64, Bubblewrap 0.12.0, strace 7.4, unprivileged user namespaces. Full executable SHA-256 `8cc4509b9891c407039abd422045efdbe49f54424301f044ba106b3058f70a53`. Separately ran `cargo build --offline --locked --release --no-default-features --features effects --target-dir <private-build>` and `bash checks/workspace.sh <private-build>/release/antigem-mock` on `4e6d029ace1de12f513917de38f7eb10e0f4dec97fffcbb8992180462291bd02`. [Sample job](examples/workspace.json) review digest `ae3decd8b5dcf46872e2b2fc301c5b5b3a7735ccb69bf0e4d4597314a86021fd`. Reviewed the three additional library notices and dependency pins. The first dry probe caught inverted syscall match handling and an unavailable null device. Corrected the allowlist and inherited the null descriptor opened by the launcher. Both final profiles passed the [external observer](checks/workspace.py). Independent procfs, file and syscall checks verified seven separate namespaces relative to the host, read-only runtime, 1 MiB tmpfs, unprivileged UID, no capabilities, seccomp on both leaf roles, zero IP attempts, locked intent ordering, real target swap and restore, no writes to the adjacent sentinel and no surviving descendants after launcher kill. Checked stale review, permission and inode changes, links, cancellation, expiry, revocation, full tmpfs, worker kills, lost acknowledgments, postimage-only recovery, unresolved conflicting postimage and a wrong byte assertion. An additional process replaced the approved file with identical bytes during the held-write case. The inode change was rejected at revision 1 with zero receipts. Minimal builds and the nested root-mapped test environment both refused execution. Chromium exported an edit and CLI preview confirmed the exact before, check and restore texts with zero effects.

**Limits** — Evidence is specific to this host, the closed client and helpers, root-owned system runtime and ephemeral real files on tmpfs. No arbitrary executable, user repository or network is mounted. The journal survives a worker restart within the sandbox only. A complete teardown destroys the journal.

**Recovery** — Stop the disposable run. Reconcile any retained receipt inside the surviving supervisor. Treat an ambiguous or missing final report as unverified. Use virtual files on unsupported targets and repeat scope and isolation checks before any future real-file job.

<a id="run-m31"></a>

## RUN-M31 · 2026-12-30 · Serve versioned MCP tools, resources and prompts over stdio and HTTP

**Accepted** — Added a [revision-specific MCP peer and method ledger](docs/mcp.md), configuration and activity view, scoped inventory, virtual resources, template and schema invalidation, subscription events, bounded client input, cancellation and failure injection. HTTP starts disabled.

Linux x86_64. `bash checks/offline.sh` passed 74 minimal and 82 full Rust tests, locked builds, static checks, inventory, denial controls, CLI and cumulative raw cases. `bash checks/sdk.sh <pinned-module-directory>` passed the pinned Python matrix (169 scoped connections). `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed Chromium, keyboard and multi-owner checks, 19 screens at 13 widths and observed L03–L05. D04 verified 151984 initial and 287511 total bytes. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass, peak 9752 KiB in the untraced pass. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass, digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Independent network audits saw 103 and 11199 scoped connections respectively, zero outside attempts.

Full release SHA-256 `e5985557bcee30a48ab22ddbf0a208e8474199544849dec00e79033f008c78ca`, [example policy](examples/mcp.json) `30efdf3208e2a61b30ad0f0ddb0a38eb3745a3f619c629cc3e7f669b4380baec`, [test-only pnpm lock](checks/mcp-client/pnpm-lock.yaml) `65edc4b881f8275f18f1e4850787e4d8f40a27fc2e608ab509c9c6d098dc192d`. [Raw wire tests](checks/mcp.py) passed for 2026-07-28 and 2025-11-25 with 113 scoped connections, including invalid revision and headers, duplicate IDs, stale cursors, two actors, a busy approval during schema change, cancellation by disconnect, notification loss, resubscription, torn SSE, prompt updates, changed grants, one-use bounded inputs and unaffected Chat after disablement. The [independent TypeScript SDK](checks/mcp-client/test.mjs) 2.6.0 passed all four revision/transport pairs with 38 scoped connections. The client required explicit modern negotiation and additionally posted a subscription cancellation on HTTP. Verified automatic pagination across five resources and support for the additional cancellation. [Chromium](studio/mcp.mjs) covered simultaneous owners, conflicting policies, client-input acknowledgment, sensitive-marker exclusion, partial delivery and separate revision switches. A supplemental exercise launched 12 independent stdio configurations in groups of four with local sampling and elicitation stubs, zero IP attempts. Reviewed 14 test-only packages separately from the 84 locked Rust dependencies. Repeated the Linux workspace check including all 13 fault outcomes. The first cumulative browser pass timed out on the M23 decline action. A controlled second-tab delay reproduced a stale version 1 claim (HTTP 409) and a valid post-release version 3 claim. Strengthened [the regression test](studio/manual.mjs) to observe the claim transition and assert the successful reclaim version before declining. The targeted browser case and repeated full gate passed without changing server lease behavior or test deadlines.

**Limits** — Scoped protocol subset only. No general MCP certification, external inference, arbitrary host resource access, task extension or URL elicitation. Stdio fixtures are static. Sampling and form elicitation require explicit opt-in and an isolated stub. The HTTP policy reset closes MCP sessions.

**Recovery** — Disable the affected revision, check pending tool receipts and reconnect with a fresh supported negotiation. Re-list resources and tools after a gap. Never automatically repeat an unverified write.

<a id="run-m32-local"></a>

## RUN-M32-LOCAL · 2026-12-30 · Repair team development checks

**Superseded by [RUN-M32](#run-m32)** — M32.1–M32.3 implemented over [RUN-M31](#run-m31), Git base `06f11b3`. M32.T and M32.E await the pinned Linux gate. The [fixture](docs/team.md) uses a closed five-actor graph, two deterministic schedules, no random choices and a virtual project. The 15 changed non-Markdown inputs have SHA-256 `a5ea98620f8c28dd15e895a29d079676af220719faaddb73e778ea3da6d8f012` over the sorted concatenation of each relative path in UTF-8, NUL and its raw SHA-256 digest. [Rules](examples/team.yaml) SHA-256 `372e7a60648cb8810a5e85e2b9b0b646922873f584c212ff1605d1a6212350c8`.

**Supplemental environment** — Darwin 22.6.0 x86_64, Rust 1.96.0, Python 3.15.2, Node 24.22.1, pnpm 12.15.0, Chrome 159.0.8154.113 and Playwright Core 1.66.1. Temporary ignored build manifests linked the project sources and tests to cached dependencies, using regex-lite 0.1.8, omitting Linux seccompiler and substituting an empty-query-only adapter for the unavailable form_urlencoded crate. No nonempty URL form handling was qualified. The local Studio copy used SolidJS 1.9.20, TypeScript 7.0.2, Vite 8.4.0 and vite-plugin-solid 2.11.17. Project manifests and lockfiles unchanged. These substitutions cannot establish a locked build. The loopback and browser probes used fresh temporary homes, numeric local listeners and a macOS outbound sandbox. An initial sandbox profile failed the denial control. The revised profile allowed loopback and returned EPERM for the documentation address. Some launches also denied loopback and were retried. No independent Linux syscall trace or spend audit was available. No real provider or host tool was configured.

**Local results** — In the temporary build, `cargo test --offline --workspace --no-default-features` passed 77 tests and `cargo test --offline --workspace --features studio` passed 84. The focused [Rust tests](crates/core/src/team.rs) exercised 23 restart positions per order, three capacity boundaries, expiry and sibling retry. [Storage tests](crates/cli/src/server/team/storage.rs) forced a full database and verified the prior receipt plus journal headroom. `python3 -B checks/team.py <probe>` and `python3 -B checks/projects.py <probe>` passed. The coordinator used six role-specific Chat calls and 33 virtual units. Both scripted orders spent 27. Verified four distinct child returns, one publication, unchanged private tests, zero outstanding reservations and a failed wrong-spend assertion. Simultaneous duplicate returns produced one success and one conflict. A capacity of 50 admitted one of two siblings. Canceling during the second check stopped three tasks. Four process kills covered dispatched siblings, the pre-join barrier, missing write acknowledgment and an unexecuted intent. Checked unsupported format, checksum damage, second writer, permissions, late results and key fencing. Early probes exposed extra fields on unit commands and a lock conflict. Switched to strict object variants and SQLite exclusive locking and repeated the checks.

The temporary `pnpm run build` audit measured 153044 initial and 296113 total bytes. `node studio/team.mjs` against the probe passed keyboard actions, two owners, independent histories, readback, cancellation and five widths. One repeat timed out during second-tab login. Two subsequent unchanged runs passed. The initial layout run stopped on the missing URL-form dependency. After supporting empty queries in the temporary adapter, `node studio/layout.mjs` passed 19 screens at 13 widths. `cargo fmt --all --check`, `python3 -B checks/review.py` and Git whitespace checks passed in the checkout.

**Blocked and failed checks** — `bash checks/offline.sh` stopped at its compiler check. This Mac lacks Rust 1.97.0, the full locked caches, Linux namespaces and strace. Docker was stopped. No Linux environment or external dependency downloads were authorized during this run. The supplemental Clippy 1.96 run with warnings denied reported the existing boolean expression in responses.rs at line 240. The macOS toolbox regression stopped with driver_storage at its delegated journal and the conversation check failed to start its drain case. Neither proves L06–L07. The pinned browser and SDK matrices, M30 Linux effects, MCP regression, V01–V11 cumulative gate and affected heavy workloads remain unverified for this candidate.

**Next** — Preserve the worktree. On prepared Linux x86_64 run `bash checks/offline.sh`, `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh`. Include the delegated approval denial and review the independent network traces. Revisit the M32 proposal, update the ledger and phase items only after all gates pass. No release or interoperability claim.

<a id="run-m32"></a>

## RUN-M32 · 2026-12-30 · Coordinate scoped repair teams and recover interrupted joins

**Accepted** — M32.1–M32.3, M32.T and M32.E follow [RUN-M31](#run-m31) and the [macOS development record](#run-m32-local). The owner authorized Linux setup and pinned dependency preparation. The [repair team](docs/team.md) gives the scripted schedule and independent coordinator the same permissions, barriers and version checks. No release or external agent compatibility claim.

**Target and inputs** — Arch Linux 7.3.11-arch1-2 x86_64 in Lima 2.3.2, 3 virtual CPUs, 4 GiB RAM, 26 GiB sparse disk. No home or project mounts, agent forwarding or imported host keys. A private snapshot contained only the selected repository files. The 16 changed non-Markdown inputs have SHA-256 `dbf0e931e950ff5cad6dc4ef9c23e8bcd7f66ac83ca5b5912ac4786bc4fcdb93` under the preceding record's path and digest method. Compared all 283 non-Markdown files with the guest. Rust 1.97.0, SQLite 3.55.0, Bubblewrap 0.13.1, strace 7.4, Python 3.14.10, Node 26.15.1, pnpm 11.3.0, SolidJS 1.9.21, TypeScript 7.1.2, Vite 8.4.6, Playwright Core 1.66.1 and Chrome Headless Shell 161.0.8219.4. Full release SHA-256 `6b236b12f333ee04218589335e9fbd02318a94eb47ac040e932eb0b1686b05d3`.

**Preparation** — Verified the Arch cloud image, Lima archive and Node distribution hashes. The initial image symlink did not resolve inside the new instance. Using the verified file directly fixed creation. Waited for first-boot package setup to release its lock before retrying package installation. Prepared Cargo with `cargo fetch --locked`, both pnpm projects with `install --frozen-lockfile --ignore-scripts` and [31 pinned wheels](checks/sdk-requirements.txt) with offline hash enforcement. Restarted before testing. Runtime checks used private temporary homes, fresh credentials, isolated loopback namespaces and synthetic fixtures. No external model traffic, API charges or real client credentials.

**Offline** — `bash checks/offline.sh` passed both locked release builds per selection, Clippy with warnings denied, formatting, missing dependency and observer controls, 84-package Rust inventory, 77 minimal and 87 full Rust tests, CLI, provider and cumulative regression cases. Checked both MCP revisions and transports with SDK 2.6.0, 14 test-only packages, delegated L06–L07 denial, virtual project probes and the Linux workspace's 13 fault outcomes with zero off-target writes. The [loopback coordinator](checks/team.py) passed with 597 scoped connections and zero outside attempts.

**M32 exit** — No random choices. Verified the [fixed roles](docs/team.md#authority-and-scope), three active slots, maximum depth two, 100 total units, rejection of cyclic and unauthorized edges, scoped model keys, context boundaries, unknown attribution, reviewer handoff, stale base conflict and both return orders. The six Chat requests used role-specific inputs from [the fixture](examples/team.yaml). Checked 33 units with the coordinator and 27 scripted, zero outstanding reservations, four unique accepted child results, one verified write and an unchanged private file. Racing a duplicate result produced one acceptance and one conflict. Two siblings contending at capacity 50 could reserve only one slot. Failed a sibling, retried under a new generation, rejected its stale result and canceled three tasks during the second check. Confirmed 23 recovery positions in each order and four process kills across dispatch, pending join, write and intent. Readback distinguished committed and absent postimages. Rejected stale claims, a wrong spend expectation, insecure storage, concurrent writers, corruption and incompatible formats. Verified the previous receipt survived a full database.

**SDK and Studio** — `bash checks/sdk.sh <pinned-module-directory>` passed with 169 scoped connections and zero outside attempts. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed 19 screens at 13 widths, owner isolation, the [repair tree](studio/team.mjs) with two owners and keyboard interaction, history selection, shared conflict, cancellation and verification. Observed L03–L05 with a 1 GiB digest, a stopped stream, 10,000 turns, at most 16 mounted rows and zero foreign browser requests. D04 passed 152761 initial and 295495 total bytes with nine lazy modules.

**Conversation audit** — The first `bash checks/conversations.sh` completed 10,000 turns untraced in 31.437 s. Tracing every syscall stop exceeded the 180 s driver timeout. Changed [the independent observer](checks/conversations.sh) to filter in the kernel with `strace --seccomp-bpf`, retaining child tracing and the complete network class. Added a blocked destination control. At 101 turns both observer modes saw 1099 scoped connections and the same digest, with 7.686 s and 0.672 s driver times respectively. No workload, timeout or pass threshold changed. The repeated full command passed L05–L07 in both modes. Each pass completed 10,000 turns, 10 reports, 32324853 logical bytes, 406750 virtual ms and digest `00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d`. Untraced and traced driver times were 24.931 and 125.788 s, peaks 14008 and 14144 KiB, 15 descriptors each and 8249344 journal bytes. The audit saw 11199 scoped connections and zero outside attempts.

**Large workloads** — `bash checks/large.sh` passed L01–L04 untraced and traced with four 1 GiB deliveries per pass, 100000 structured records, the complete 280000-step report and the expected fixed and varied digests. The highest reported untraced peak was 9928 KiB. Both passes settled at 12 descriptors after cooldown. Maximum observed cancellation took 0.001 s untraced and 0.010 s traced. The network audit saw 103 scoped connections and zero outside attempts.

**Limits and recovery** — One synthetic team per server with five fixed roles. Chat attribution requires a trusted integration and a dedicated key per generation. The journal restores virtual state only. Neither the model output nor a client claim proves publication. After interruption, review the last private journal with a compatible build, rebind active actors and probe unresolved writes before any fresh intent. Preserve damaged logs and restore a known good copy. Keep real-file execution isolated in the separately authorized workspace profile. The next phase is M33.

<a id="run-m33"></a>

## RUN-M33 · 2026-12-30 · Serve independent agent peers and project linked UI events

**Accepted** — Added [A2A, ACP, AG-UI and managed sessions](docs/agent-protocols.md) with generation-independent protocol IDs, a shared review scenario, scoped histories, replay and independent adapter switches. Predecessor [RUN-M32](#run-m32).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `42e2072331fb4c5b95f468294a37a83a6a252b928c656104b81984ec12ac6c7a`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Independent wire clients](checks/agents.py) passed 60 scoped connections. Verified discovery, streamed input, interrupted delivery, resubscription, lost artifact acknowledgment, late cancellation, conflicting IDs and expired tasks. Tested both ACP roles, one-time options, reload, rejection and interrupted permissions. Verified unsupported capabilities, a deliberately wrong order, isolated managed IDs and unchanged canonical history after disabling A2A. SDK and conversation audits saw 169 and 11199 scoped connections. The initial focused expiry check tried advancing a live clock. Corrected the client to pause first. Stopped the initial gate during compilation to fix the push and conflict codes against the pinned specification and restarted the entire gate. The new finite projection uses its own response builder. Existing large-output generation and pacing are unchanged.

**Limits** — A2A 0.3.0 JSON-RPC subset, ACP v1 live stdio peer reload, AG-UI core 1.0.9 read-only projection and a local managed fixture only. No hosted sessions, outbound callbacks or third-party SDK certification.

**Recovery** — Disable the affected adapter, read the owner trace and resume from the last observed event ID. Recreate expired tasks or exited peers explicitly.

<a id="run-m34"></a>

## RUN-M34 · 2026-12-30 · Drive simulated users through a local support application

**Accepted** — Added a [user journey driver](docs/journeys.md), a [synthetic pack](examples/journey.json), a local support application, shared service views and virtual repair jobs with explicit replay tickets. Predecessor [RUN-M33](#run-m33).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `22f0fe5864574874d3041fea48533eb1adafb39d40f8a53ae4e291b852bd9f85`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Journey test](checks/journey.py), pack SHA-256 `80c478096d7a9f1b735504c6e83eca156b013e2b08919d3558575b1dc9f4b2c8`, seed 137. The [application](examples/support_app.py) completed 10,000 turns twice with two users, two lost replies, a slow canceled tester, one correction and one verified repair. The scripted hierarchy matched digest `9efa6593c4bd07133f54bd223f93e437bbfef38d40c7ac77dc382f4e9e864569`. Zero network calls from the journey test. Verified actor-specific summaries, a stale search result, correction across two handoffs, a forced branch, supervisor escalation, denied writes, a shared read-only view, timeout and abandonment. Resumed at 9,800 with 200 app observations. Recovered from two pipe closures and a process kill on retry. Detected a stale fact, modified seed, invalid attachment, altered checkpoint and synthetic secret. The first sample omitted the explicit 8,192-unit limit and failed validation. Corrected the pack before the full run. SDK and conversation traces recorded 169 and 11199 scoped connections respectively. No change to large-payload generation, capture or delivery.

**Limits** — Deterministic interleaving with overlapping virtual delays, bounded summaries and one forced choice. The application supervisor owns wall-clock timeouts and the isolation of any external effects.

**Recovery** — Check the last operation and independent app receipt before retrying a pending ticket. Rebuild from the original pack and checkpoint or omit the ticket to reset the seed.

<a id="run-m35"></a>

## RUN-M35 · 2026-12-30 · Check behavioral assertions against independent observations

**Accepted** — Added [reviewed behavioral assertions](docs/assertions.md), source windows, five verdicts, coverage and first-divergence reports, plus independent project diff checks. Predecessor [RUN-M34](#run-m34).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `f60823f168f1c06aebf1236588e7fc66207bc8c4c048e15a3cdce51bf33c31c9`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Independent mutations](checks/assertions.py) ran on both binaries without network attempts. Seed 137, [13 checks](examples/assertions.json), reviewed SHA-256 `f0d20358b73883780dafac9d03d570e9426d07b21f7b12388ba92be7596456c9`. Compared a separately exported and verified diff with [labeled events](examples/observations.json). Detected text in place of a receipt, omitted and forbidden tools, duplicate effects, changed grants, hidden readback, causal inversion, a missed deadline, leaks, excessive cost, contamination, missing coverage and changed expectations. A sibling permutation passed. Verified machine and text output without the payload sentinel. The test initially expected a missing causal edge for a reversed timestamp. Updated that negative control to expect the more specific reversed verdict.

The first cumulative pass failed in the earlier MCP stdio test. The client expected an error immediately after the first progress update. A controlled 150 ms delay reproduced the second progress notification on both revisions. [The revised client](checks/mcp.py) submits the duplicate with its original request and checks both ID and progress token through a bounded buffer. Eight focused cancellation trials and the repeated cumulative gate passed, with server timing unchanged. SDK and full conversation audits observed 169 and 11200 scoped connections. The assertion tool does not affect large-response generation or transport.

**Limits** — The operator must trust the evidence collector. Labeling a trace or hashing expectations cannot establish provenance. The example uses synthetic grants.

**Recovery** — Retain the failed seed, plan digest, original source counts and trace. Restore the last approved plan and repeat the missing observations before accepting a new snapshot.

<a id="run-m36"></a>

## RUN-M36 · 2026-12-30 · Add scoped Chat presets and reviewed offline catalog updates

**Accepted** — Added [14 opt-in Chat presets](docs/presets.md), [per-operation dispositions](checks/provider_queue.py), scoped discovery, provenance, drift review, rollback and quarantine. Predecessor [RUN-M35](#run-m35).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `a9e61fecdadf71b2fef591265e161802150d4e7d938c18984589b27ee7acfa69`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

The [wire matrix](checks/presets.py) observed 250 scoped connections, zero outside attempts. The 56 dated [coverage rows](research/preset-coverage.tsv) have SHA-256 `41e3ca17cd8a78e92ef96b3ed188daa8ab55456037840b7988a707767598a649`. `python3 -B checks/provider_queue.py` covered 338 IDs, 762 provider-operation pairs and two unresolved aliases. At M36 the pair breakdown was 14 compatible subsets, five primary native subsets, three excluded login operations and 740 deferred. Checked all alias paths, authentication, hidden models, 429 responses, unsupported fields, changed finish reasons, incomplete streams, twelve parallel tool loops, two tool denials, version drift, reviewed import, model withdrawal, remapping, preservation of a custom model and one-step rollback.

The first full gate failed the earlier Messages partial-input assertion. Three controlled jumps after pausing the clock returned only message_start. The [HTTP writer](crates/cli/src/server/transport.rs) now defers deliberate UnexpectedEof until the socket flush following the prefix. This preserves the schedule without claiming client receipt. Six traced [Messages trials](checks/messages.py) passed 18 jumps, followed by a passing full gate. `bash checks/large.sh` passed L01–L04 twice with four 1 GiB deliveries per pass, a maximum reported untraced peak of 10552 KiB and 12 descriptors after cooldown. Large, conversation and SDK traces recorded 103, 11199 and 169 scoped connections respectively.

**Limits** — The local Chat subset uses synthetic aliases. The 14 presets have independent HTTP evidence only. No provider login, live endpoint, third-party routing or remote catalog refresh.

**Recovery** — Quarantine the affected preset, inspect the source digest and drift, restore the previous valid overlay, and rerun its route cases before re-enabling.

<a id="run-m37"></a>

## RUN-M37 · 2026-12-30 · Serve key-bound cloud fixtures and Bedrock event streams

**Accepted** — Added [six cloud service profiles](docs/cloud.md) with regional model routing, binary framing, virtual async jobs, per-key configuration, citation checks and independent service switches. Predecessor [RUN-M36](#run-m36).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `f1549a6eda7a293dfeb2645825a16f12ee3ce0fef1b212cb4acd1b3206b8d61d`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

The [reference peers](checks/cloud.py) used the [revision 1 profile](examples/cloud.json), SHA-256 `5d92e05ab00a881d44a51ee84aa82813d6590790876d4555f299317f3b78e65b`, and a second tenant. Observed 91 scoped connections. Verified seven-byte reads, independent CRC checks, two Bedrock model families, tool fragments and one-use results, incomplete and foreign results, corrupt frames without consumption, guardrail validation and intervention. Lost the async receipt, recovered by token and verified one job, success and failure after 100 virtual ms. Checked Azure version and deployment refusals, Vertex project and location isolation, Workers native and gateway cache behavior, Cohere citations and missing sources, Mistral prefix and suffix, disabled peers and exact profile expiry. Updated the queue join for nine additional native subsets. SDK and long-run audits recorded 170 and 11199 scoped connections. The new cloud routes do not change the long-output generator or shared pacing.

**Limits** — Local bearer and synthetic signing-scope markers only. Finite reference streams, no SigV4, cloud credentials, provider SDK claims, bucket access or live model effects.

**Recovery** — Disable the affected adapter. Inspect outstanding tools and job counts before dropping a binding. Use the same request token to retrieve a retained job, and a fresh fixture after restart.

<a id="run-m38"></a>

## RUN-M38 · 2026-12-30 · Simulate local model lifecycles and streaming clients

**Accepted** — Added [virtual local servers](docs/local-models.md) for Ollama, LM Studio, vLLM and llama.cpp with key-owned inventory, reservations, sessions, metrics and reset controls. Predecessor [RUN-M37](#run-m37).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `24094839a5585f4a01f9bd46758a84eb11e1308ec6733494064d9411ff4ee748`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Independent clients](checks/local.py) observed 122 scoped connections. Tested Ollama 0.40.26 NDJSON in three-byte reads, tags, show, ps, chat, generate, embed and lifecycle. Verified LM Studio 0.4.0 native v1 continuation, stale and hidden IDs, vLLM 0.36.0 and llama.cpp 1.2.0 compatibility subsets, queued generation, one waiter, busy refusal, disabled and enabled metrics. Interrupted a pull and a generation under paused time. Verified concurrent warmups, 100 ms load, 30 ms generation, lost reply without double allocation, insufficient memory, eviction, failed load, stop during work, restart, reset and drop. The first focused run hit the generic DELETE body rejection. Restricted the JSON exception to the exact Ollama data path and tested wrong MIME. A separate syscall observer saw its control and zero weight or daemon paths. SDK and conversation audits observed 169 and 11198 scoped connections. The finite local stream implementation does not use the large-output generator.

**Limits** — Versioned wire fixtures only. No weights, GPU runtime, real inference, daemon access or vendor client certification. Memory and warmup are synthetic.

**Recovery** — Stop the affected node to fence pending work. Restart to retain installed names or reset to the tiny-only inventory. Drop the binding to release its remaining virtual resources.

<a id="run-m39"></a>

## RUN-M39 · 2026-12-30 · Serve deterministic retrieval, document and decision fixtures

**Accepted** — Added [embedding, index, OCR and decision services](docs/retrieval.md), independent ranking and citation checks and typed OpenAI and Gemini SDK cases. Predecessor [RUN-M38](#run-m38).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `047db74aa7099176aa648f56d49f108ea840637e7953da3ec802fcc4e991f843`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Raw checks](checks/retrieval.py) recorded 68 scoped connections. Verified float and little-endian base64 vectors, nested ordering, PNG markers, dimension and encoding refusal, independent cosine ranks and ties, empty results, key-scoped pagination, metadata filters and a deliberately incorrect top rank. Confirmed one mutation per retry, stale pagination and citations, inconsistent quotes, withdrawal and restoration from the [index](fixtures/retrieval.json) with SHA-256 `0ae5ca7ef67c2d965b750d9ca58e0e8b427295da5e53b145d7ade0dee2cedbbc`. Checked damaged pages, tables, moderation markers, structured labels, typed boolean versus string, refusal, project isolation and separate confidence and selection values.

[SDK checks](checks/sdk.py) verified OpenAI Python 3.76.1 batched embedding decoding and ordered predicate, choice and score answers, and google-genai 3.12.0 Gemini decision choice and noul. A preliminary standalone audit omitted the loopback mode and rejected a local bind. Inspected the trace and repeated with the correct mode, seven scoped connections. The full SDK and conversation traces recorded 175 and 11198 scoped connections. Large generation and stream timing are unchanged.

**Limits** — All label, moderation, score and similarity outputs are synthetic. System One mappings for individual providers remain unclaimed. Input images are format markers, with no remote loading or image inference.

**Recovery** — Retain the failing request and source revision. Rebuild notes with the pinned fixture and a new token, discard stale cursors and recheck the citations. Use a fresh test key after quota exhaustion.

<a id="run-m40"></a>

## RUN-M40 · 2026-12-30 · Serve bounded media files, resumable jobs and local notifications

**Accepted** — Added [volatile media storage](docs/media.md), multipart and byte-range handling, virtual batch, prediction and video jobs, cache handles, a local webhook inbox and five verified assets. Predecessor [RUN-M39](#run-m39).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `d8bde1492145d05f27dc20571b03371c59d442ae0b274c718bd8e6b31b60fba6`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (84 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Media peers](checks/media.py) recorded 134 scoped connections and no external attempt. [Five asset digests](fixtures/media/SHA256SUMS), inventory SHA-256 `df657928067a9c35c28c63c705296ea7253d4141212306aa333bfc7fdb69cbca`. Prepared FFmpeg 9.1 and eSpeak NG 1.52.0 in the VM. Used offline diagnostic charts, a single spoken test word and a silent WebM. FFmpeg pipe-only decoding verified exact flip pixels, preview size, eight video frames and corrupt data rejection. Python verified 17,229 WAV samples and timed subtitles. Verified type and boundary rejection, duplicate part attributes, implicit and explicit ranges, oversized base64, a 1 MiB full bucket, failed input expiry, cache invalidation, failed render retry, duplicate redelivery, external callback rejection, cancellation and cleanup. Killed the server at virtual age 20 ms. A fresh instance rejected damaged and duplicate restore packets, finished after 80 further ms and expired the new output. `bash checks/large.sh` passed L01–L04 twice, four 1 GiB deliveries per pass and 12 settled handles. Large, conversation and SDK audits saw 103, 11198 and 175 scoped connections respectively.

**Limits** — Only the reviewed chart flip and test WAV are transformed or transcribed. Job packets restore pending first-attempt synthetic video and image predictions. No persistent upload store, external callback, remote media lookup or real generation.

**Recovery** — Inspect job state and the deduplicated inbox. Restore reviewed pending jobs with a fresh key after restart. Purge the bucket to invalidate unneeded files and links.

<a id="run-m41"></a>

## RUN-M41 · 2026-12-30 · Negotiate bounded realtime sessions and duplex media streams

**Accepted** — Added [duplex session profiles](docs/realtime.md), native WebSocket framing, bidirectional event-stream records and an independent local WebRTC harness. Predecessor [RUN-M40](#run-m40).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `b433f358cbbd5e13ad90094c27594d3d3f09f906d8ba262d8dafd499503aef4a`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (104 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 295495 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

Reviewed 20 added MIT or Apache-2.0 dependencies for tokio-tungstenite 0.30.0 and futures-util 0.3.34. Cargo.lock SHA-256 `ded3f5094c5ce602669baba7a718cab4561f7800c9a62ed085b4bdc7d2564507`. A locked offline server-only debug build excluded tungstenite, returned 404 for the realtime control and retained ordinary discovery. [Independent raw tests](checks/duplex.py) observed 45 scoped connections. Verified four WS profiles, split and damaged binary records, paused-clock offsets 20, 24, 30 and 35 ms, frame order 1, 0, 3 with frame 2 lost, 32 KiB input, one outstanding acknowledgment, session update, tool interruption, 12 ms truncation, expiry and duplicate fencing across reconnect. The first timing assertion incorrectly assumed the paused clock started at zero. Measured relative to the returned clock origin.

The initial websockets 17.4 run exposed an invalid Connection header despite a valid upgrade digest. Preserved Upgrade for 101 only and explicitly closed ordinary responses. Both the corrected raw handshake and the pinned [WebSocket client](checks/sdk.py) passed. The first blank browser page yielded no ICE candidates. A private numeric origin and synthetic-device browser configuration allowed [two Chrome peers](studio/rtc.mjs) to negotiate host-only loopback candidates, an ordered channel and 48 kHz Opus. Verified at least three audio packets, shutdown and no page network requests during peer exchange. `bash checks/large.sh` passed L01–L04 twice with four 1 GiB deliveries per pass and 12 settled descriptors. Large, SDK and conversation audits recorded 103, 178 and 11199 scoped connections.

**Limits** — Generated PCM markers and synthetic control events only. The Bedrock fixture uses chunked HTTP/1.1. WebRTC evidence covers the browser peer fixture alone. No cloud SDK transport, HTTP/2 signing, public ICE or real speech inference.

**Recovery** — Disable the affected transport. Resume an unexpired session using the same key and session ID. Check the sequence and do not automatically replay uncertain turns. Restart to discard all sessions.

<a id="run-m42"></a>

## RUN-M42 · 2026-12-30 · Design isolated custom APIs and review bounded integer extensions

**Accepted** — Added [Custom APIs](docs/custom-apis.md) in Studio, six declarative wire formats, reviewed OpenAPI examples, text rule mapping and optional WebAssembly integer transformations. Predecessor [RUN-M41](#run-m41).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `f3199736ed737ad728e633e8dfb1faac9ad45df08c6f062b109463aeb3a948cb`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (116 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 307326 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

The [raw checks](checks/custom.py) passed with 119 scoped connections on the full build and 79 on a locked default debug build without Wasmi. Verified GET and POST, denied keys and paths, path collisions, duplicate query parameters, review digest and version conflicts, response injection denial, output limits, six framing readers, [order rule mapping](examples/custom.json) and [OpenAPI conversion](examples/custom-openapi.json). A runaway loop in the first debug build overflowed a worker stack because the chosen Wasmi features excluded portable dispatch. Explicitly enabled portable dispatch and repeated the focused and full checks. Verified module rejection for disallowed imports, capabilities, ABI and oversized memory, then a fuel trap, quarantine, independent declarative replies and rollback. Wasmi 2.0.6 adds twelve locked packages. Cargo.lock SHA-256 `f7b1e6edb4a15a758874fcf23553ca03b35fece7a27c08c94be7ad980d62b349`.

[Chrome](studio/custom.mjs) tested two owners, stale drafts, keyboard actions, download and reload, duplicate JSON keys, header-safe SSE, import without activation, approved digest and quarantine. D04 measured 153069 initial bytes and ten lazy modules. SDK and conversation audits saw 178 and 11198 scoped connections. The finite fixture renderer does not change generator or transport scheduling.

**Limits** — Inline JSON subset only. No remote references, header interpolation, automatic activation, host imports or unbounded execution. Timeouts discard results while bounded workers finish under fuel limits.

**Recovery** — Quarantine the failing digest, restore the prior route revision and recheck authorized data paths. Reapprove a digest only after a separate review.

<a id="run-m43"></a>

## RUN-M43 · 2026-12-30 · Isolate optional local inference and freeze reviewed suggestions

**Accepted** — Added a [separate inference companion](docs/inference.md) for one reviewed local request, three suggestion modes, consent-bound provenance and deterministic pack freezing. Predecessor [RUN-M42](#run-m42).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `f3199736ed737ad728e633e8dfb1faac9ad45df08c6f062b109463aeb3a948cb`. `bash checks/offline.sh` passed 77 minimal and 87 full Rust tests, locked builds, Clippy, dependency review (116 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 307326 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

[Companion](crates/infer/src/main.rs) SHA-256 `136956382c62b71608fa93af5c8b4f5fdca718694aacc53a95113818005f65dc`. The main binary matched M42 exactly. A no-default-feature companion has no active dependencies. Inspected Cargo trees and confirmed the simulator has no companion dependency. The [isolated stub](checks/inference.py) recorded 18 scoped connections. It independently checked a single exact disclosure, no ambient headers, timeout at 180 ms, SIGINT closing the socket, unavailable listener, credential refusal, changed destination, altered prompt, refusal, oversized reply, malformed JSON, excess usage, wrong model, policy injection and attempted write. Verified redaction and opt-in attribution. Froze and replayed draft, question and approved-shape read_note proposals without executing a tool. Copied only the simulator into an isolated directory and replayed all three packs and the existing conversation pack. The SDK and conversation audits recorded 177 and 11198 scoped connections. No changes to core delivery.

**Limits** — Only an isolated synthetic HTTP peer was used. No weights, external accounts or real local model calls. Manual inspection and peer isolation remain necessary. The simulator has no companion launch path.

**Recovery** — Cancel the companion, check the local peer for uncertain work and discard unreviewed output. Replay a previously approved pack offline without the companion.

<a id="run-m44"></a>

## RUN-M44 · 2026-12-30 · Run reviewed packs across deterministic CI shards and report failures

**Accepted** — Added a [headless test runner](docs/runner.md), typed API, temporary service, owner controls, deterministic pairwise matrix, sharding, interruption recovery and a SolidJS report viewer with offline exports. Predecessor [RUN-M43](#run-m43).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `b8e57d87c1c6b51b1e0e1b5e4a403310356726d9faedd612060529817f3f9640`. `bash checks/offline.sh` passed 79 minimal and 89 full Rust tests, locked builds, Clippy, dependency review (116 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 318951 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend.

Seed 137, [suite](examples/suite.json) and [pack](examples/conversation.pack.json). The [typed tests](crates/core/tests/runner.rs), [standalone binaries and owner peer](checks/runner.py) checked the same matrix, including eight selected cases, two mandatory rows, all 52 eligible pairs, 40 excluded combinations and 12 attempts. CLI and API report checksum `e0b527f6b38afdbe439298f433dcbf194ef3b0a23486575060168f6fbe64b3c5`. Confirmed exact failure IDs `case-252f39f8408b1577` and `case-a954bd475d566f2e`, one-case reduction, zero retry allowance, budget rejection, prefix recovery, SIGINT, a lost management reply, listener reset and teardown. Independently unpacked the binary in two temporary shard directories with private homes. The minimal run used no sockets. The full runner audit saw 25 scoped connections.

[Browser tests](studio/results.mjs) covered bookmark and diff controls, hostile title escaping, JUnit, local spans, JSON, partial recovery and a standalone table with zero network requests. Corrected the test to open the exported report in a fresh browser context. Layout passed 21 screens and 13 widths. Rebuilt from a fresh Linux directory and executed the documented CI block verbatim with offline dependencies. Both shards produced twelve artifacts total, zero IP attempts, then the disposable tree was removed. Small replay peaks were 3540 and 5724 KiB for minimal and full. `bash checks/large.sh` passed L01–L04 twice with 12 settled descriptors. Large, SDK and conversation audits recorded 103, 177 and 11198 scoped connections.

**Limits** — Matrices exercise logical pack decisions with synthetic time and explicit retry faults. Wire compatibility requires separate probes. Report checksums detect divergence and cannot authenticate a collector.

**Recovery** — Keep the failing suite, pack, seed and JSON report together. Resume only the matching prefix, replay or minimize by case ID and reset the temporary listener after review.

<a id="run-m45"></a>

## RUN-M45 · 2026-12-30 · Measure synthetic load, observer cost and recovery on Linux

**Accepted** — Added [14 performance profiles](docs/performance.md), independent timing and resource samples, report checks and a controlled browser launcher. Pinned the target and workload before qualification. Verified overload accounting, noisy and quiet clients, cancellation, bounded drain and recovery. Predecessor [RUN-M44](#run-m44).

Linux 7.3.11-arch1-2 x86_64, 3 vCPUs and 4 GiB, using the [M32 environment](#run-m32) and locked caches. Full binary SHA-256 `b8e57d87c1c6b51b1e0e1b5e4a403310356726d9faedd612060529817f3f9640`. `bash checks/offline.sh` passed 79 minimal and 89 full Rust tests, locked builds, Clippy, dependency review (116 packages), observer and missing-dependency controls, CLI, cumulative loopback tests and the isolated workspace cases. D04 passed with 318951 embedded bytes. `bash checks/sdk.sh <pinned-module-directory>` passed the Python SDK matrix. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed the browser suite, layout and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice including 10,000 turns per pass and the reference digest. Network audits showed no unauthorized destinations. No real model spend. `bash checks/large.sh` passed both L01–L04 sweeps with eight 1 GiB transfers, a maximum 11,976 KiB service peak for those transfers, 12 settled handles and ≤4 ms reported L04 cancellation. The conversation and large audits saw 11,198 and 103 scoped connections respectively.

Input `86eb4e3` plus this phase, minimal SHA-256 `04e3a241a51be208650d275503bd624441b96960e746685d2d07cbeab742e926`, [manifest](checks/load.json) `a43999e1c768d53a1d0fd50dd82c73de4fdf7225856705882570b83f7f709627`. `CHROMIUM=<local-headless-shell> bash checks/load.sh` with Python 3.14.10 and Chromium 161.0.8219.4 ran 56 untraced workloads and 28 audited workloads. `python3 -B checks/load_report.py <log>` regenerated the [sample table](docs/performance.md#reference-results). The private log digest is `196824d0180726d67d029d6136b42883282a6d7db0dc8eb7b960152cb9e9e17b`. All untraced windows summed to 75.091 s. Of 2,976 offered server jobs, 2,784 were admitted, 2,752 completed, 32 were intentionally canceled and 192 were dropped at capacity. No timeouts. All four driver measurements and both audit copies reached turn 1,000 at seed 137 with one report and digest `841a4518f69caef83ee01307b58b449870854695f9f4f3efd19ba0d60eb64b90`.

Earlier controls found an inherited sysfs interface view and four blocked IPv6 probe attempts by the browser. Checked the process namespace directly, restricted the browser via libseccomp 2.6.2 and GCC 16.2.1, then repeated the complete gate. The focused browser trace saw 101 scoped connections and the final load trace saw 3,762, both with zero outside attempts. The denied model key, invalid target, displaced client, stalled connection, SIGTERM, altered totals, incomplete log and changed network verdict were detected. No mandatory skips.

**Limits** — Applies to the tested Linux guest and synthetic scripts. The service ring exposes its last 64 rows. Periodic handle and disk samples can miss short spikes. No general capacity, live API or two-hour claim.

**Recovery** — Stop the generator with Ctrl+C. Retain the incomplete report and repeat the entire paired job on a fresh target. A failed network or workload check blocks the result. Keep the browser family restriction and the independent destination checks.

<a id="run-m45a-checkpoint"></a>

## RUN-M45A-CHECKPOINT · 2026-12-30 · Long-run tests paused

**Partial, no acceptance.** The owner stopped work before the two-hour measurement and separate two-hour network audit. This checkpoint follows [RUN-M45](#run-m45) at `7dcd4e5`. The [manifest](checks/qualification.json) SHA-256 was `476ddad7d60ee6f6065acdcc9fd0f4c2f4a04d98afb9155543442fbf6a065f5d`. Linux 7.3.11-arch1-2 x86_64, i5-7360U with 3 vCPUs, 4 GiB assigned, Python 3.14.10 and strace 7.4. Full binary SHA-256 `b8e57d87c1c6b51b1e0e1b5e4a403310356726d9faedd612060529817f3f9640`.

- **Regression** — `bash checks/offline.sh` passed 79 minimal and 89 full Rust tests with no failures or ignored tests, the CLI and isolation checks, 116 dependency entries and D04 at 318,951 bytes. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` and `CHROMIUM=<local-headless-shell> bash checks/load.sh` passed. The SDK and load audits counted 177 and 3,762 scoped connections respectively.
- **L01–L07** — `bash checks/large.sh` passed twice including four 1 GiB transfers per pass. Each set of four delivered 4,294,967,296 logical bytes and 4,323,933,439 HTTP bytes. Service peak 12,236 KiB, 12 settled descriptors. Maximum reported cancellation 4 ms. `bash checks/conversations.sh` verified context boundaries, recovery and 10,000 turns twice with 32,324,853 logical bytes, 40,083,173 serialized response bytes, 6,286,635 retained receipt bytes and an 8,249,344-byte journal. Both matched the [reference digest](#run-m18a). The traces counted 135 and 11,199 scoped connections.
- **L08 virtual** — After rehearsal, `bash checks/qualification.sh days` ran [seed 137](examples/days.json) through 100,000 turns in 77.774 s over four virtual days and 80.086 s over eight. The respective final digests were `36f1c613ff2910961cac472a35b5c7ca29e2c043364af1337563797496a697cc` and `bf7269f0699105964fef4507f3dd4bdc100dba8ef54d5739fca68e64d1897aef`. Each run requested 5,000,000,000 cumulative context units and forwarded 1,399,904, emitted 200,000 logical bytes, retained 16,384 rows and used a 13,508,608-byte journal. Killing each traced writer at reservation 50,001, refusing an unconfirmed resume, reconciling and forking at 99,000 reproduced both digests. Fresh and restarted responses used exactly 17,688,895 and 17,677,788 body bytes respectively. Independent counts reflect shorter transport IDs after restart. No missed polls, 14,872 KiB maximum sampled high-water RSS and 14 sampled handles. The completed trace covered 202,000 scoped connections. No unexpected network attempts or real spend in these checks.
- **Failure reduction** — `bash checks/reduce.sh examples/history-failure.json` reproduced the same actor, rule, old reply and `reply_assertion` at turn 31 of 32 and then turn 3 of 3. Two identical exports had SHA-256 `297063658f17dc05a92454e4e820bf25be395a165871df1ccaba1d4643b70326`. The [minimal case](examples/history-minimal.json) matched the exported replay and returned exit 2 as intended.
- **Rehearsals** — `bash checks/qualification.sh wall rehearsal` passed both 12-second passes with 16 lanes per server. An additional 75-second diagnostic exercised four observer connections and 25 large transfers per service. The full-report verifier rejected rehearsal logs and changed virtual counters. Earlier development failures exposed an incorrect comparison of per-process wire lengths, a nested NDJSON digest and an invalid fallback guard. The corrected checks passed.
- **Interruption and recovery** — The first full virtual log ended with a successful comparison and passed independent reinspection. Its digest was `4c3c8ed7cfc293ec1654c6088ce0908d7888f79ed93a37629f3d1cdbf5b7fc8e`. An edited local wrapper failed after that comparison. During a clean repeat, both fresh schedules completed before the owner requested a stop during the first traced replay. The repeat was terminated and its temporary files removed. The full wall job never started. No combined L01–L08 report, phase acceptance or release claim. [Resume from this checkpoint](docs/qualification.md#resume-on-another-pc).

<a id="run-m45a-resume"></a>

## RUN-M45A-RESUME · 2026-12-30 · Independent Linux measurements

**Supplementary results.** Resumed `aea93ac` on Debian 13 x86_64, Linux 6.18.64, nine Xeon Platinum 8573C vCPUs, 9,967 MiB visible RAM, tmpfs journals, Python 3.14.10 and Rust 1.97.0. Before measuring, set the CPU name to `INTEL(R) XEON(R) PLATINUM 8573C` and the count to 9 in both manifests. All workload and resource limits stayed fixed. Qualification SHA-256 `e9846a1c11cd209c9fba9310794fc2c80fca21e0cffb2314dc19f5518ffbe4b3`. Full binary SHA-256 `ce723c337ca0ee2a9929750ea61c9d0665cfcc5644e5f83dc7670dd58dd7cb11`.

- **Scope** — A private user and network namespace contained only loopback, enabled by interface ioctl. The host refused netlink and ptrace and mapped system file owners to nobody. The standard offline wrapper stopped at interface setup. Real workspace access correctly stayed unavailable. This host supplies supplemental measurements only. It cannot supply the syscall audit or the real workspace acceptance result.
- **Build and clients** — Ran formatting, inventory, both offline locked Clippy and release builds, 79 minimal and 89 full Rust tests, CLI, runner and assertion regressions. The SolidJS audit counted 318,951 bytes. The locked Python client cases passed. Chromium headless shell 156.0.8078.159 passed the first 14 Studio scripts and the separate observed 1 GiB and 10,000-turn cases. WebRTC stopped at network interface enumeration. A complete browser rerun is required on a capable host.
- **L01–L07** — Ran `checks/large.py` and `checks/conversations.py` with the full release executable and `full`. Four 1 GiB transfers wrote 4,323,933,439 HTTP bytes, with at most 10,456 KiB service high-water RSS, 12 settled handles and 3 ms maximum reported cancellation. The 10,000-turn journal reached 8,249,344 bytes, with 32,324,853 logical bytes and 40,083,173 response body bytes. The receipt digest matched [the earlier reference](#run-m18a).
- **L08 virtual** — Ran `checks/days.py` with `measurement rehearsal`, then `measurement full`. The four- and eight-day runs completed in 60.662 and 60.818 s. Both digests matched [the checkpoint](#run-m45a-checkpoint), including the fork at turn 99,000. No missed polls or locked snapshots. Peak sampled RSS 12,704 KiB, 14 sampled handles.
- **Reducer** — Two executions of `checks/reduce.py` with the full executable and [original input](examples/history-failure.json) reproduced SHA-256 `297063658f17dc05a92454e4e820bf25be395a165871df1ccaba1d4643b70326`. The output replay equaled the three-turn fixture. Running it returned status 2 and `reply_assertion` for the same stale reply.
- **L08 wall measurement** — `checks/wall.py` ran with `measurement full` on this build after rehearsal. The two services took 7,200.013 s each. Both completed 38,400 timed turns, 120 interrupted streams, 24 clock jumps, 24 delayed tool results and 24 large transfers. Each sampled all 2,400 rounds, wrote 40,842,916 data-channel bytes and returned from at most 25 sampled descriptors to 12 after the second wave. Peak RSS reached 12,972 KiB headless and 12,900 KiB with the viewer. The viewer reported 268 sessions and 268 gaps. No pending work. Both histories ended at digest `292fea3e73122c7f50f609671484caf72ea5d4ad7576ebec09b3c1588c247e19`. The local log SHA-256 is `b997be1b6cddaeadbd28ed6fd391bc93478b59c13b9db0b87b1f0ae5a6dda7a7`. This run started before the descriptor sampler update. It is separate from the paired exit review.
- **Rerun after a sampling failure** — [The first Ubuntu 24.04 attempt](https://github.com/antigem/antigem_api_mock/actions/runs/52747416384) could not map the test namespace. An [Ubuntu 22.04 setup attempt](https://github.com/antigem/antigem_api_mock/actions/runs/52747705670) selected a non-executable pnpm shim. The updated runner used the package's executable entry point. On Ubuntu 22.04 [the offline gate](https://github.com/antigem/antigem_api_mock/actions/runs/52748684460) reached L05 and received EACCES when enumerating driver descriptors. The [sampler](checks/measure.py) now waits at most 250 ms for a confirmed child exit on EACCES. A live denial still fails the test. The full run requires a positive descriptor count. [The three sampler controls](checks/test_measure.py), three 101-turn runs, one full 10,000-turn repeat and the eight load smoke cases passed locally. The full repeat retained the same digest and sampled 14 descriptors.

<a id="run-m45a"></a>

## RUN-M45A · 2026-12-30 · Long conversations and paired two-hour windows

**Accepted** — M45A.1–M45A.3, M45A.T and M45A.E. [Run 52750099296](https://github.com/antigem/antigem_api_mock/actions/runs/52750099296) on the [CI test tree](https://github.com/antigem/antigem_api_mock/tree/f627aec7c492ed74fb59e7e72242a55f99fdc9ca) used a single Ubuntu 22.04 x86_64 guest, Linux 6.8.0-1077-azure, four Xeon Platinum 8573C vCPUs, 15,987 MiB visible RAM, Python 3.14.10, Rust 1.97.0, strace 5.16 and Bubblewrap 0.12.0. The runner selected the CPU and count before measuring. Only pinned tools were added to the isolated PATH. Temporary journals used tmpfs. The full binary SHA-256 was `b3a3bb48ba71e6cb6c028b116a66440378d699aa267c95ec1c32bcbeab995d0e`, the [plan](checks/qualification.json) was `12c36703c57f91b71f41397d69fd35263511fd57077440dc2ad9c6846fccc638` and the combined report was `358baf666fd596807312ba0b7380a02e2bb57ea6f0e6fc7d690cb3c625259b30`. Independently extracted and rehashed the four logs and report against the runner's recorded sums.

- **Regressions** — `bash checks/offline.sh`, `bash checks/reduce.sh examples/history-failure.json`, `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<headless-shell> bash checks/studio.sh`, `CHROMIUM=<headless-shell> bash checks/load.sh` and `python3 -B checks/load_report.py target/load.log` passed. Both locked builds, the sampler controls, 116 dependency entries, 318,951 bytes of SolidJS assets, the real disposable project tests, SDK cases, Chromium 161.0.8219.4 including WebRTC and the 84 load cases passed. SDK and load traces recorded 177 and 3,762 scoped connections. The three-turn reduction matched the [repeated local export](#run-m45a-resume).
- **L01–L07** — Ran [the complete sequence](docs/qualification.md#run-all-eight-workloads) after the build. Each large pass checked four 1 GiB transfers, 4,323,933,439 HTTP bytes, at most 11,684 KiB peak service RSS and 12 settled descriptors. Both 10,000-turn passes reproduced 32,324,853 logical bytes, 40,083,173 response bytes, 6,286,635 retained bytes and the same receipt digest. Maximum sampled high-water RSS was 15,436 KiB. The large and conversation audits counted 135 and 11,199 scoped connections.
- **L08 virtual** — Seed 137, 100,000 turns per schedule in 40.784 and 40.972 s. Each requested 5,000,000,000 context units and forwarded 1,399,904. Forced stops at reservation 50,001, confirmation refusal, recovery and checkpoint forks at 99,000 reproduced both [original digests](#run-m45a-checkpoint). Peak sampled high-water RSS 14,220 KiB, maximum 14 descriptors, zero missed samples and 202,000 scoped connections.
- **L08 wall** — [Durations and resource table](docs/qualification.md#verified-linux-run). Both passes ran all 2,400 rounds per service. Each measured service completed 38,400 turns plus 120 interrupted streams, 24 ledger stalls, 24 delayed results and 24 clock jumps. Requested 92,620,800 messages, forwarded 268,800, received 25,819,752 logical and 40,842,916 HTTP bytes. The slow viewers reported 268 and 267 gaps over as many sessions. All four histories reached 39,008 completed turns after warmup and the second wave and matched the [local digest](#run-m45a-resume). Zero missed samples or pending work. Shutdown took at most 2.13 ms. The network pass recorded 88,947 scoped connections.
- **Exit** — All required cases passed on the named runner. The isolated observers detected their blocked controls and zero outside attempts in the workloads. No live calls or provider spend. The [earlier failures](#run-m45a-resume) remain separate. Descriptor and disk polling can miss short peaks. This evidence covers the fixed synthetic fixtures only. Preserve failures, withdraw the affected result and repeat on a clean host after a relevant change. No distribution decision.

<a id="run-m46"></a>

## RUN-M46 · 2026-12-31 · Audit Linux isolation and recover interrupted migrations

- **Target and inputs** — M46.1–M46.3, M46.T and M46.E on Ubuntu 22.04 x86_64, four Xeon Platinum 8573C vCPUs. [Tested snapshot](https://github.com/antigem/antigem_api_mock/commit/99eca3ac3f9bb273970c538a6e7d22fc87328798) from `19eee27`. Source tree before adding the CI recipe and review records `c4c094597397af7bbe9fed60fdb4505fd78acde5`. Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10, Chromium 161.0.8219.4. Seed 137. [Scope, inventory and V01–V12 mapping](docs/boundary-review.md).
- **Fault and correction** — A dangling backup link escaped the previous existence check. Exclusive 0600 reservation now rejects that name. SQLite writes into the reserved file, followed by identity, link, permissions and sync checks before the transaction. The new regression failed on the old binary. Existing files survived untouched. A 4,096-byte child limit and a full 128 KiB private volume each left the original v1 database intact. Backup restoration, detached sessions and forced restart passed. The nine-view audit observed 157 scoped connections.
- **Exports** — Reviewed CLI and Studio exports, marker rejection, Unicode escapes, frame splits and negative controls. Manual browser checks on Chromium 156.0.8078.159 also exercised YAML export and an unedited manual response converted to a rule. A changed match cleared review. A supplemental non-empty v1 copy with two synthetic runs reopened detached, then continued both runs from the verified backup after reattachment. The checks do not cover power loss, arbitrary secrets or shared hosting.
- **Execution** — [Clean GitHub run](https://github.com/antigem/antigem_api_mock/actions/runs/52797967548) and [commands](https://github.com/antigem/antigem_api_mock/blob/99eca3ac3f9bb273970c538a6e7d22fc87328798/.github/workflows/qualification.yml). Ran offline, reducer, SDK, Studio with OBSERVE=1, measured load and [the entire long gate](docs/qualification.md#run-all-eight-workloads). Pinned tools were added to the isolated PATH. Minimal and full Rust tests passed 79 and 89 with zero ignored. The locked inventory, 319,611 bytes of SolidJS assets, SDK checks, WebRTC, workspace confinement, all 13 fault outcomes and 84 load cases passed. Independent schema and five media hash checks also passed.
- **L01–L08** — Verified the four log digests and [aggregate report](release/reviews/m46.json) SHA-256 `d45ddd97a5d39bb86ff3ef30505959d74f86bc7751bd0d09f289a113b55ba994`. Four 1 GiB streams per pass peaked at 11,328 KiB. Both 10,000-turn passes agreed. Two 100,000-turn virtual schedules matched after interruption and checkpoint recovery. Four measured service windows spanned 7,200.00051–7,200.00695 seconds, each completing 38,400 turns and 120 cancellations. The wall audit observed 88,948 scoped connections. Independent network controls caught the deliberate blocked probe. No outside attempts in normal traced workloads, off-target writes, live provider traffic, real spend or mandatory skips.
- **Exit** — Accepted for the declared synthetic host only. Apply [withdrawal and recovery](docs/boundary-review.md#withdrawal-and-recovery) on new exposure, data loss or unintended effects. No publication approval.

<a id="run-m47"></a>

## RUN-M47 · 2026-12-31 · Compare official clients and independent protocol peers

- **Inputs** — M47.1–M47.3, M47.T and M47.E. Ubuntu 22.04 x86_64, four Xeon Platinum 8573C vCPUs, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, CPython 3.14.10. [Revisions, supported operations, drift and exclusions](docs/clients.md). [Reviewed source](https://github.com/antigem/antigem_api_mock/commit/184b36d7365fc92288abccac77b422c4c2e676b3) from `0a8b389`. Checks tree `976b370e8f7dccb7d559e059dfaf9c1071012aa5`. TypeScript SDK lock SHA-256 `6a1b06ad3bee6e945ea8ff9ee1626636af2af338adf30ac23d2ee20bd523ce7f`, Python wheel list `0f5488252302f59903e7c5d68cb60534892a6c0da1b13619abb0b8c8a328b70a`.
- **Setup failure** — The [initial clean install](https://github.com/antigem/antigem_api_mock/actions/runs/52878873296) rejected OpenAI 7.83.0 under pnpm's minimum release age. Selected 7.82.1 and 7.81.0 without a policy exception. An audit detected a stale installation, then a fresh locked install passed. The 7.83.0 row is excluded. A deprecated indirect test dependency is recorded for review.
- **Execution** — [Successful clean run](https://github.com/antigem/antigem_api_mock/actions/runs/52879511223) with the [exact commands](https://github.com/antigem/antigem_api_mock/blob/184b36d7365fc92288abccac77b422c4c2e676b3/.github/workflows/qualification.yml). Offline minimal and all-feature builds, 79 and 89 Rust tests, raw provider, MCP and agent peers, SDK, Studio including WebRTC, 84 load cases, L01–L07, rehearsals and both full 100,000-turn schedules including forced restart passed. The client-only change left the product and fixtures unchanged. Full executable `8ba21a409d0e70746c4972692cbc7280750b48ed9f812901e1d17f73c7161901` and plan match the [M46 two-hour evidence](release/reviews/m46.json). No new full-duration wall claim.
- **Results** — [Reproduction](docs/clients.md#reproduce) verified 75 integrity pins, 55 installed packages, 21 byte-exact POST bodies, 12 short and 12 long streams with 35,616 bytes per long answer, parallel tool inputs, four error mappings per set, cancellation, lost delivery, retry and recovery. Python and TypeScript Messages iterators emitted different counts as documented. All four deliberate mismatches failed comparison. Network traces counted 177 scoped connections in the existing Python suite and 157 in the differential suite. No off-target attempts, real spend or mandatory skips.
- **Exit** — Accept the named offline operations only. No runnable external AntiGem Agent version and isolated test profile was identified among available repositories. It remains an optional, unverified client. No Rust, Go, JVM or .NET vendor SDK request. Retain the pins, withdraw reproduced failures and retest on any profile or client change.

<a id="run-m48"></a>

## RUN-M48 · 2026-12-31 · Package the offline CLI and Studio and rehearse recovery

- **Target** — M48.1–M48.3, M48.T and M48.E. [Source snapshot](https://github.com/antigem/antigem_api_mock/commit/8132d8d958cc8c92a342f3d52790009fea780f0f) and [three successful jobs](https://github.com/antigem/antigem_api_mock/actions/runs/52886382789). The [build record](release/reviews/m48.json) pins the Rust, fixture, example, Studio and check trees, inputs, tar and executable hashes. Ubuntu 22.04 Linux x86-64 was the selected target. The load manifests recorded four AMD EPYC 9V74 vCPUs before measurement. Other budgets and seed 137 stayed fixed.
- **Reproduce** — Follow [packaging](docs/packaging.md), the [SDK procedure](docs/clients.md#reproduce) and the tested workflow. Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and headless Chromium 161.0.8219.4. Both profiles matched across three independent builds per Linux architecture. The 31 reviewed inputs include the 14 embedded files. D04 passed on 319,611 local bytes. Reviewed the 116-package Rust inventory, four UI notices, CLI help, schema and examples.
- **Recovery** — The two native Linux jobs exercised interrupted assembly, occupied destinations, partial copies, wrong checksum, archive allowlist, replay, configuration refusal, project comparison, a v0 recording, migration of two v1 sessions, backup restoration, reattachment, refusal of a future version and owner shutdown. Each package trace counted 55 scoped connections with zero outside attempts. The x86-64 scratch image ran as UID 65532, read-only with network disabled and private tmpfs. Replay, Chat SDK, browser login and lock, SIGTERM and teardown passed.
- **Regressions** — On x86-64 the cumulative gate passed 79 minimal and 89 all-feature Rust cases, both CLI suites and the isolated worker. The packaged pair passed the M47 client matrix, Studio including separate worker preview, measured and audited load, L01–L07, both rehearsals and the paired 100,000-turn days runs. The 65 x86-64 trace verdicts include 231,979 scoped connections with zero outside attempts. Full 7,200-second qualification of the packaged pair is reserved for M49. No live calls, spend or distribution.
- **Prior failures** — [First attempt](https://github.com/antigem/antigem_api_mock/actions/runs/52883619471) could not copy the live tmpfs handoff via Docker. The supervisor now checks the running container's private file directly. [Second attempt](https://github.com/antigem/antigem_api_mock/actions/runs/52884863174) incorrectly demanded a workspace preview from the worker-free package. Require its explicit refusal and use the separate reviewed worker to preview the same document with zero effects. Both incomplete runs were excluded from acceptance.
- **Limit and recovery** — ARM64 Linux supplied package evidence only. Windows MSVC and macOS x86-64 and ARM64 passed eight offline compile checks across both profiles. No native runtime claim on those systems. Windows lacks private credential handoff. Discard failed builds and restore the last verified installation with matching backed-up data. Keep publication blocked pending target, notice, signing and distribution review. Local ledger, link and staged whitespace checks passed.

<a id="run-m49"></a>

## RUN-M49 · 2026-12-31 · Review the 0.1.0 Linux x86-64 candidate and hold distribution

- **Target and inputs** — M49.1–M49.3, M49.T and M49.E. [0.1.0 candidate](release/candidate.json) from [afa507f](https://github.com/antigem/antigem_api_mock/commit/afa507fcbc7a23098cf23b1a3f0d0ef4d588d621), Linux x86-64 minimal and Studio. [Test snapshot](https://github.com/antigem/antigem_api_mock/commit/fb91bebcd8f2552b06ec62766fe40fea28e1f016) and [workflow](https://github.com/antigem/antigem_api_mock/actions/runs/52889543713). All three jobs independently reproduced the M48 packages and matched six start and finish records for the binaries, archives, source, fixtures, locks, scope and tests. Pin SHA-256 `85e6993d5221696f8ef1a0cad3b4d9de072a87667153cf828e5fb01f78c4bd49`.
- **Environment** — Follow the [three-job instructions](docs/release.md#reproduce-the-review) and [recorded runner details](release/reviews/decision-0.1.0.json). Ubuntu 22.04 with four vCPUs per job, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, CPython 3.14.10 and Chromium 161.0.8219.4. Recorded each CPU name before testing. Seed 137, repetitions, limits and durations stayed fixed. [The first offline runner](https://github.com/antigem/antigem_api_mock/actions/runs/52889543713/job/163737930560) timed out downloading Ubuntu dependencies before the tests. The isolated retry of the same job passed without a budget change.
- **V01–V12** — The offline job passed 79 minimal and 89 all-feature Rust tests, CLI and loopback regressions, D04, fault controls, workspace isolation, schema refusal, backed-up restoration, read-only container, [SDK matrix](docs/clients.md), keyboard, concurrent editor and slow observer checks. Both unpacked profiles reproduced the guide's commands. The sample client streamed the expected greeting. The reviewed preset revision withdrew an alias, rejected a changed review, restored the old alias and preserved the local model. An obsolete adapter pin allowed inspection only. Resealing reviewed source produced the exact original pack and three passing cases. Negative input and archive controls detected the deliberate changes.
- **Cost and long runs** — [14 load workloads](docs/performance.md#010-package-measurement) passed in both modes and the independent audit. [L01–L08](docs/qualification.md#010-packaged-studio) ran on one host. Independent comparison matched the four complete log SHA-256 values and the [report](release/reviews/m49.json) at `f32db8758dc329758353823227375ff275edeeada2e0f8dd5a1a7112394a99f4`. Two 100,000-turn schedules and interrupted replay passed. The 7,200-second measurement and 7,200-second trace each ran two concurrent services. The four services completed 153,600 turns, returned to 12 handles each and dropped zero samples.
- **Exit** — Zero skipped mandatory cases. The 70 network verdicts counted 321,302 scoped connections and zero outside attempts. No real provider calls or spend. Refreshed README, startup tutorial, API, scenario, Studio and troubleshooting guidance. Reviewed the staged diff, local links, counts and whitespace. [Hold distribution](docs/release.md). No public compatibility guarantee, tag, package upload or install. Preserve matching backups, withdraw any affected row and use [the maintenance plan](docs/release.md#next-review-queue) before a new decision.

<a id="portable-checks"></a>

## Portable builds and user guides · 2026-12-31

The owner requested a portable application after M49. [D06](DECISIONS.md#portable-distribution-after-m49) records the scope. The 53-phase baseline ends at `929ca20`. This increment changes the package, command surface, documentation, MCP resources and maintenance path. It makes no new performance, live provider or long-run qualification claims.

- **Linux regression** — [Offline workflow](https://github.com/antigem/antigem_api_mock/actions/runs/52930373339) at `192da7c`, Ubuntu 22.04 x86-64, Rust 1.97.0, Node 24.24.0 and pnpm 11.3.0. Ran `checks/offline.sh`, `OBSERVE=1 bash checks/studio.sh`, `checks/packages.sh` and `checks/sdk.sh` with the prepared dependencies. Both feature profiles passed formatting, Clippy and 175 Rust tests in total. The original and new browser paths, isolation checks, reproducible archives and pinned Python and TypeScript client sets passed. The 60 network verdicts counted 7,837 scoped connections and zero outside attempts.
- **Portable matrix** — [Initial job records](https://github.com/antigem/antigem_api_mock/actions/runs/52929498044) and [bundle rehearsal](https://github.com/antigem/antigem_api_mock/actions/runs/52931112490) at `d5ecbf5`. Ran the standalone application on Ubuntu 22.04 x64 and ARM64, macOS 15 on Intel and Apple silicon, and Windows Server 2025 x64. The first Linux x64 run passed the application tests but failed collecting notices. The repeat included the Python fix and produced the notices. Cross-compiled Android ARM64 with the NDK and checked the AArch64 ELF and Android interpreter. The second macOS 15 ARM64 job was cancelled in the queue. The [macOS 26 follow-up](https://github.com/antigem/antigem_api_mock/actions/runs/52933093247) at `e9f3550` used the same source files, ran the Apple silicon executable, combined it with the five completed targets and verified all six SHA-256 entries plus the notices. The workflow now uses macOS 26 on ARM64. Publication was excluded from the rehearsals.
- **Standalone checks** — [Distribution smoke tests](checks/distribution.py) run outside the source directory, with updates blocked. Compared 81 Markdown pages and 47 sample files, read and rejected MCP paths, validated rules, replayed the join and suite, loaded embedded assets and checked the greeting, 429, retry, opt-out, denial and cleanup. The CLI selects the owner or test credential according to the route. The Solid-only audit measured 158,190 initial and 323,181 total asset bytes.
- **Manual verification on Linux** — Exercised both MCP revisions in a loopback-only namespace. Each returned three pages of resources and all 81 Markdown files matched byte for byte. Ran the guide's Python example, complete and interrupted streams, explanation and request inspection. A separate isolated run with notifications enabled saw the first local reply while a failed GitHub connection was recorded in the update cache. No public endpoint was reachable. Chromium captured ten screenshots with synthetic examples, including a narrow viewport.
- **Updater** — Tested numeric stable-version selection, stale or duplicate metadata, unexpected destinations, missing digests, truncation, extra bytes, tampering, error backoff and replacement of a disposable Unix test executable. [Browser test](studio/updates.mjs) used an isolated fake cache to exercise the notice, dismissal, restart, denied opt-in and persistent disable. [Channel tests](checks/channel.py) exercised bootstrap, version increases, refusals and missing or unexpected assets. Initial tests exposed an ambiguous page name, a bad duplicate-asset fixture and a Python runtime import on Linux. Corrected each before repeating the affected checks.
- **Scope and recovery** — No live release, signing, automatic upgrade from a public asset or on-phone test. Releases trust GitHub HTTPS metadata and asset digests. Windows omits Unix-only persistent stores. See [updates](docs/updates.md) for recovery, limitations and the release trigger. The M49 candidate record remains historical.

<a id="chat-checks"></a>

## Personal Studio, first chat and phone access · 2026-12-31

Release maintenance for [D07](DECISIONS.md#personal-studio-and-phone-testing) starts at `c114943`. It preserves the separate 0.1.0 qualification. The [portable rehearsal and Linux regression](https://github.com/antigem/antigem_api_mock/actions/runs/52939840923) at `4e4f74a` uses the v0.1.1 runtime and assets. Subsequent work expands the handbook, screenshots and test cases. The main release job builds the final embedded pages again.

- **Regression** — [Linux job](https://github.com/antigem/antigem_api_mock/actions/runs/52939840923/job/163903033263), Ubuntu 22.04 x86-64 with Rust 1.97.0, Node 24.24.0 and pnpm 11.3.0. Ran the offline, Studio with observation, package and SDK scripts. The two Rust feature configurations reported 175 passing test executions in total. The isolated HTTP regressions, workspace checks, reproducible developer archives, SDK clients, 13 browser widths and 21 screens passed. The Studio build audit reported 331,958 bytes across local assets.
- **First project** — [Browser walkthrough](studio/first-run.mjs) with Playwright and Chromium in an isolated Linux namespace. Opened a fresh `ui` session without a file, sent Hello and a 429/retry pair, then created a model, restricted a key, tested a forbidden model and activated a custom reply. Verified exact-case misses, lock and reload. Repeated locally with export, shutdown and restart using the two downloaded files. Captured the illustrated steps without displaying the generated key. Ran the printed command sequence, plain and streaming curl requests and the Python sample against synthetic data.
- **Session checks** — [Standalone tests](checks/distribution.py) in a fresh home with updates disabled. Exercised automatic and named handoffs, ambiguous sessions, origin and mixed-credential rejection, private file modes, explicit login, CLI messages and graceful cleanup. Recheck the reviewed docs and examples byte for byte in the distributed executable. Use a private machine for automatic login.
- **Phone** — [Network exercise](checks/lan.py) in a separate disposable Linux network namespace with test source and destination addresses. Confirmed default isolation, discovery under a model-limited key, chat and private Studio. Repeated locally with plain chat, streaming and a synthetic tool offer. Wrong Host, unrelated origin, nonprivate source, invalid key and owner routes failed. The browser generated the private base URL. These tests simulate the network path. They do not run an Android app.
- **Delivery** — [Installer checks](checks/installer.py) use local fixtures for all six downloads, a pinned version and a custom location. Reject an incompatible system, invalid sums, an interrupted transfer, corrupt bytes and a link at the destination. Preserve the previous executable on verification failures. The [release workflow](.github/workflows/release.yml) checks the exact platform set, verifies checksums and exercises a fresh installation after publication.
- **Limits and recovery** — No real provider requests, paid usage, physical device test, code signing or public network deployment. The Android check is a cross-build and ELF inspection. Use loopback and `--require-key` for shared hosts. Keep reviewed exports before switching versions. See the [handoff](progress.md#chat-handoff) for recovery.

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

<a id="plan-002"></a>

## PLAN-002 · 2026-12-31 · Service expansion study and roadmap

[Handoff](progress.md#service-handoff) · [Owner direction](DECISIONS.md#service-project-direction) · [Study](research/service-study.md) · [Expected cases](docs/service-scenarios.md#cases)

**Scope** — Planning only against `32d2e04` on Linux x86-64. Review primary references and existing implementation boundaries. No target, feature, runtime test, live integration or distribution is accepted by this entry.

**Planning checks** — The study links 31 distinct external references. Read published material for the design comparison. No external source was installed or used as a compatibility test. `python3 -B checks/review.py` passed on 86 pages, 93 ordered phases, 279 tasks, 186 gates, 14 service cases, 338 provider IDs, 29 routes and 57 prior source pins. The first in-progress check identified the missing anchor for this record. Added the handoff and evidence, then repeated the check. `git ls-files '*.md' | LC_ALL=C sort | diff -u release/documents.txt -` matched all 87 handbook entries including the release package page. `git diff --cached --check` passed.

**Independent review** — In temporary copies of the staged documentation, the ledger audit rejected a repeated task, wrong predecessor anchor, wrong denominator, premature exit, duplicate service case and missing page. Checked table widths, closed fences, unchanged original checklists and V01–V12 and L01–L08 counts. Sorting the two eligible 500-cent records by ID gives p1 then p2 for S02. The S06 total is 1,400 × 0.8 = 1,120 cents. The intentional S11 mismatch differs by one cent. These are expected values only. All 40 implementation phases remain open.

<a id="run-m50"></a>

## RUN-M50 · 2026-12-31 · Opt-in service plans and scoped MCP operator

**Target** — Linux x86-64, Rust 1.97.0, Node 26.8.1, pnpm 11.3.0 and Python 3.14. [M50](phases/08-services.md#m50) follows [PLAN-002](#plan-002) at `bd3172c`. See the [service guide](docs/services.md) and [decision](DECISIONS.md#m50). Tests use a synthetic inventory, an empty model catalog and disposable loopback listeners.

**Focused checks** — Built with `cargo build --locked --offline -p antigem-mock` and checked the debug server using `python3 -B checks/services.py target/debug/antigem-mock` and `node checks/mcp-client/services.mjs target/debug/antigem-mock` in an isolated network namespace with strace. The extended Python pass counted 350 scoped connections. The independent MCP client 2.6.0 counted 17. Both had zero outside attempts. Compared exact response bytes, stale review refusal, scope denial, a truncated upload, loss after commit, restore, 256 run reservations plus an overflow refusal, 32 retained decisions, v1 rollback and separate provider access.

**Cumulative checks** — `bash checks/offline.sh` passed 80 minimal and 97 full Rust test executions with no failures or skips, CLI checks, all earlier loopback regressions, standalone distribution, D04 at 331,958 bytes, 145 locked packages, network controls, LAN and isolated worker tests. Full executable SHA-256 `060ea5a8991652ea06b3c3c1d08b4e60e000b5fd610224feb5c9191b64c99c07`. The isolated M50 checks repeated the two connection counts with typed integer versus string POST, rejected null, array and sentinel values, duplicate keys, read-only operator denial and instance pinning. M41 and M42 passed on 45 and 119 scoped connections. Ran the guide from a fresh directory and observed the exact item and expected 404 on eight scoped connections.

**Independent regressions** — `bash checks/sdk.sh <pinned-module-directory>` passed on 177 and 159 scoped connections. Three client sets, seven wire requests each, four API families and four negative controls. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed on Chromium 156.0.8078.4 across 13 widths, 21 screens, two-operator conflicts, M41/M42 and observed L03–L05. The initial preflight found a missing Rust package and an interrupted rebuild. Prepared the locked Cargo cache and missing frozen pnpm test dependencies without install scripts, checked 31 test wheel hashes and reran in isolation.

**Accepted** — `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 twice with 135 and 11,198 scoped connections in their observed passes. L03 settled at 12 handles, L05 completed 10,000 turns with ten reports per pass. Zero unauthorized destinations. No shared long-duration scheduling change or new L08 qualification claim. Reviewed the document manifest and staged whitespace again after recording the results. M50.1–M50.3, M50.T and M50.E passed for this scope.

**Recovery** — Withhold a failed revision, inspect the active service list and restore the previous one or restart the original AI profile. No changes to saved project data, real providers, model spend, publication or remote user projects.

<a id="run-m50a"></a>

## RUN-M50A · 2026-12-31 · Save portable service files and review agent edits

**Target** — Linux x86-64, prior commit `3f49c34`, Rust 1.97.0, Node 26.8.1, Python 3.14 and pnpm 11.3.0. [Phase](phases/08-services.md#m50a) · [Decision](DECISIONS.md#m50a) · [Guide](docs/service-files.md).

**Focused checks** — `cargo build --offline --locked -p antigem-mock` and isolated `python3 -B checks/service_files.py target/debug/antigem-mock` with `node checks/mcp-client/services.mjs target/debug/antigem-mock`. The first starter failed because the generic secret screen classified every leading slash as a local path. Handled the slash only for declared route and request targets and repeated the suite. The first Clippy check also identified a repeated enum prefix. Added typed capability discovery and checked the revised interface.

A local Git clone reproduced the selected tree byte for byte. Renamed a service and saved request atomically. Two concurrent writers produced one success. Killed a real 64-edit writer during staging, recovered the prior view, simulated both directory move boundaries and discarded the response of a successful save. Recovered a complete pending draft in its own slot. Rejected unsupported versions, changed contents, extra files, executable inputs, links, missing references, duplicate IDs and secret markers. The independent reader and writer clients verified separate permissions, preview, receipt, conflict and clone. The guide and deliberate expectation mismatch ran with zero network connections.

**Accepted** — `bash checks/offline.sh` passed 80 minimal and 97 full Rust test executions, CLI, distribution, isolated protocol and worker suites, D04 and the prior M41/M42 checks. Linux full executable SHA-256 `393093031463748b3ed99c860b902841b0949a2a90bbb322afeba8493d0f4e55`. The M50, M50A and operator exercises observed 350, 15 and 46 scoped connections respectively. Reopened the copy from MCP, activated the renamed service after preview and compared its HTTP result. `bash checks/sdk.sh <pinned-module-directory>` passed with 177 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed including observed L03–L05. No outside attempts or provider spend. Project-file operations are separate from the conversation ledger, virtual scheduler and generator. No new long-run performance claim.

**Limits and recovery** — [File contract](docs/service-files.md#format-and-recovery) covers a trusted local Linux directory and cooperating writers. No live Git service, automatic activation, executable import, saved application rows or publication. Restore the prior tree and retain uncertain drafts using `project_recover`. Preserve a damaged tree and restore an independently validated checkout to a fresh slot. Version v1 accepts no migration steps.

<a id="run-m51"></a>

## RUN-M51 · 2026-12-31 · Route typed HTTP requests and inspect selectors

**Target** — Linux x86-64, baseline `bbb56bf`, Rust 1.97.0, Node 26.8.1, pnpm 11.3.0, Python 3.14. [Phase](phases/08-services.md#m51) · [Decision](DECISIONS.md#m51) · [Profile matrix](docs/service-http.md#routing-matrix).

**Focused checks** — The isolated [Python peer](checks/service_http.py) measured 78 scoped connections and the [independent MCP client](checks/mcp-client/services.mjs) measured 56, with zero outside attempts. Compared reviewed and received bytes for Unicode form data, ordered filters, typed IDs, headers and cookies. Exercised GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS, explicit and fallback HEAD, authorization, missing values, false, zero, array traversal, repeated parameters, body lengths 65,535–65,537, 127–129 form fields, invalid framing, cancellation of five partial uploads, follow-up success, drain and restore. Rejected collisions, reserved paths, bad escapes and unsupported formats. Compared a masked field change, stored an expected form response and ran it through MCP. Verified the two JSON snippets in the guide against a local server on seven scoped connections.

**Accepted** — The full executable SHA-256 was `fd0c2fa49e11ed7b1441963c5e5f6b01a0ca6075b597efa6f57e0654de77364f`. `bash checks/offline.sh` passed 80 minimal and 97 full Rust test executions, all earlier wire cases, D04, distribution and isolation checks. `bash checks/sdk.sh <pinned-module-directory>` passed with 178 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed including L03–L05. `bash checks/large.sh` and `bash checks/conversations.sh` passed both passes of L01–L07, observing 135 and 11,199 scoped connections and no unauthorized destinations. No live provider traffic or spend.

**Scope and recovery** — Local Linux profile with a declared header and cookie subset. No database filtering, multipart or general authentication policy yet. Drain, remove the affected service or restore a reviewed revision. Preserve v1 files and use bbb56bf for the previous server.

<a id="run-m51a"></a>

## RUN-M51A · 2026-12-31 · Separate application login and host grants

**Target** — Linux x86-64, baseline `9246bd4`, Rust 1.97.0, Python 3.14, Node 26.8.1, pnpm 11.3.0. [Phase](phases/08-services.md#m51a) · [Policy](docs/service-identities.md) · [Decision](DECISIONS.md#m51a).

**Focused checks** — Isolated `python3 -B checks/service_identities.py target/debug/antigem-mock` exercised S05 with 118 scoped connections. Checked anonymous, Basic, API key, bearer and cookie, challenge, mixed credentials, different host key, issuer context, audience, scope, deny-role precedence, path ownership, 4,999 and 5,000 ms access boundaries, exact refresh and provisioning expiry, 429 and recovery. Raced two refreshes, discarded a rotated response after observing status, interrupted logout before a complete body, revoked credentials and restored a revision. Verified rejected owner and model access, one-use handoff and no generated secret in stored projects or history. `node checks/mcp-client/services.mjs target/debug/antigem-mock` used 74 scoped connections for independent client checks including claims preview, a forbidden tenant, protected grant operations and unavailable credential reveal. No outside connection attempts.

**Accepted** — The first full suite timed out at the MCP reader. The client subscribed after fixture I/O and could miss startup. Forced early readiness reproduced the timeout, then passed after moving subscription ahead of that read. The repeated `bash checks/offline.sh` passed all 177 Rust test executions, the independent MCP peer, wire, isolation, distribution and D04 gates at 331,975 bytes. The full executable SHA-256 was `38493a50f66e616578e15e4439af33fa7fecbeafa7fc27e7640c0f71ee2a4d0d`. The identity guide ran on nine scoped connections. `bash checks/sdk.sh <pinned-module-directory>` passed with 176 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed including L03–L05. `bash checks/large.sh` and `bash checks/conversations.sh` passed L01–L07 twice with 135 and 11,202 scoped connections respectively. Zero outside attempts or provider spend.

**Scope and recovery** — Linux loopback synthetic identity only. Opaque test credentials have no JWT, provider or ownership authority. No saved login sessions. Revoke a handle or all grants for a service, drain the profile or return to 9246bd4 with the original v2 document.

<a id="run-m51b"></a>

## RUN-M51B · 2026-12-31 · Stream and validate private attachment batches

**Target** — Linux x86-64, `ace3aaa`, Rust 1.97.0, Python 3.14, Node 26.8.1 and pnpm 11.3.0. [Phase](phases/08-services.md#m51b) · [Decision](DECISIONS.md#m51b) · [Limits](docs/service-uploads.md#parser-and-storage-limits).

**Inventory** — The locked cache supplied PNG 0.18.1, jpeg-decoder 0.3.2 and six transitive packages. Reviewed MIT alternatives and the full [153-package inventory](release/dependencies.tsv). `python3 -B checks/dependencies.py` and the notice collector in `release/package.py` succeeded. Cargo.lock SHA-256 `d46346120aa951b175ec3e1af034728be6dd7cb5851b211c001cfc5285ca22c0`. The JPEG input is a generated 24 × 16 single-color frame using the local ffmpeg test utility. The PNG is the existing [reviewed chart](fixtures/media/SHA256SUMS).

**Focused checks** — `python3 -B checks/service_uploads.py target/debug/antigem-mock` passed S04 with 92 scoped connections. `node checks/mcp-client/services.mjs target/debug/antigem-mock` passed on 95, including the reviewed portable fixture, saved expectation, fresh clone and scoped purge. The handbook example passed with seven connections. Independent namespace and syscall observation saw no other destinations. Checked real three-byte HTTP chunks, order and digests, image dimensions, malformed sources, oversized pixel counts, MIME mismatches, duplicate and unsafe filenames, base64, key and application scope, replacement, masked decisions, partial uploads, lost replies, conflict, quota release and restart. During review, changed operation-derived references to per-upload random handles. Repeated the same operation after expiry and verified that the old handles could not fetch the new data.

**Accepted** — The initial offline run rejected a stale embedded decision page after the sources changed during compilation. Held the pages fixed and repeated `bash checks/offline.sh`. All 177 Rust test executions, wire, distribution, D04 and isolation checks passed. Verified embedded decision and evidence bytes before appending the final record. Full executable SHA-256 `b93541ab06639c3e6908e3c5b106dd47be35fb319addf800355967359899b886`. With the same runtime sources and earlier embedded records, `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed including L01–L07. The SDK passes observed 177 and 159 connections, the large and conversation passes 135 and 11,198. No unauthorized traffic or spend.

**Scope and recovery** — Trusted Linux loopback. PNG and JPEG dimensions are checked by decoding. PDF recognition is by signature only. Files are temporary and excluded from project exports. Use the receipt before resending, purge the run or return to ace3aaa and a reviewed route list without uploads.

<a id="run-m51c"></a>

## RUN-M51C · 2026-12-31 · Validate service contracts and review OpenAPI exchange

**Target** — Linux x86-64, baseline `5d7ef5e`, Rust 1.97.0, Python 3.14, Node 26.8.1 and pnpm 11.3.0. [Phase](phases/08-services.md#m51c) · [Decision](DECISIONS.md#m51c) · [Schema matrix](docs/service-contracts.md#supported-schema-subset).

**Focused checks** — `cargo test -p antigem-mock-core --offline --locked --lib validation::` passed both tests after correcting a module naming conflict and declaring the required property in the positive fixture. The existing core contract file was restored unchanged. The [independent HTTP client](checks/service_contracts.py) verified S03, conditional and cross-field errors, missing and explicit null values, defaults, integer conversion, literal collection and identity checks, localization, ordering, fail-fast, output refusal, intentional negative fixture and zero committed files on rejection. An authenticated upload interrupted during import left the active revision unchanged. A hand-authored quantity 11 failed at maximum 10, passed when changed to 20 and failed again after restore. The [MCP client](checks/mcp-client/services.mjs) reviewed an inert project, verified expected field issues, round-tripped supported OpenAPI input and generated draft boundary cases on 111 scoped connections.

**Accepted** — The full executable SHA-256 was `611bf9ebdc4046d4b13009a445fde1bc5aa0f0a736e1f7ed76af4eeff854fef9`. The handbook example matched on seven isolated connections. `bash checks/offline.sh` passed 181 Rust executions with zero failures or skips, all wire cases, distribution, isolation and D04. The HTTP contract and operator cases observed 77 and 111 scoped connections. `bash checks/sdk.sh <pinned-module-directory>` passed with 177 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed with observed L03–L05. No changes to shared streaming, generation, conversation storage or scheduling. Zero unauthorized connections or spend.

**Scope and recovery** — Linux loopback. Typed exchange covers a declared OpenAPI 3.1 example subset. Standalone event validation does not establish a socket transport claim. Inspect diagnostics, restore the previous service revision and rerun independent cases. Keep the original OpenAPI document and the prior 5d7ef5e checkout.

<a id="run-m51d"></a>

## RUN-M51D · 2026-12-31 · Select conditional replies and schedule HTTP faults

**Target** — Linux x86-64, baseline `64553b1`, Rust 1.97.0, Python 3.14, Node 26.8.1 and pnpm 11.3.0. [Phase](phases/08-services.md#m51d) · [Decision](DECISIONS.md#m51d) · [Delivery limits](docs/service-behavior.md#timing-failure-and-recovery).

**Focused checks** — The isolated [Python consumer](checks/service_behavior.py) passed on 93 scoped connections. Changed a filter, tag, header, nested value, application claim and attachment separately. Tested status binding, header refusal, guard short-circuiting, capture, conditional omission, independent attempts, a 429 followed by success, cache hits, HEAD and 204, JSON, text, binary, multipart, arrays and independent SSE and NDJSON readers. Compared the interrupt after five bytes, cancellation before headers and after the first frame, a revoked key, timeout and dropped connection. Verified a complete reply after removing the fault. The same eight weighted outcomes repeated from the same seed. [MCP](checks/mcp-client/services.mjs) ran on 117 connections with a two-sample comparison, first differing byte, quoted project and fresh reopen. No outside attempts.

**Accepted** — A virtual-clock extension initially mistook an earlier rejected request for an active delivery. Selected records with a delivery, then verified 49 ms pending, completion at 50 ms and the previous branch as an input. The final `bash checks/offline.sh` passed 181 Rust test executions, distribution, isolation, D04, the new Python cases on 115 connections, the operator on 117 and the earlier regressions. The full executable SHA-256 was `baa88c0c6a3d026e3a1852f3b774058ff56e8f254eee4b14d984c117e08e2ae6`. The guide passed on eight scoped connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and two passes of L01–L07. SDK, large and conversation observation counted 178 and 159, 135 and 11,203 scoped connections respectively. No unauthorized traffic or actual provider spend.

**Scope and recovery** — Local synthetic HTTP only. Offered bytes are a producer observation. Sequence history resets on revision changes. Remove a delivery override, reactivate and compare the same seed and input. Drain or restore the service, or return to 64553b1.

<a id="run-m52"></a>

## RUN-M52 · 2026-12-31 · Persist local application records and test atomic checkout

**Target** — Linux x86-64, baseline `aa65822`, Rust 1.97.0, Python 3.14, Node 26.8.1 and pnpm 11.3.0. [Phase](phases/08-services.md#m52) · [Decision](DECISIONS.md#m52) · [Store guide](docs/service-data.md).

**Focused checks** — The [independent data client](checks/service_data.py) exercised S01, S02, S06 and S07 on 163 scoped connections with no external attempts. Checked form creation, restart, PUT versus PATCH, DELETE, typed filtering, stable ties, aggregate and field privacy, stale cursors, conditional writes, protected subjects, foreign keys, rollback, one of two competing buyers, expiry at exactly 500 ms, cross-tenant quota isolation, snapshot and fork, reset and a second writer refusal. Checked memory and seeded modes separately. After killing the server, an independent read-only SQLite inspection found one order at 1,120 cents, one receipt, one event and both inventory counts at zero. Reordered JSON input returned the same order. A conflicting retry failed. Project files were unchanged.

A local edit initially removed part of the new write handler during normalization work. Restored the transaction code and repeated the focused suite. A first authenticated test sent two credential sources. Corrected the client to supply only the intended host header and application proof. [Operator checks](checks/mcp-client/services.mjs) on 140 scoped connections verified starter creation, reviewed activation, a rolled-back preview, a committed write, matching HTTP GET and ETag, reset and stale reset denial. The guide passed in an empty directory with 12 scoped connections and the same product across two process lifetimes.

**Accepted** — Full executable SHA-256 `104ae0348e398e6636454de204caf989cbe8e70ca5d6679807e59a3cf44ccf4e`. `bash checks/offline.sh` passed all 181 Rust test executions, distribution, D04, isolation, wire tests and the database and management exercises. The optimized executable reproduced the handbook restart. `bash checks/sdk.sh <pinned-module-directory>` passed with 176 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed with observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice with 11,202 scoped connections in the audit. No shared generator or L08 workload change, provider spend or outside attempts.

**Scope and recovery** — Local synthetic records use bounded per-run SQLite images. The application serves a declared generated REST subset. Store layouts are pinned. No automatic Git replication or real payment. Reconcile an uncertain write using its idempotency key. Fork a snapshot into an unused run or preserve the private database before returning to aa65822, which has no record store.

<a id="run-m52a"></a>

## RUN-M52A · 2026-12-31 · Design service projects and delegate operator tasks

**Target** — Linux x86-64, baseline `03f5c76`, Rust 1.97.0, Python 3.14, pnpm 11.3.0, Node 26.8.1 and Chromium 156.0.8078.4. [Phase](phases/08-services.md#m52a) · [Decision](DECISIONS.md#m52a) · [Operator guide](docs/api-studio.md).

**Focused checks** — `python3 -B checks/service_operators.py target/debug/antigem-mock` and `node checks/mcp-client/services.mjs target/debug/antigem-mock` passed in isolated loopback. Exercised stale edits, digest changes, a single approved activation, a revoked midstream lease, four immutable bytes followed by owner takeover, one terminal outcome per item, rejection, cancellation, and a captured response replayed as a saved test. Uploaded instructions had no effect on grants. A named MCP client matched CLI review and the independent quote response. Unavailable export and secret operations, exhaustion and reuse of a revoked grant generation failed.

**Browser** — The initial harness assumed the chat inspector was active. Added the service-mode readiness check. A bodyless GET with an explicitly supplied JSON type reached the JSON decoder. Accepted absent bodies on GET, HEAD and OPTIONS while retaining encoding checks. The repeated [keyboard exercise](studio/services.mjs) passed the pricing example, comparison, edits, undo, approval invalidation, concurrent owners, file save, grant revocation, live edit, export, replay and rollback. Inspected local screenshots and narrow layout. No external client, live assistant inference or real data used.

**Accepted** — The first project-switch extension ran on an older debug executable without the stop control. Verified that the new bundle contained it and repeated on the current build. Full executable SHA-256 `c8eb240918062648f5e04c56f57f34add4592b60f4c0f55ab711aa5e1ac1f881`. `bash checks/offline.sh` passed 181 Rust test executions, isolated wire, distribution, previous profiles and the delegate suites. D04 checked the pnpm graph, 150,733 initial bytes, 14 lazy views and 380,924 embedded bytes. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed 22 screens at 13 widths, API Studio keyboard, automatic launch, source preservation, project switch, database access and L03–L05. `bash checks/sdk.sh <pinned-module-directory>`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with 177 and 159, 135 and 11,199 scoped connections respectively. No outside attempts or provider spend.

**Scope and recovery** — Linux loopback with trusted launcher. Manual edits are limited to synthetic text. Review the source for advanced controls. The named grants cannot constrain an actor that already controls the host or private handoff. Revoke the grant, claim or cancel held replies and restore the prior project. Source recovery is 03f5c76. Activation and file editing are separate.

<a id="run-m52b"></a>

## RUN-M52B · 2026-12-31 · Edit tables and recover private database copies

**Target** — Linux x86-64, baseline `bcc554f`, Rust 1.97.0, Python 3.14, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/08-services.md#m52b) · [Decision](DECISIONS.md#m52b) · [Recovery guide](docs/database-studio.md#backups-moves-and-schema-recovery).

**Focused checks** — `cargo test --locked --offline -p antigem-mock --lib process_loss_at_migration_boundaries` terminated a child at begin, after writing the dataset, before commit and after commit. Reopening in a new process preserved the original layout before commit and recovered version 2 afterward. Checked linked PNG bytes and pending job in both versions. [S14 recovery](checks/service_recovery.py) on isolated loopback measured 140 scoped connections, 2,371 bytes for its private backup and 36,864 SQLite bytes across its two independent test stores. Exercised renamed fields with links, indexed queries, actor-owned cascade, mapping, retention, selected seeds, stale preview, interrupted jobs, earlier-version copy, duplicate receipt, corrupt backup and purge. A [real 128 KiB full volume](checks/service_full_disk.py) refused a write, preserved the old row, and accepted a new committed update after space was restored. Verified it after restart. The focused network observer recorded 18 scoped connections.

**Clients** — [Independent MCP](checks/mcp-client/services.mjs) with job, seed, grant and migration cases ran on 195 scoped connections. [Browser exercise](studio/database.mjs) verified row review, one selected record without a hidden field, snapshot comparison, private restore, jobs, calculated stock value, field mapping, aggregate, schema migration and read-only restart. All data was synthetic.

**Accepted** — Full executable SHA-256 `bf633d83d4e356c59811a4cd1861f169cc71fdf63934474ed31d675e9f23b3a4`. `bash checks/offline.sh` passed 182 Rust test executions, S01 and S14, real full-volume, distribution, isolation and protocol suites. D04 measured 151,831 initial and 404,751 total bytes. The original saved-shop guide passed again. `bash checks/sdk.sh <pinned-module-directory>` passed with 177 and 159 scoped connections. `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` passed including database migration, read-only restart and observed L03–L05. `bash checks/conversations.sh` passed L05–L07 twice with 11,198 observed scoped connections. No outside attempts or live effects.

**Scope and recovery** — Single trusted local Linux host. Restore requires a matching portable definition and a fresh run. Database format 2 follows the first approved migration. Earlier binaries cannot open it. Preserve the private backup and original source, restore to an independent copy and verify the receipt and asset counts. Prior source bcc554f requires a format 1 store.

<a id="run-m53"></a>

## RUN-M53 · 2026-12-31 · Serve scoped WebSocket rooms and replay retained events

**Target** — Linux x86-64, baseline `75955da`, Rust 1.97.0, Node 26.8.1, Python 3.14, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/08-services.md#m53) · [Decision](DECISIONS.md#m53) · [Limits](docs/service-sockets.md#delivery-and-reconnect).

**Focused checks** — The [raw headless reader](checks/service_sockets.py) passed on 54 scoped connections, including S08, origin, protocol, grants, room isolation, fragmented binary, rejection, duplicate publication, held edit, loss, duplication, reordering, stalled acknowledgments, cancellation, resume, stale cursor, heartbeat, expiry and close. The [operator reader](checks/mcp-client/services.mjs) used 212 scoped connections, comparing the event ID and replaced data on an independently framed socket. The Python websockets 17.4 client passed negotiation, fragmented input and delivery on nine connections. A locked, offline server-only build without realtime refused socket activation and preserved HTTP preview on eight scoped connections. All observations used disposable namespaces. No outside attempts.

The initial socket sample used a selector name reserved by the shared matcher. Exposed the approved application field through vars.message. Corrected a test helper that confused an HTTP status and a close code. The first browser test requested a second page in a single-page context. Repeated with a separate context. [Chromium](studio/sockets.mjs) passed the room editor, negotiated protocol, binary echo, held replacement, reconnect before acknowledgment, application replay, revocation, explicit close and narrow layouts. No public endpoint, provider access or application payload in the timeline.

**Accepted** — The expanded raw test added 32 simultaneous peers, rejected the 33rd, compared every broadcast ID and verified cleanup. The Python handbook example passed on eight scoped connections. Full executable SHA-256 `d534f9faf104a4a8f6cc0988199fb229186028f2b26b0b73a71862228c53a129`. `bash checks/offline.sh` passed 182 Rust test executions, isolation, distribution, M41, M53 and D04 at 414,846 embedded bytes. The full M53 raw test observed 174 scoped connections including status polling. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed, covering the declared clients, browser, observed L03–L05 and two passes of L01–L07. SDK, large and conversation observations counted 186 and 159, 135 and 11,202 scoped connections. No outside attempts or provider spend.

**Scope and recovery** — Local realtime-enabled profiles only. Initial JSON application envelope, byte echo, text fixtures and absolute local browser origin. No Socket.IO claim. Drain sockets or return to the previous service profile. Reconnect within retention or refresh state explicitly on a stale cursor. Prior source 75955da.

<a id="run-m54"></a>

## RUN-M54 · 2026-12-31 · Send test requests and inspect WebSocket messages

**Target** — Linux x86-64, source baseline `992503f`, Rust 1.97.0, Node 26.8.1, Python 3.14, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m54) · [Decision](DECISIONS.md#m54) · [Client](docs/api-client.md).

**Focused checks** — Locked offline CLI builds with server only and with studio,realtime passed the [independent local peer](checks/service_client.py) on 169 and 209 scoped connections respectively. The observer found zero outside attempts. The test compared all seven methods, encoded variables, repeated query, headers and form fields, application credentials, cookies, multipart, original binary bytes, partial and malformed bodies, a three-part stream, 256 KiB truncation, timeouts, loss after POST without retry, cancellation, origin denial, masked reflection, private clear and service continuity. Tested single-use approval, replacement, revocation and live socket shutdown. The socket build recovered the same unacknowledged event, matched binary and JSON, and rejected an incorrect expectation. The server-only build refused socket commands.

**Clients** — [Independent management MCP](checks/mcp-client/services.mjs) passed discovery, read-only refusal, HTTP byte comparison, scoped history, clear, socket commands and message assertions on 250 scoped connections. [Studio](studio/client.mjs) matched a separately implemented Node peer. It inspected the generated path, compared responses, sent cookies, files and forms, showed inert HTML and canceled a live stream. The first browser pass found an ambiguous selector for request and response headers. Scoped those checks to their respective panels. Repeated on the embedded app including socket filtering, pause, binary, resume and widths down to 320 px.

Review found that composing a generated route manually dropped the slash before the database mount. Stopped the first offline run at full-build lint and changed Studio to use the existing server-reported routes. Repeated the browser exercise with an actual SQLite project. It retrieved three seeded products, selected the item PATCH path and omitted disabled order deletion.

**Accepted** — Full executable SHA-256 `59d89d48e3a4bf8cf922bc141e4869811b8de1b185d49aa3d7f6e5a71b86aa10`. The three handbook commands passed against the inventory service with 11 scoped connections. `bash checks/offline.sh` passed 182 Rust test executions, isolated clients, distribution checks, existing service cases and D04 with 153,371 initial and 445,805 total bytes. M54 observed 199 scoped connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed. Covered the declared clients, 13 viewport widths, 23 screens, observed L03–L05 and paired L01–L07. The SDK, large and conversation observers counted 186 and 159, 135 and 11,203 scoped connections. Zero outside attempts or real spend.

**Scope and recovery** — Local HTTP/1.1 and optional realtime only. One extra disposable peer can be pinned for the owner. Response retention is private and bounded. No external project or provider access. Clear the client, verify any uncertain mutation by receipt and restart without the peer flag. Prior source 992503f.

<a id="run-m54a"></a>

## RUN-M54A · 2026-12-31 · Run portable collections with isolated identities and receipt recovery

**Target** — Linux x86-64, baseline `17f705c`, Rust 1.97.0, Node 26.8.1, Python 3.14, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m54a) · [Decision](DECISIONS.md#m54a) · [Handbook](docs/collections.md).

**Focused checks** — The [process and wire tests](checks/service_collections.py) passed on studio,realtime and server-only offline builds with 653 and 645 independently observed scoped connections. S01 created from a form, restarted, forked and exercised GET, PATCH, PUT, DELETE and 404 in two environments. Verified absence after restart for memory and seeded copies. S05 tested expiry, rotation, denied ownership, cookie isolation across overlapping sessions, logout and stale handle and capture refusal. S11 expected 1,121, observed 1,120 and passed after correction on a new fork. Verified the source run stayed unchanged, one order after an interrupted checkout, no recovery for a missing receipt, stale checkpoint denial, bounded loops, CSV and JSON ordering, SSE extraction and checked file reuse on a new instance.

The first expiry test discarded a cookie-authenticated read and expected its pre-expiry result after advancing time. The resumed read was correctly reissued and returned 401. Moved the interruption to the read intended to exercise expiry. Preserved the earlier successful cookie observation. Strengthened loop membership checks and raw, multipart and binary screening. The CSV parser unit covered quoted and empty cells and malformed input.

**Clients** — [Management MCP](checks/mcp-client/services.mjs) tested discovery, rejected stale revisions and missing authority, read resumption, selected rows, comparison and export with 279 scoped connections. [Chromium](studio/collections.mjs) checked the two-row checkout, receipt recovery, 12 passed steps, selective rerun, wrong expected status, environment restore without a binding, project version 2, file import refusal and HTTP request reuse down to 320 px. All traffic used private synthetic instances.

**Accepted** — Full executable SHA-256 `5052cc5b810e30e899e3bd05655686adac235cef69cf82836fc18f592a11e7b0`. The handbook CLI returned the exact inventory definition using six scoped connections. `bash checks/offline.sh` passed 183 Rust test executions, independent peers, service cases, distribution and D04 with 153,996 initial and 473,020 total bytes. The full M54A wire exercise used 614 scoped connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed including observed L03–L05 and paired L01–L07. SDK, large and conversation observers measured 187 and 159, 135 and 11,204 scoped connections. No outside attempt or real spend.

**Scope and recovery** — One synthetic HTTP service per collection. Each test row starts from a seed or fork. Use keep_runs for deliberate retention. Private checkpoints and bindings end with the process. Cancel or abandon the job and inspect uncertain writes in the isolated copy. Restore the public collection from a reviewed file and rebind. Prior source 17f705c needs projects using the earlier single request format.

<a id="run-m54b"></a>

## RUN-M54B · 2026-12-31 · Review Postman, environment, cURL and OpenAPI conversions

**Target** — Linux x86-64, baseline `df14837`, Rust 1.97.0, cURL 8.22.0, Node 26.8.1, Python 3.14, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m54b) · [Decision](DECISIONS.md#m54b) · [Format matrix](docs/collection-exchange.md#version-and-conversion-matrix).

**Focused checks** — Independently retrieved the public [Postman v2.1.0 schema](https://schema.postman.com/collection/v2.1.0/collection.json) for research. Verified the 39,305-byte document against the recorded pin. In a fresh local network namespace, `python3 -B checks/service_exchange.py EXE EXPORTED_FILE` compared requests using an independent Python peer and a real cURL process with explicitly selected test arguments. `python3 -B checks/postman_schema.py PINNED_FILE examples/postman-collection.json EXPORTED_FILE` checked the source, export and invalid controls offline. This reader implements the assertion keywords in the pinned file. No Postman client, cloud or account was used. The studio,realtime run observed 221 scoped connections. A concurrent server-only invocation ended with signal 15 before reporting a result. A fresh serial build copied to an independent path passed the full exercise on 220 scoped connections.

**Review** — Repeated fields, exact quoted text, JSON charset, 256 binary byte values, multipart text, nested folders, auth inheritance, disabled script, missing variable, disabled shadowed credential, malformed input, file and shell denial, cancellation after one of three items, stale approval, rollback, source preservation and a real generated OpenAPI reservation were checked. [Management MCP](checks/mcp-client/services.mjs) verified discovery, denial, interruption, conversion, unchanged prior digest, script exclusion and rollback on 305 scoped connections after correcting a duplicate test variable name. [Chromium](studio/exchange.mjs) checked field changes, report and collection downloads, original text, cURL refusal and execution, reuse of prior draft and OpenAPI operation down to 320 px. The live service revision remained 1.

**Accepted** — Full executable SHA-256 `4937ae809a63faf1bd257173228ba469eaf320ee8bf5d9f17c2054359d4bf9f1`. `bash checks/offline.sh` passed 184 Rust test executions, conversion and operator checks, distribution and D04 at 154,173 initial and 483,233 total bytes. A separate schema and conversion pass on this executable observed 218 scoped connections. `bash checks/sdk.sh <pinned-module-directory>` passed on 186 and 159 scoped connections. The first cumulative browser run exposed a Database Studio test race. A delayed backup reproduced the old waiter accepting the preview field applied false. Changed the browser check to require a closed review and an actual success notice. Three delayed backup runs and a complete `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh` repeat passed on this same build including L03–L05. No outside attempts or real spend.

**Scope and recovery** — Explicit Postman 2.1.0 JSON, cURL data and OpenAPI 3.1 subsets. No script execution or active destination import. No claim of native Postman runtime compatibility. Cancel a staged change or restore the exact prior draft. Retain original source files separately. Prior source df14837.

<a id="run-m54c"></a>

## RUN-M54C · 2026-12-31 · Grant and revoke scoped test targets

**Target** — Linux x86-64, baseline `2a983f8`, Rust 1.97.0, rustls 0.23.49, tokio-rustls 0.26.4, OpenSSL 3.6.4, Python 3.14, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m54c) · [Decision](DECISIONS.md#m54c) · [Matrix](docs/client-targets.md#target-matrix).

**Dependency review** — The only added package is tokio-rustls 0.26.4 with MIT or Apache-2.0 terms. Compared the cached archive SHA-256 `1729aa945f29d91ba541258c8df89027d5792d85a8841fb65e8bf0f4ede4ef61` to the lock. Reviewed both shipped license files and regenerated the 154-package inventory. `release.package.notices()` returned 1,576,817 bytes. Kept the existing explicit ring provider, which rustls marks deprecated for its lack of post-quantum support. The target client uses its own CA store, verified name, explicit addresses and no resumption or ambient proxy.

**Focused checks** — [Independent HTTP and TLS exercise](checks/service_targets.py) with local ephemeral certificates observed 166 scoped connections on studio,realtime,development and 125 on server only. The observer and the forbidden server saw no off-target attempts. Checked startup permissions and links, independent host approval, replay and altered paths, rate and expiry, no send on a simulator miss, no HTTP request on CA or hostname failure, redacted reflection, one-use results, capture withdrawal, stalled connection cleanup, dropped write with one delivery, named operator revocation and global withdrawal. Corrected a test module alias and a TLS peer which initially closed without an explicit body length. The [ordinary client](checks/service_client.py) passed with and without realtime on 215 and 169 scoped connections, including denial of ungranted temporary peer capture.

**Clients** — [Independent operator](checks/mcp-client/services.mjs) observed 324 scoped connections including a human approval request, rejection of self-approval, CLI grant, byte comparison, one-use review and revocation. [Studio](studio/targets.mjs) passed request, approve, separate capture, path change, send, masked receipt, stalled transfer, stop and revoke across desktop and narrow screens. The real handbook profile with an assigned ephemeral port, CLI decision, one accepted GET and owner halt passed on 11 scoped connections. No external destination was contacted.

**Accepted** — Full executable SHA-256 `2bd65c0498a59b8037853251f649777c730a990bbe6db950ada6d2a90aa17a26`. The handbook exercise passed on this build. `bash checks/offline.sh` passed 184 Rust test executions, distribution, isolation, 154-package inventory and D04 with 154,274 initial and 494,662 total bytes. Target policy and management MCP traces counted 162 and 324 connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed, covering observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 187 and 159, 135 and 11,198 connections. No outside attempts or real spend.

**Scope and recovery** — The Linux x86-64 development client requires an explicit opt-in, pinned numeric address and private CA. Loopback TLS and local fixtures tested. No real development host or live interoperability claim. Revoke grants, inspect uncertain writes, then restart without target options. Prior source 2a983f8 lacks the profile and capture controls.

<a id="run-m54d"></a>

## RUN-M54D · 2026-12-31 · Design and run typed service workflows

**Target** — Linux x86-64, baseline `eb66f70`, Rust 1.97.0, Node 26.8.1, Python 3.14, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m54d) · [Decision](DECISIONS.md#m54d) · [Walkthrough](docs/service-flows.md#keyboard-walkthrough).

**Focused checks** — [Independent wire client](checks/service_flows.py) passed with server only and studio,realtime,development on 159 and 158 scoped connections. Verified generated handlers for six CRUD operations, seeded debugging without commit, validation, masked values, branch order, recursion and join refusal, type and resource conflicts, and cancellation inside a staged branch. S02 compared filtered cursor pages and rejected other scopes. S06 found a single 1,120-cent order, event group and receipt across a lost response and restart. S07 staged two simultaneous requests on one unit and returned one 201 and one 409. Canceled checkout, rejected payment, revoked identity and read-only cases left state unchanged. Verified an old in-flight price of 1,260 against a newly restored price of 1,120.

**Corrections** — Moved structural join checks ahead of reachability to identify a broken edge. The first payment refusal check waited on a paused clock. Changed the reader to verify two staged stock changes, advance virtual time and then assert rollback. A concurrent generic scaffold exercise ran against an older debug executable. Repeated all six operations after the build completed.

**Clients** — The [MCP reader](checks/mcp-client/services.mjs) generated a draft, edited pricing, stopped at save, canceled a live transaction and compared the resulting checked request with independent HTTP on 344 scoped connections. [Studio](studio/flows.mjs) passed keyboard navigation, node editing, undo, revision restore, breakpoints, masked inspection, real cancellation, a new product detail handler, JSON source comparison against the retained visual baseline and edit-log download. Checked layouts down to 320 px.

**Accepted** — Full executable SHA-256 `29890df2a3db15662bd7b5120deaebc7175f8d3dc4b9bf8ff3b303fee92157ee`. `bash checks/offline.sh` passed 184 Rust test executions, distribution, isolation and D04 at 155,168 initial and 527,227 total bytes. Independent full-build repeats recorded 159 and 160 scoped workflow connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed. Includes visual and source parity, observed L03–L05 and paired L01–L07. SDK, large and conversation observers saw 186 and 159, 135 and 11,203 scoped connections. No outside attempts or real spend.

**Scope and recovery** — One service database per flow. Parallel lanes use a deterministic simulated clock and disjoint access. Live waits reevaluate state at commit. The debugger uses seeds and cannot commit. Cancel waiting work by transaction ID. Use receipt replay after a lost acknowledgment. Restore an earlier function into a new draft or restore a reviewed project. Prior source eb66f70 requires definitions without workflow fields.

<a id="run-m55"></a>

## RUN-M55 · 2027-01-01 · Trace one order through the shop, room and chat model

**Target** — Linux x86-64, baseline `8bc2faa`, Rust 1.97.0, Python 3.14, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m55) · [Decision](DECISIONS.md#m55) · [Exercise](docs/service-journeys.md#reproduce-a-missing-notification).

**Focused checks** — [Independent Python clients](checks/service_journeys.py) used 206 scoped connections with studio,realtime,development. Compared simultaneous 1,120- and 500-cent orders, event IDs, HTTP headers, socket frames, service status and the scoped Chat Completions response. Verified rejection of an incorrect actor, project, key, field selection and cyclic link. Confirmed no partial delivery with five subscribers and a four-recipient cap, lost subscription recovery, restricted review, missing-event failure, isolated adapter withdrawal, receipt replay and explicit recovery in a second server process without a second purchase. The first negative check expected malformed input for an unauthorized field. Corrected it to the actual permission denial of 403. The server-only build refused journey activation and its endpoint on five scoped connections.

**Clients** — [MCP](checks/mcp-client/services.mjs) exercised a failed chat after commit, a corrected fork, separate effect comparison and recovery with the existing event ID on 380 scoped connections. [Chromium](studio/journeys.mjs) passed pause, dropped delivery, compare, corrected replay, manual packed status, chat toggle, withdrawal and 320 px layout. No outside attempts or remote model usage.

**Accepted** — Full executable SHA-256 `c29226745c1c500c7a2481b3b345a8d2ee3f614476f7b24b9d86c60ac41c7491`. The first offline run exposed an M21 test conflating viewer and capture expiry. A deliberate stagger reproduced the original failure with 140 ms of capture time left. The corrected reader waits for the independent capture lifetime and requires an empty store and 404 afterward. Three focused repeats passed on 214 connections each. `bash checks/offline.sh` passed in full on a byte-identical build with 184 Rust test executions, 206 scoped journey connections and D04 at 155,168 initial and 540,351 total bytes. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed on this executable, including observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 185 and 159, 135 and 11,204 scoped connections. No outside attempts or real spend.

**Scope and recovery** — One linked HTTP shop, room and status model per project with realtime enabled. The model answers the declared status request. Live run controls and acknowledgments are private and temporary. No external inference. Revoke or pause the affected run. Reopen the same project and recover its committed order using the original inputs and new grants. Review before resuming. Prior source 8bc2faa needs definitions without a journey service.

<a id="run-m55a"></a>

## RUN-M55A · 2027-01-01 · Persist scheduled work and acknowledge local callbacks

**Target** — Linux x86-64, baseline `9f0869a`, Rust 1.97.0, Python 3.14, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m55a) · [Decision](DECISIONS.md#m55a) · [Recovery](docs/service-jobs.md#recovery-and-limits).

**Focused checks** — [Independent scheduler, SSE and receiver](checks/service_jobs.py) observed 241 scoped connections with studio,realtime,development and 243 with server only. Verified automatic work through an independent read-only SQLite connection without API polling, dependency order, recurring coalescence, attempts, deadline, retry, compensation, rejection of stale policy, cancellation, terminal SSE state, duplicate and reordered inbound callbacks, sender revocation, image submission and duplicate image ID. Invalid bytes left no job or attachment. The receiver independently counted five deliveries covering explicit refusal, successful retry, late acknowledgment, cancellation and forced process loss after receipt before acknowledgment. No implicit resend. Verified restored snapshot quarantine, ungranted restart, one stored order and drain.

**Clients** — [MCP](checks/mcp-client/services.mjs) read the clock revision, paused, advanced and resumed, queued an invoice, detected a stale write, canceled work and compared a local replay to an independent HTTP poll on 409 scoped connections. [Studio](studio/jobs.mjs) exercised failure, retry, compensation, subscription, masking, reviewed callback, local replay without sending, drain and narrow widths. The handbook command and dependent job passed on 12 connections. All targets were synthetic loopback peers.

**Accepted** — Full executable SHA-256 `e70fa391c5317b38fcf3bd9e54460428339ed5ab40fa28f5924c445bdeb3bdf7`. `bash checks/offline.sh` passed 184 Rust test executions, 242 scoped scheduler connections, isolation and distribution checks and D04 with 155,168 initial and 553,663 total bytes. The handbook exercise passed on this build. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed including observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 186 and 159, 135 and 11,198 scoped connections. No outside attempts or real spend.

**Scope and recovery** — Synthetic effects only. Each outgoing callback requires its own approval for a loopback fixture. Private snapshots carry job history. Manual job records remain separate. Drain work and reconcile delivery IDs before changing policies. Restore into an independent copy with delivery disabled. Prior source 9f0869a needs a database without scheduler records.

<a id="run-m55b"></a>

## RUN-M55B · 2027-01-01 · Review and execute scoped JavaScript hooks

**Target** — Linux x86-64 on baseline `9e0ecb9`, Rust 1.97.0, QuickJS-NG 0.18.0, rquickjs 0.15.0, Python 3.14, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m55b) · [Decision](DECISIONS.md#m55b) · [API, engine comparison and recovery](docs/service-scripts.md).

**Focused checks** — [Independent service tests](checks/service_scripts.py) passed on studio,realtime,development,scripting with 199 scoped connections. Tested all seven hooks, form selectors, actor-visible field projections, hidden and parallel-write denial, event staging, response contract enforcement, fixture breakpoints, pending cancellation and restart repeatability. Reproduced and corrected a QuickJS teardown failure by initializing promise classes. Keep promises hidden and reject pending jobs. An independent syscall trace of a worker showed seccomp in place and both a file open and socket pair denied with EPERM before the first stdin read. Verified infinite loop interruption, oversized output, memory pressure, syntax errors, non-JSON values, undeclared access, stale reviews, revocation and opt-out. Server only with no default features refused engine startup and test requests on four connections.

**Recovery and clients** — Invalidating an attached grant during a staged purchase returned 409 with zero committed orders. The retried purchase saved 840 cents. The canceled client acknowledgment was reconciled with one stored order. A deliberately incorrect 841-cent assertion failed. A fresh process retained the order and required new approvals. [MCP](checks/mcp-client/services.mjs) tested discovery, human decision, cancellation, rejection and revocation on 433 scoped connections. [Studio](studio/scripts.mjs) exercised syntax refusal, debugger, an imported inactive envelope, assistant review, real HTTP purchase, engine disable and narrow widths through 320 pixels.

**Accepted** — Full executable SHA-256 `2035699ae66a0e418db30e5862541441cc6a69eb965b2cf196cb7db2ec87e0ef`. `bash checks/offline.sh` passed 184 Rust test executions, 198 scoped script connections, 435 MCP connections, independent isolation and distribution checks. D04 measured 155,168 initial and 567,464 total bytes. Checked 159 Rust package notices including both MIT texts. An additional desktop launch verified service key denial, disabled automatic sign-in and removal of live grants after activation and restore on 14 scoped connections. Repeated syscall denial on the optimized worker. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 186 and 159, 135 and 11,203 scoped connections. No outside attempts or live spend.

**Scope and recovery** — QuickJS-NG 0.18.0 on Linux x86-64 with explicit --scripts opt-in. Synchronous JSON only. Postman scripts require translation. Script approvals stay private to the session. Revoke a grant or disable the engine and reconcile existing writes by receipt. Restart for fresh approval. Prior source 9e0ecb9 retains declarative projects.

<a id="run-m55c"></a>

## RUN-M55C · 2027-01-01 · Run a named action with an exact local grant

**Target** — Linux x86-64 on baseline `1762b43`, Rust 1.97.0, Bubblewrap 0.12.0, Landlock 0.4.8 bindings, Bash 5.3.15, Python 3.14.7, Node 26.8.1, GNU coreutils 9.11, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m55c) · [Decision](DECISIONS.md#m55c) · [Host matrix](docs/service-actions.md#qualified-host).

**Focused checks** — [S10, file and local peer tests](checks/service_actions.py) passed on 111 scoped connections with studio,realtime,development,scripting,commands and 110 with server only. Verified image input mismatch, scoped storage, wrong collection expectation, manual response and cancellation, changed arguments, stale file bytes and symlink rejection, expiry, replacement of a named delegate, HTTP projection and no redirect, MCP session negotiation and exact tool call. The independent receiver observed six requests even after repeated sends, replay, forced server loss and recovery of an uncertain write. An independent SQLite reader found no sample input, omitted field, session, credential or private marker. [Management MCP](checks/mcp-client/services.mjs) exercised discovery, grant denial, stale revision, owner decision and independent readback on 469 connections.

**Worker and Studio** — [Observed commands](checks/service_commands.sh) with [process probes](checks/service_commands.py) passed on 117 connections. Observed 14 actual program executions, none during replay. All five supported programs returned the independently expected data. Verified the direct sale endpoint, single authorized collection case, refusal of changed arguments and a forged collection name, file and fork denial, exit 17 mapping, malformed result, time budget, cancellation, revocation and worker death after host loss. The command-free server rejected live execution and completed a fixture with seven connections. PowerShell was absent and rejected. [Browser tests](studio/actions.mjs) exercised one-use approval, redaction, duplicate-free replay, manual answer, cancellation, global stop and 320-pixel layout.

**Accepted** — Full executable SHA-256 `25b8dfaecc883b115fd6c33635bba12c0c9cca301640e9d9ab2f54b6446b5ecc`. `bash checks/offline.sh` passed 184 Rust test executions, 109 scoped action connections, 469 MCP connections and 108 host worker test connections including 14 independently observed program executions. D04 measured 155,168 initial and 580,753 total bytes. Checked 162 Rust package notices. Tested the embedded profiles and independent CLI readback with automatic sign-in denied in an empty desktop directory on 13 scoped connections without spawning a tool. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 186 and 159, 135 and 11,204 scoped connections. No outside attempts or live spend.

**Scope and recovery** — Verified the five named programs only on this Linux x86-64 host. PowerShell is absent and denied. Commands have no host write access. Network actions are explicit synthetic loopback operations. Disable live calls, reconcile uncertain receipts separately and relaunch without the private profile. Keep the private action journal for recovery. Prior source 1762b43 leaves this journal unused.

<a id="run-m56"></a>

## RUN-M56 · 2027-01-01 · Verify service requests with independent suite expectations

**Target** — Linux x86-64 on baseline `3ad4eee`, Rust 1.97.0, Python 3.14.7, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m56) · [Decision](DECISIONS.md#m56) · [CI and recovery](docs/service-suites.md#execution-and-recovery).

**Focused checks** — [Independent runner](checks/service_suites.py) passed on 324 scoped connections with studio,realtime,development,scripting,commands and 318 with server only. Tested form setup, patch, replacement, teardown, isolated seed rows, query filters, image upload, fixture effects, authentication bindings, known lost response recovered by a single receipt, byte digest and event order. Verified wrong total, missing event, unexpected write, deliberate cookie exposure, masked private reports and an unexpected negative-control success. A browser selector initially matched a hidden copy of the expected difference. Scoped it to the failing row. Tightened the interrupted-stream control after a pre-header disconnect reproduced a false positive. Both builds rejected that false positive and distinguished it from actual partial delivery.

**Clients and CI** — [Offline CI](checks/service_suite_ci.sh) parsed independently generated JUnit for disjoint shards 1/2 and 2/2 with seed 137 and repeated the isolated pricing control. Verified partial reports, deadlines, bounded reads, stale plan rejection, cancellation, restore, single-case repair, restart and unchanged source bytes. [MCP](checks/mcp-client/services.mjs) verified discovery, operator scope, exact plan digest, results, restore, boundary generation, cancellation and report on 497 connections. [Browser](studio/suites.mjs) checked plan invalidation, first difference, XML export, cancellation, HTTP draft and 320-pixel layout.

**Accepted** — Full executable SHA-256 `1883d407d5d3dff9459cfedb011ab9980554f82fe6b522ac2c047483eea2f553`. `bash checks/offline.sh` passed 184 Rust test executions, 312 scoped suite connections, 499 MCP connections, the CI example and cumulative S01–S11 including independent process, socket, lifecycle and contention tests. D04 measured 155,168 initial and 595,092 total bytes. A separate release exercise paused checkout, canceled the suite mid-write, recovered its run and operation identity, verified no committed order and isolated two simultaneous jobs while rejecting a third on 40 connections. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 187 and 159, 135 and 11,203 scoped connections. No outside attempts or live spend.

**Scope and recovery** — HTTP, SSE, NDJSON and scoped case metadata. Reconnect, restart, process and cross-client observations also rely on the dedicated independent tests. No automatic retries of write cases. Export the verified definition or restore a retained job and rebind accounts. Reconcile interrupted writes by the preserved private scope. Prior source 3ad4eee still loads ordinary collections.

<a id="run-m56a"></a>

## RUN-M56A · 2027-01-01 · Explain service contract drift from scoped synthetic evidence

**Target** — Linux x86-64 on baseline `8fb2fc3`, Rust 1.97.0, Python 3.14.7, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Phase](phases/09-workflows.md#m56a) · [Decision](DECISIONS.md#m56a) · [Demonstration](docs/service-traces.md#reproduce-a-missing-amount).

**Focused checks** — [Independent requests and partial transfer](checks/service_traces.py) passed on 203 scoped connections each with studio,realtime,development,scripting,commands and server only. Verified no capture without approval, wrong actor, field omission, marker refusal, stale approvals, expiry, one-use limits, 48 retained and two evictions. The quote sample detected a removed amount, mixed optional offer types, an unseen EUR schema alternative, an unused route and a 409 to 422 change. Dry comparisons separately varied the clock and request, detecting the time-only rule. Removed an optional comment, preserved the failing result, reviewed a price regression and verified its failure and successful repair after restore. Exercise included interrupted export, stale cursor, incomplete response, purge, fresh process replay and rejection of modified and independently rehashed private packets.

**Clients** — [MCP](checks/mcp-client/services.mjs) requested a review, confirmed no self-approval, observed two real requests, inferred fields, compared, replayed, accepted an inert draft and interrupted export on 525 scoped connections. [Studio](studio/traces.mjs) captured the quote, compared revisions, moved an approved test to Suites, detected the regression, purged and replayed a detached packet. Verified widths through 320 pixels.

**Accepted** — Full executable SHA-256 `126b45b6d70175a3b9a71eff24db6217a9de89038cdfb20310fe709b1cea3167`. `bash checks/offline.sh` passed 184 Rust test executions, 202 scoped trace connections, 527 MCP connections and the cumulative S01–S11 checks. D04 measured 155,168 initial and 609,197 total bytes. A separate 23-connection exercise stopped and purged active observations mid-delivery. In both cases the client received all bytes with no retained record. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 187 and 159, 135 and 11,199 scoped connections. No outside attempts or live spend.

**Scope and recovery** — Named JSON-object HTTP routes with explicit synthetic scope only. Observations count bytes produced by the server. Client confirmation requires an independent reader. Projected examples and required-field suggestions need independent review. Stop capture, remove projected records separately, restore the prior contract and recheck the saved regression. Prior source 8fb2fc3 ignores the optional analysis tools.

<a id="run-m56b"></a>

## RUN-M56B · 2027-01-01 · Bound local service load and detect incomplete recovery

**Target** — Linux x86-64 on baseline `487e814`, AMD Ryzen 5 4500U, six CPUs, Linux 7.2.3-zen1-2-zen, Rust 1.97.0, Python 3.14.7, Node 26.8.1, pnpm 11.3.0 and Chromium 156.0.8078.4. [Frozen host manifest](checks/service-load.json) SHA-256 `3dd1432d0769ee86406b6689cdbed3058df1808fde0b7308aced7cd583346cac` recorded before the first run. [Phase](phases/09-workflows.md#m56b) · [Decision](DECISIONS.md#m56b) · [Exercise and limits](docs/service-performance.md).

**Focused checks** — [Suite profile](checks/service_bench.py) passed on 375 scoped connections with studio,realtime,development,scripting,commands and 376 with server only. The first probe detected missing dispatch timings on 16 deferred purchases. Attach the header to the finalized response. Verified 40/40 client and server observations, two equal lanes, warmup exclusion, an impossible one-microsecond p95, a canceled case, an interrupted deadline, disabled live destinations, restored profile and one-case replay. [Studio](studio/bench.mjs) exercised export, rejection, comparison and stop through 320-pixel width.

**Workload preparation** — Corrected unequal tenant seed data, the editor revision field, and the transition from queued to running before advancing work time. A deliberate kill left a private credential handoff outside the exercise directory. Moved that handoff into the disposable root and verified empty homes. The temporary filesystem gave zero physical writes, so the [harness](checks/service_load.sh) now requires a disk-backed home. Host limits and workloads stayed pinned. Development baseline and instrumented passes repeated all waves on Btrfs with eight settled SQLite pages, two live pages and three datasets. [Independent operators](checks/mcp-client/service-load.mjs) raced writes and restored the original design while both tenants issued CRUD requests.

**Paired release exercise** — `bash checks/service_load.sh target/release/antigem-mock` ran two fresh, loopback-only namespaces and disk-backed Btrfs homes. Baseline 8.631 s, traced 8.758 s, 2,033 scoped connections, zero outside attempts. Each pass measured three waves after 12 reads and a full warmup. Per wave, two tenants completed 60 CRUD requests each. Verified 2 MiB of file transfer, 96 collection steps, 32 socket deliveries, both quota refusals, three canceled and nine completed jobs, three MCP conflicts and six commits including cleanup. Two measured profiles per wave included the intentionally insufficient budget. Both restarts identified missing index 4 of eight, replayed just that index, confirmed eight receipts, avoided a duplicate effect and restored seeds. Independent verification also detected deleted work and an insufficient rate.

| Release observation | Baseline | Network observer |
| --- | --- | --- |
| Median CRUD requests per second | 240.393 | 210.441 |
| Median of per-wave client p99, ms | 21.118 | 23.299 |
| Highest per-wave client p99, ms | 23.252 | 123.600 |
| Highest dispatch p99, ms | 14.848 | 14.650 |
| Peak RSS, KiB | 25,556 | 25,284 |
| Peak then settled handles | 24 then 15 | 23 then 15 |
| Median server, driver, editor CPU, s | 0.360, 0.304, 0.381 | 0.410, 0.337, 0.392 |
| Maximum tenant time ratio | 1.013 | 1.002 |
| Maximum cancel and job drain, ms | 3.522 and 17.916 | 3.625 and 20.503 |
| Peak queue depths for sockets and jobs | 2 and 12 | 2 and 12 |
| Median kernel write accounting per wave, bytes | 34,070,528 | 32,333,824 |

The median ratio of paired wave durations was 0.996. The spread of client latency and the different CRUD rates make a speedup claim unwarranted. SQLite settled at 32,768 bytes, eight pages, two live pages and three datasets throughout. An additional 16-wave diagnostic without a restart filled the eight-job history. Settled RSS ranged from 27,288 to 27,524 KiB across waves 9–16, identical for waves 15 and 16. All 16 ended at 15 handles, eight pages and two live pages. This only bounds the measured period.

**Accepted** — Full executable SHA-256 `1f321c97b8f521e68d286dd6d9427bf2dfd1609199e195fda1217e683b859429`. `bash checks/offline.sh` passed 184 Rust test executions, 351 scoped performance profile connections, 527 management MCP connections and the cumulative S01–S11 checks. D04 measured 155,168 initial and 613,053 total bytes. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 186 and 159, 135 and 11,202 scoped connections. No outside attempts or live spend.

**Scope and recovery** — Measurements apply to the named Linux host, storage and workload only. Client time includes local scheduling. Network observation has nonuniform overhead. Stop the job, reconcile any interrupted mutation, restore the previous suite or profile and run a single failure. The host exercise drains queues and removes its private roots. Prior source 487e814 reads the base suite.

<a id="run-m57"></a>

## RUN-M57 · 2027-01-01 · Observe Engine.IO upgrades and Socket.IO event recovery

**Target** — Linux x86-64 on baseline `7e5d7ef`, Rust 1.97.0, Python 3.14.7, Node 26.8.1, pnpm 11.3.0, Chromium 156.0.8078.4. Socket.IO client 4.8.4, Engine.IO client 6.6.9, parsers 4.2.8 and 5.2.3 and ws 8.23.4. Audited nine locked, test-only client packages with no excluded frontend dependencies. [Phase](phases/10-protocols.md#m57) · [Decision](DECISIONS.md#m57) · [Limits and recovery](docs/service-socketio.md#management-and-withdrawal).

**Focused checks** — [Independent Node reader](checks/io-client/peer.mjs) passed three successive runs on 48, 50 and 49 scoped connections. Verified polling, probe and direct WebSocket, binary acknowledgments over both transports, heartbeat, two namespaces, cross-room refusal, sender exclusion, inbound and outbound ACKs, typed rejection and deliberate mismatch. Interrupted an acknowledgment, resumed rooms and a missed event, reconciled the same request and refused a conflicting reuse. A checkout emitted one event despite a repeated receipt.

**Additional clients** — [Raw peer](checks/service_io.py) exercised an aborted upgrade with polling fallback, overlapping polls, malformed headers, attachment placeholders, oversized data, wrong actor/key, expired recovery, heartbeat timeout, revocation, 32-session capacity and drain on 130 connections. Server-only build refused activation and control on five connections. [MCP](checks/mcp-client/services.mjs) inspected, tested ACKs, sent to an independent poller, refused a read-only caller and drained on 552 connections. [Browser](studio/socketio.mjs) exercised event editing, schema, wrong and correct expectations, binary bytes, namespaces, packet filters, service stop and 320-pixel layout.

**Accepted** — Full executable SHA-256 `863a8c7a98a06bfe608a283c869b237e80f0258113344446003e639ec22d07ff`. `bash checks/offline.sh` passed 184 Rust test executions and cumulative offline checks. D04 measured 155,179 initial and 629,371 total bytes. Raw Engine.IO, upstream client and management MCP checks counted 129, 48 and 556 scoped connections. `bash checks/service_load.sh target/release/antigem-mock` repeated the disk-backed service and raw socket workloads on 2,032 observed connections with no lost effects. `bash checks/sdk.sh <pinned-module-directory>`, `OBSERVE=1 CHROMIUM=<local-headless-shell> bash checks/studio.sh`, `bash checks/large.sh` and `bash checks/conversations.sh` passed with observed L03–L05 and paired L01–L07. SDK, large and conversation traces counted 187 and 159, 135 and 11,201 scoped connections. No outside attempts or live spend.

**Scope and recovery** — Engine.IO 4 and a Socket.IO 5 subset. The independent Node client uses a service bearer header. Recovery is session-local and bounded. See the host and protocol exclusions. Drain the Socket.IO profile and reconnect with a fresh handshake. Restore the earlier project or use prior source 7e5d7ef for standalone WebSockets.

<a id="run-m57a"></a>

## RUN-M57A · 2027-01-01 · Simulate scoped TCP streams and UDP devices on loopback

**Device cases** — The [independent clients](checks/service_peers.py) covered split, coalesced and malformed data, empty frames, both byte orders, invalid text and lengths, stale or unauthorized requests, partial control uploads and reconciliation after lost start and stop replies. TCP half-close, timeout and stop during scheduled playback closed connections. Two UDP senders retained different reversed replies. Loss, expired credentials, oversize payloads and wrong senders produced no stray reply. Revocation, drain and restore left no active listeners. [Studio](studio/peers.mjs) and management MCP detected an intentionally wrong field. The hosted trace counted 404 scoped connections for these socket and CLI checks and no outside attempts.

**Local checks** — Linux x86-64, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.12.16 and headless Chromium 143. Ran `cargo fmt --all --check`, locked offline Clippy with warnings denied, Rust workspace tests (103 full and 82 minimal), `pnpm --dir studio run build`, dependency, handbook and whitespace checks. The server-only feature build refused peer projects. The full debug build passed the socket and CLI suite and independent management MCP client. Exercised 32 Studio checks locally. Repeated the keyboard grant scenario three times with a delayed status response after the correction and tested the device editor again. `python3 -B checks/peer_capacity.py target/debug/antigem-mock` ran 20 saturated cycles, 320 partial TCP frames and 320 held UDP replies. All cycles returned to 12 descriptors. RSS after five warmup cycles ranged from 37,412 to 37,448 KiB.

**Corrections** — The unchanged baseline and initial candidate failed script review on a hosted runner. Passing two extra descriptors to Node reproduced the refusal locally. The CI shell now closes inherited descriptors before testing. The worker still rejects extras. Included the missing synthetic fixtures in the private worker root. The first hosted benchmark rejected a rewritten manifest. Retained the pinned schedules and limits, verified the exact four-vCPU host separately and checked host mismatch and insufficient memory controls. A hosted browser also lost a grant click while the initial status was loading. The [delayed response test](studio/services.mjs) failed before the UI fix and then passed. Ignore obsolete status replies and keep grants disabled until the operator revision arrives. No paid calls, remote simulations or distribution.

**Hosted verification** — [Linux run 53083897023](https://github.com/antigem/antigem_api_mock/actions/runs/53083897023) tested source `a2fffd223852f8a937556e207966dde031e22b55` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on Intel(R) Xeon(R) 6973P-C, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `502fc80942adc36e7573a21a0e8500a5e15e99ec7c570a8b78f29cb5b2447813`. Minimal executable SHA-256 `c02585d1839a8d94a1021974de0e8d19d7703cfa588b550923b0dfc6eaacdbf7`. D04 measured 155179 initial and 638933 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — The realtime profile uses IPv4 loopback and synthetic packets. No imported listener runs automatically. An interrupted playback can have sent some packets. Retrying playback starts a new exchange. Read listener status after a lost reply. Stop the listener or drain the project to discard live state. Restore the prior project, open fresh ports and issue new permits. The previous accepted binary can use the original project without device entries.

<a id="run-m57b"></a>

## RUN-M57B · 2027-01-01 · Simulate MQTT sessions, deliveries and tenant recovery

**Independent delivery** — [Paho 2.1.0 and separate hand-authored frames](checks/service_mqtt.py) exercised the loopback listener. Two tenants used the same IDs. The northern subscriber remained online through the other tenant’s snapshot, purge and restore. Independent status reads reconciled lost replies. Stale logins failed. Dropping a QoS 1 acknowledgment caused DUP on resume with the same packet ID. First offline delivery had no DUP. Repeating an incoming publication after a lost ACK delivered it twice. QoS 0 skipped offline data. Both levels exercised wills, clean shutdown and stalled readers. Twelve buffered QoS 0 messages arrived intact. Eight unacknowledged QoS 1 packets filled the window and the ninth was refused before an ACK. Malformed lengths, unsupported version and flags, denied topics, expiry, key revocation, interrupted playback and project drain passed. The extended suite passed twice consecutively before hosted verification.

**Inputs and local checks** — Linux x86-64, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.12.16 and Chromium 143. Built [the weather station](examples/service-mqtt.json) into the full CLI. Formatting, offline locked Clippy with warnings denied, 105 full and 82 minimal Rust test executions, the feature-disabled server refusal, Studio build, notices, handbook and Git checks passed. [Management MCP](checks/mcp-client/services.mjs) tested a stale revision, denied read-only start, idempotent start, device login, assertions, recovery and closure. [Studio](studio/mqtt.mjs) exercised both QoS levels, an incorrect expectation, policy edits, a retained topic, purge, restore, tenant switch and narrow screens. Repeated M57 and M57A raw and browser cases.

**Test setup** — [Initial run 53087068592](https://github.com/antigem/antigem_api_mock/actions/runs/53087068592) timed out while fetching the pinned ICU archive, before the application checks started. Added resumable downloads with the dated repository as a fallback and reuse of verified worker archives. All 32 digests matched locally after deliberately corrupting and replacing a cached test file. No change to the runtime allowlist. [The next run](https://github.com/antigem/antigem_api_mock/actions/runs/53088700572) passed the MQTT assertions but the independent observer rejected a wildcard source bind. Paho now binds its clients explicitly to 127.0.0.1. An extra local Python audit hook confirmed 30 binds and 227 connects were confined to loopback on that run.

The independently traced Paho and raw packet suite reported 229 scoped connections, zero outside attempts.

**Hosted verification** — [Linux run 53089918693](https://github.com/antigem/antigem_api_mock/actions/runs/53089918693) tested source `6986e3ad729373e07f240e0fb1f5c7d74eb48203` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on Intel(R) Xeon(R) 6973P-C, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `c631032d5dba529e2247a203007a956df39126347a25d52b52e7ccf43e55f9e3`. Minimal executable SHA-256 `4b9d5ae90c39a95bcbc0a71b1d86ac02441e878513da71eb906041c086b28e83`. D04 measured 155179 initial and 649194 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — Loopback MQTT 3.1.1 and synthetic UTF-8 messages only. No QoS 2, MQTT 5, arbitrary binary bodies or durable broker storage. QoS 1 permits duplicate application deliveries. A full recipient queue can block a will. Inspect status after a lost reply. Restore a single in-memory checkpoint and reissue that tenant’s device credentials. Stop the broker or drain the project to clear all broker state. Load a project without MQTT on the earlier binary.

<a id="run-m57c"></a>

## RUN-M57C · 2027-01-01 · Expose typed GraphQL queries, purchases and scoped subscriptions

**Independent checks** — [graphql-core 3.2.6 and raw HTTP](checks/service_graphql.py) compared S02 data and cursors through GraphQL and REST. Tenant A saw p1 then p2, B only p4. A partial result kept its good sibling and reported the path to the failing calculation. Invalid variables, fragment cycles, costly projections, hidden fields and mismatched cursors failed. An incomplete mutation created no event. A lost reply was recovered as o1 for 400 cents. An ordered pair then succeeded once and refused the oversell. Two events remained after restart and receipt replay. Eight live streams filled the limit. The ninth was denied. Disconnect and key revocation released the slots. The reader observed stock change from one to zero. The opt-in introspection policy was denied to B and reverted on restore.

**Local checks** — Linux x86-64 with Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, CPython 3.12.16 and Chromium 143. Formatting, offline locked Clippy with warnings denied, 107 full and 82 minimal Rust test executions, server-only rejection, 166-package inventory, notices and handbook checks passed. Three consecutive extended network passes and a combined run with [Studio](studio/graphql.mjs) and [management MCP](checks/mcp-client/services.mjs) passed. Checked local schema import, field diff, variable editing, generated tests including a deliberately wrong result, subscription preview, purchase, narrow layouts, stale revision and reader refusal. Repeated shop, peer and broker cases.

**Test correction** — The combined management run initially reused a shop store already migrated in the database upgrade case. The expected downgrade guard rejected activation. The GraphQL project now owns a separate synthetic store. The earlier migration and downgrade tests still run.

The GraphQL client trace recorded 81 scoped connections and zero outside attempts.

**Hosted verification** — [Linux run 53092941283](https://github.com/antigem/antigem_api_mock/actions/runs/53092941283) tested source `5f32f080ba7a6616d981f5971bddb76095780a6b` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on AMD EPYC 9V45 96-Core Processor, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `763dbdb446cc6b710f515f4200fa0ec8a48f4228c66f4f1788c981420bd67fcb`. Minimal executable SHA-256 `ac1f7ea2f861c6346887c7b739642da563c96ffc0ce78b7f5f119df0703e70b6`. D04 measured 155179 initial and 656749 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — A reviewed object and scalar subset with generated shop sources only. One operation per request. Live subscriptions use a separate SSE stream, up to eight per service for at most 15 seconds. Intermediate changes may coalesce. Control clients preview the initial value only. Drain subscriptions and restore the previous design. REST operations retain the shared order history. Reuse the purchase key to recover a receipt. Restore inventory separately from a database checkpoint.

<a id="run-m57d"></a>

## RUN-M57D · 2027-01-01 · Add a reviewed protobuf station and all four gRPC call types

**Independent RPCs** — [Test harness](checks/service_grpc.py) generated the reviewed [station](crates/cli/src/server/custom/services/grpc/station.proto) with grpcio-tools 1.76.0 and protobuf 6.33.6. A grpclib 0.4.9 stub verified Echo, Collect, Watch and Chat including a response before half-close. Preserved explicit zero versus absent sequence, Unicode, packed signed readings, map entries, oneof alternatives, open enums and an unknown field. Checked metadata, trailers, status 14 after a valid message, wrong ticket and midstream cancellation. Python h2 4.3.0 split and combined messages, rejected invalid framing, excessive sizes, reflection, compression and bad timeouts. A stalled Watch received no additional stream credit while Echo completed on that connection. Reset released capacity and another Echo succeeded.

**Local checks** — Linux x86-64, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, CPython 3.12.16 and Chromium 143. Offline locked builds, Clippy with warnings denied, formatting, 108 full and 82 minimal test executions, refusal without realtime, handbook and inventory checks passed. The generated and bare clients passed twice consecutively. An extra local audit saw only loopback in 59 Python connects. Tested partial and lost listener starts, revocation and rotation of the private ticket, draining a live Chat and independent HTTP/1.1 inventory before and after withdrawal. [Management MCP](checks/mcp-client/services.mjs) and the [Studio console](studio/grpc.mjs) covered descriptor import, access denial, stale revision, idempotent start, correct and incorrect comparisons, error trailers, 320-pixel width and stop. Existing WebSocket and GraphQL checks passed. The separate two-peer RTC isolation guard could not enumerate interfaces in the VM and was retained in the hosted test.

**Corrections** — The portable file filter correctly rejected the initial long base64 scalar. The reviewed descriptor now uses a byte array validated by exact digest. The recovery harness attempted to switch project IDs without draining. It now verifies HTTP and RPC together, drains and loads the earlier project. The HTTP/2 dependency enabled another Rust sink implementation, so WebSocket closure explicitly calls the existing socket method. The notice collector includes COPYING for serde-value and generated 1,797,286 bytes of Rust notices for the 182-package inventory.

The gRPC trace contained 70 scoped connections and zero outside attempts. Hosted two-peer WebRTC also passed, including host-only ICE and clean shutdown.

**Hosted verification** — [Linux run 53095692682](https://github.com/antigem/antigem_api_mock/actions/runs/53095692682) tested source `00607cb3fd4e94b799d1fede95e47285ea9330ed` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on AMD EPYC 9V74 80-Core Processor, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `2a086f1575c5faa8f67340edb346681a5c3f538c0358c92f646ee3a3745ab4be`. Minimal executable SHA-256 `8e101a1258e98edd9247330cf402bd706b55eb016f5b7d555a9b61e7a1e7594b`. D04 measured 155179 initial and 665007 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — One exact FileDescriptorSet with demo.v1.Station and Sample. Cleartext loopback and identity encoding only. No arbitrary proto compilation, gRPC-Web, TLS or reflection. Six-second stream deadline and capped resources. Read status after a lost start reply. Stop the station, drain the project or revoke its service grant to discard the ticket. Restore the HTTP-only project for an earlier build.

<a id="run-m57e"></a>

## RUN-M57E · 2027-01-01 · Serve bounded document fixtures and literal SOAP bindings

**Independent checks** — [Zeep 4.3.1, Python CSV and ElementTree](checks/service_documents.py) compared SOAP 1.1 and 1.2 responses, trace requirements, body and action faults, literal spacing, Unicode and declared references. CSV retained repeated labels, commas, line breaks and doubled quotes. XML retained alternate prefixes and whitespace. Refused remote WSDL imports, DTDs, entity declarations, malformed encodings, truncated input, invalid selectors, unknown references and unsupported media. The client disconnected after 65,536 of 131,072 bytes and completed a clean full-size transfer. Profile state stayed unchanged. A mapping change and restore accepted only the current media type.

**Local checks** — Linux x86-64, Rust 1.97.0, CPython 3.12.16, Node 24.24.0, pnpm 11.3.0 and Chromium 143. Offline locked Clippy, formatting, 108 full and 82 minimal Rust test executions, server-only refusal, handbook checks and notices passed. [Studio](studio/documents.mjs) imported the reviewed WSDL, edited a template, captured checks, located a wrong CSV cell and checked SOAP faults, non-executing HTML preview and narrow layouts. [Management MCP](checks/mcp-client/services.mjs) exercised reader discovery, owner execution, stale revision, denial, mismatch and replay. Repeated the independent document, form, GraphQL and gRPC checks. A local Python observer counted 80 loopback connects. Generated 1,825,530 bytes of Rust notices for 186 packages.

**Correction** — Zeep also sends a SOAPAction header on SOAP 1.2. The first exchange returned unsupported media. The parser now permits the redundant value only when it agrees with the required action parameter. A conflicting header still fails. The IPv4-only client setup avoids urllib3’s automatic IPv6 bind probe. The independent network observer is unchanged.

**Earlier hosted failure** — [Run 53098419923](https://github.com/antigem/antigem_api_mock/actions/runs/53098419923) passed the document client and trace, then M22 received HTTP 404 after the catalog editor reported r2. Eighteen local runs with diagnostics did not reproduce the 404. A separate deterministic control did reproduce deferred autofocus taking the cursor back from model search. Preserved the later focus, added that control, checked the exact draft, reviewed ID and deployed model, and kept the original HTTP assertions. Four full local catalog runs passed after the change. The initial 404's cause remains unconfirmed.

The repeated hosted M22 check passed, including activation, two-editor conflict and rollback. The document client trace recorded 82 scoped connections and zero outside attempts.

**Hosted verification** — [Linux run 53100594113](https://github.com/antigem/antigem_api_mock/actions/runs/53100594113) tested source `e450fe771f89c300e1ee6b480caf058dc3a7f152` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on INTEL(R) XEON(R) PLATINUM 8573C, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `cab0ebf1b08cecf14598d6a5db82922331dfa41e63b3320aab3d0e9fc4db3d4e`. Minimal executable SHA-256 `a2dd324a59f0ab54a188a834a519853eb402b22175ba182ff39e897a30ec343d`. D04 measured 155257 initial and 672376 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — The local Mirror WSDL and inline schema only. No arbitrary schema resolution, external entities, active content, encoded SOAP bindings or binary transfer. References name declared IDs. HTTP allows 128 KiB and the control client allows 16 KiB. Restore the previous mapping to withdraw a changed media type. Partial uploads have no committed state. Use an HTTP-only design without realtime on earlier builds.

<a id="run-m57f"></a>

## RUN-M57F · 2027-01-01 · Test browser and native HTTP clients on a private TLS origin

**Independent clients** — [Python HTTPS, MIME, gzip and h2 4.3.0](checks/service_compat.py) checked TLS 1.3 negotiation, protocol-specific listeners, untrusted replacement certificates, missing or incorrect ALPN and rejected TLS 1.2. Asserted OPTIONS, HEAD length, extensions, denied TRACE and CONNECT, cookie scope, private cache metadata, strong and weak conditions, byte boundaries, multipart content, bounded gzip and negative responses. One HTTP/2 transfer stalled while another completed, then reset released the first transfer and a subsequent request succeeded. Verified partial and lost starts, revocation, ticket rotation, host rejection, grant conflict, HTTP/1.1 inventory continuity and drain.

**Local checks** — Linux x86-64, Rust 1.97.0, CPython 3.12.16, Node 24.24.0, pnpm 11.3.0 and Chromium 143. Formatting, offline locked Clippy with warnings denied, 109 full and 82 minimal Rust tests, disabled-feature refusal, notices and handbook checks passed. [Studio and a disposable browser process](studio/compat.mjs) exercised a local origin, a single public-key pin, preflight before REPORT, range access, stale validator, refused redirect, opaque origin, both native request modes, wrong status and 320-pixel layout. [Management MCP](checks/mcp-client/services.mjs) tested discovery, reader denial, stale revision, start replay, ticket privacy, HTTP/2 comparisons and stop. Repeated form, model, gRPC and document tests. The expanded Python case recorded 110 local connects with an additional audit hook.

**Packaging review** — The initial notice collector stopped on the asn1-rs-impl archive, which omits shared license files. Verified the parent repository and license declarations. Added a guarded lookup of both license texts in the asn1-rs archive. Generated 2,081,233 bytes of notices across 210 packages in the locked inventory. The target dependency tree omits the optional X.509 parser.

The HTTPS client trace registered 117 scoped connections and zero outside attempts. Both the ordinary model catalog and temporary browser origin checks passed.

**Hosted verification** — [Linux run 53103641906](https://github.com/antigem/antigem_api_mock/actions/runs/53103641906) tested source `59956389e7417a7cba51e18286fc06e0d9d71d97` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on AMD EPYC 9V74 80-Core Processor, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `14531b9fc7d0098ebc6be8b1c6d35012742005a4c24c327545200f92fd59e212`. Minimal executable SHA-256 `aa6e9717a6acce02cb5495b4a214d8efaa2304bb40775ce3597d11845179b84f`. D04 measured 155257 initial and 681090 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — Loopback IPv4, TLS 1.3, ALPN h2 or http/1.1, one local HTTP origin, UTF-8 data and bounded fixture paths only. No global trust changes, arbitrary targets, HTTP/3, tunneling, request reflection or general proxy behavior. Reconcile a lost start through status. Stop, revoke the key or drain to discard the ephemeral identity, connections and ticket. Discard any test client context holding the old certificate. Restore the prior HTTP-only design.

<a id="run-m58"></a>

## RUN-M58 · 2027-01-01 · Verify one checkout across REST, GraphQL, socket events and chat

**Independent views** — The [mixed client](checks/service_mixed.py) compared the 1,120-cent order o1 via REST, a graphql-core 3.2.6 resolver, a WebSocket peer and a mock model with matching correlation and event IDs. Retried the request and found one order, event and receipt. Delayed acknowledgment until another buyer completed and the gRPC listener stopped. Paho 2.1.0 received one message before and another after checkout and HTTPS shutdown. Rejected the wrong key, actor, order ID, SDL, source, mutation, revision, paused and revoked reads. Cancelled an uncommitted order and reset the second buyer independently. Recovered the interrupted publication after restart, then drained and restored the small HTTP fixture.

**Local checks** — Linux x86-64, Rust 1.97.0, Python 3.12.16, Node 24.24.0, pnpm 11.3.0 and Chromium 143. Formatting, offline locked Clippy with warnings denied, 109 full and 82 minimal Rust tests, server-only refusal and inventory recovery, notice inventory and handbook checks. Repeated GraphQL, journey and recovery suites. [Studio](studio/mixed.mjs) followed a checkout to the query, checked 320-pixel layout and cleared an obsolete receipt on denial. The [MCP client](checks/mcp-client/services.mjs) invoked the read and state grant, checked the operator scope against direct HTTP and the host, confirmed owner-only key use and observed grant revocation.

**Boundary found** — Before the fix, a manual reset could clear a live order dataset while its journey retained the receipt. The registry now conflicts on reset or fork into the active slot. The test recovered the original state by revoking only the other buyer before resetting that run. The MCP test now distinguishes unavailable tools from errors on authorized calls.

**Integration verdict** — The [adapter matrix](docs/service-mixed.md) passed within the declared profiles. The mixed trace recorded 128 scoped connections and zero outside attempts. S01–S11 and S14 passed across their independent service suites, including rollback on a full volume, interrupted migrations, release of isolated workers, approved fixture replay and the wrong-total control. Repeated the existing AI, custom route, browser WebRTC, service client and SDK comparisons. No distribution decision follows.

**Hosted verification** — [Linux run 53106629970](https://github.com/antigem/antigem_api_mock/actions/runs/53106629970) tested source `ab57884e3485407945ba8855cb9079297d42bd12` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on AMD EPYC 9V45 96-Core Processor, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `a2a7d6cf8b44425960f694990ee8c956d9589bc9f555ba7a83fed9040c1460e1`. Minimal executable SHA-256 `2cd289f1919a1c894850d8868fb0d760dde230420620876c42252593adda6efb`. D04 measured 155257 initial and 681962 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — The fixed order view accepts only the linked workflow and a committed ID for the bound actor, tenant, key and run. Separate protocol cases test the optional profiles. The simultaneous listener check covers the MQTT broker, station and HTTPS fixture alongside ordinary data and control. Local synthetic integration only. No release. Stop a failed listener or drain the combination and activate inventory. Revoke a buyer before resetting that dataset. Reopen a saved run paused, inspect the pending receipt, resume its publication and confirm one order.

<a id="run-m59"></a>

## RUN-M59 · 2027-01-01 · Generate versioned offline references and try requests in a disposable fork

**Independent readers** — [Reference checks](checks/service_reference.py) loaded versioned OpenAPI 3.1.0 and AsyncAPI 2.6.0 meta-schemas from pinned test packages using jsonschema 4.25.1. Checked JSON Schema 2020-12, every local reference, section anchors with lxml, paged UTF-8 digests and PDF pages with pypdf 6.4.2. Compared the 15 shop operations before and after changing the price limit and removing description. Checked a hostile HTML tag, private seed omission, hidden field exclusion, workflow summary, scope failures, interrupted request, lost acknowledgment, stale commit refusal and byte-identical restoration. Two disposable checkouts each returned o1 at 1,120 cents with no live data change.

**Local checks** — Linux x86-64, Rust 1.97.0, Python 3.12.16, Node 24.24.0, pnpm 11.3.0 and Chromium 143. Locked offline Clippy, formatting, 109 full and 82 minimal tests, server-only reference suite, dependency and document inventory. [Studio](studio/reference.mjs) exercised keyboard submission, 320-pixel views, HTML filtering and local navigation without external requests, reviewed downloads and stale controls. [MCP](checks/mcp-client/services.mjs) compared a paged read to the CLI, checked export-only delegation, absent try permission, cancellation, revision checks and revocation. Repeated the M51C and M58 focused tests.

**Corrections** — The MCP fixture initially reused the migrated M52B store. The guard rejected the earlier schema and the fixture now has a distinct identity. [Initial hosted run](https://github.com/antigem/antigem_api_mock/actions/runs/53109524075) separately refused a changed product limit after the browser client had persisted rows. Reproduced locally with the M54 and M59 browser tests in one home. Ran M59 with explicit in-memory storage and repeated the M54, M59 and M58 sequence successfully. No migration guard changed.

**Isolated reader verdict** — The focused network trace recorded 248 scoped connections and zero outside attempts. The independent MCP and Studio jobs passed. The clean candidate checkout repeated S01–S11 and S14, the documentation changes of S12 and the scoped generation portion of S13. Git transport remains a separate milestone.

**Hosted verification** — [Linux run 53111980127](https://github.com/antigem/antigem_api_mock/actions/runs/53111980127) tested source `44541769aed2f75297beaab53b245777b28398a7` before recording acceptance. Ubuntu 22.04, Linux 6.8.0-1077-azure x86_64, four virtual CPUs on AMD EPYC 9V74 80-Core Processor, Rust 1.97.0, Node 24.24.0, pnpm 11.3.0, Python 3.14.10 and Chromium 161.0.8219.4. Full executable SHA-256 `1a5d36c5af85fe82f48e3686d8fd0e8ddce0605682970360fa349c43f9e9e32f`. Minimal executable SHA-256 `4eaa274eef2766fbab56ff3c035e3a81d3a65f9bb24656c283a93ee61b369e85`. D04 measured 155257 initial and 689797 total bytes.

**Regression results** — [Verification workflow](.github/workflows/phase.yml) ran `bash checks/offline.sh --ci-linux`, the reduction, isolated workspace and pinned command workers, service loads, SDKs, observed Studio, headless and observed load, large data and conversations. V01–V12 regressions and L01–L07 passed with the checked-in workloads, seed 137, measurement and independent observation. Both L05 passes finished 10,000 turns. The separate L08 endurance gate is reserved for qualification.

**Scope and recovery** — The generation desk retains two selections and one staged copy per instance. The PDF uses an ASCII font. Examples describe declared shapes. Only supported collection operations run in a new memory store. Identity, workflow and scheduled operations need dedicated clients. The reference is a simulator contract. Inspect the selected digest after a lost reply. Cancel an incomplete generation or select the previous digest. Saved files remain readable. Refresh after activation, regenerate a stale selection and repeat the checks.

## Template for phase results

- **Identity** — Stable evidence ID, date, phase and step IDs, target OS and architecture, build features, candidate digest, dependency versions, profile and client versions.
- **Inputs** — Synthetic case names, revision, seed, workload dimensions, schedule, expected outcomes, numeric thresholds and isolated environment.
- **Execution** — Reproducible commands, actual run scope, observer method, requested and completed work, attempts, failures, skips and cancellation.
- **Results** — Counts, resource measurements, observed effects, unsupported combinations, unresolved risks, independent network evidence and real spend.
- **Review** — Verdict, affected claims, regressions, cleanup, recovery, invalidated evidence and next action. Mark missing or unrun checks explicitly.
