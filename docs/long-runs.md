# Long responses and long conversations

[Roadmap](../ROADMAP.md) · [Rules](scenarios.md) · [Example recipe](../examples/long-run.yaml) · [Verification](verification.md)

**Design and qualification** · [M15A](../phases/03-behavior.md#m15a) generates one large reply. [M18A](../phases/03-behavior.md#m18a) drives many exchanges. [M45A](../phases/07-delivery.md#m45a) measures sustained behavior. The three gates answer different questions. See the [running commands](generators.md) and [M15A measurements](../evidence.md#run-m15a) for L01–L04. See the [qualification guide](qualification.md) for the complete matrix, including the multi-day test and the separate two-hour observation window.

## A recipe someone could actually write

The proposed visual flow in M24 starts with **New → Long response**. Set a chapter count, drag a smaller loop into each chapter, choose three weighted labels, place a numbered marker at the end and set delivery to 1 KiB every 5 ms. The preview shows the first and last chapters, an estimated range of sizes and time, and the winning limit. Now attach that generator to a message match or run it every thousandth turn.

The [field report](../examples/long-run.yaml) implements the reply generator. Run its [conversation driver](conversations.md) to alternate ordinary requests with long generated reports. One report contains 10,000 headings, 80,000 varied rows and 10,000 closing markers. A 10,000-turn run includes 10 reports and 9,990 short replies. The recipe is small enough to review in a diff. A bad client that trims the end can be detected by the missing `[END-10000]` marker. A missing middle row requires a count and digest as well.

### One very long reply

For a single response, use the [1 GiB design example](../examples/one-gib.yaml). Each iteration emits an ASCII prefix, just enough filler and a numbered suffix followed by exactly one LF. For index 1, the prefix occupies 8 bytes, the suffix 6 bytes and LF 1 byte, leaving 1,009 bytes of filler. Recalculate for every index. A reader checks the two matching indices, expected next index, line size and total count. This catches omission or duplication even if total length is unchanged.

The default target is 1,048,576 lines × 1,024 bytes. Start small with 16 lines for 16 KiB or 1,024 lines for 1 MiB. Change the expected count, decoded bytes and last suffix together, then recalculate the digest for that size. Compare the result to the varied report to expose compression effects. Request streaming on a synthetic high-limit model with an adequate decoded and wire budget. Never relax host safety limits or configure a real provider to satisfy an oversized test.

### Authoring controls

| Choose | Available patterns | Why |
| --- | --- | --- |
| Shape | Paragraph, code, chat, CSV, list, table, JSON object or array, NDJSON, Markdown with nested blocks, mixed content | Exercise syntax highlighting, parsers, tables and scrolling |
| Variation | Exact repeat, sequence, range with stride, cycle, shuffle, weighted choice, seeded grammar, template with counters, bounded product, sampled fixture rows | Compare easily compressed runs with diverse content and realistic structure |
| Content | Custom paragraphs, synthetic names, logs, timestamps, patches, math, citations, RTL text, combining marks, non-Latin scripts, emoji, very long unbroken words, empty lines | Find rendering, segmentation, search and copying failures |
| Volume | Items, lines, messages, UTF-8 bytes, Unicode scalars, graphemes, estimated tokens, exact tokenizer budget, elapsed virtual time | Keep units explicit. Record tokenizer identity for exact counts |
| Pace | Immediate, fixed bytes per interval, words per second, first-byte delay, ramps, typing bursts, jitter, long pauses, heartbeat-only intervals | Reproduce both slow output and incoming bursts |
| Intervention | Pause at marker, mutate a pending iteration, skip, stop after current structure, truncate raw bytes, cancel, resume locally, fork | Preserve already sent bytes and label divergence |
| Validation | Expected markers, per-section counts and digests, grammar validity, parse completion, usage, timing, maximum retained bytes | Verify a huge response without snapshotting it in memory |

More presets should stress one huge line, millions of small records, long reasoning followed by a tiny answer, repeated tool arguments, code fences spanning chunks, changing languages, wide tables, streaming patches, duplicate passages and alternating dense and sparse output. A realistic run mixes short acknowledgments with rare giant replies. Check that the synthetic profile can accept the resulting history. A small rolling message count alone does not bound context bytes. Keep a simple repeated word as a separate baseline.

## Loop semantics

1. Use one-based indices. `repeat(0)` emits nothing. `range` has an exclusive end and a nonzero signed step. `for_each` traverses a frozen collection in declared order. Provide zip, bounded product and chunked fixture reading. Validate integer overflow before multiplication.
2. `while` checks before entering. `until` checks after one iteration. Each needs a finite iteration limit. `break` and `continue` target the nearest loop unless a declared enclosing label is given. Distinguish loop-local values from explicit state updates. Block recursive subflows and unbounded template expansion.
3. Count each entered iteration and each body action, including nested loop entry and each selection, against a shared per-reply step counter. Empty bodies and wait-only cycles still cost steps. The example uses 10,000 × (1 outer iteration + 3 outer actions + 8 × (1 inner iteration + 2 actions)) = 280,000 steps. Never reset the parent budget inside a child.
4. A continuous mode can run until the operator stops it, subject to an explicit run lease, quotas and periodic checkpoints. Display the configured stop conditions before launch. Every unattended run needs a finite hard stop and a maximum no-progress interval measured on a real clock even with virtual time paused.
5. The effective limit is the most restrictive applicable host, project, run, actor, request or provider limit in each unit. Account for the client's output limit. A low limit can produce a provider-specific length stop. Exceeding a safety cap halts generation even in fault mode. Never report a truncated run as a successful exact-size run.

### Size contracts

- Pick one primary target. For “exactly 1 MiB” count decoded UTF-8 content before JSON escaping or SSE framing. Report rendered body bytes and transport counters separately. Binary, compressed and base64 content need separate counters.
- Reserve closing syntax, respecting quotes, escaping and separators. Fill residual space only with declared padding valid for the format. If a complete value cannot fit, reject the exact request during planning or fail explicitly. An intentional invalid cut belongs to fault mode.
- Do not equate characters, bytes and tokens. A tokenizer can merge across chunk boundaries. An exact token mode must use a pinned algorithm with tested boundaries, a bounded two-pass strategy or a verified pretokenized fixture. Unsupported exact counting fails before running. An estimate is labeled on screen and in the report.
- For valid JSON and SSE, a logical text event contains valid text. To test a fragmented character, split the encoded bytes downstream and check the actual receiving decoder. An ordinary HTTP client may coalesce writes.
- A server can pace output or stop producing it. It cannot force a closed SDK connection to resume. A resumed request requires a supported cursor or a new explicit turn. Mark a reissued request separately from byte-exact replay.

## Bounded execution

A generator yields the next small block only when a sink has capacity. Keep a loop stack, immutable recipe, local counters, random streams, tokenizer carry, serializer state and a small pending buffer. Share immutable fragments. Never allocate an expanded loop or assemble an entire response to compute a length. Use streaming HTTP where legal or a bounded count pass and deterministic regeneration for a required length. Disable incompatible modes.

Compute an incremental digest, byte and record counts, a sparse marker index and bounded first/last previews. Use a byte-limited queue per subscriber. Disconnect or signal a gap to lagging inspectors without changing provider behavior. An observer should never silently turn a constant-memory generator into an in-memory transcript. Put large artifacts on a separately budgeted private spool with cleanup, retention and a visible full-disk policy.

A checkpoint holds the scenario and generator versions, ordinal stack, next action, emitted counters, input digest, clock, selected choices, pending tools, state revision and serializer boundary. Save at safe boundaries with atomic replacement and retention. Resume only after verifying pinned inputs. A hash alone cannot recreate a private input. Keep immutable synthetic recipes or require the missing artifact. To seek without a full transcript, restart from an indexed checkpoint and regenerate the requested window.

## Conversations

[Run and inspect the example](conversations.md). The driver plays the caller and submits successive requests. The server never invents a user request to advance a single HTTP call. For real applications the driver uses an explicit test adapter and observes what the app forwards. For protocol benchmarks it constructs a chosen history directly. Record which layer was exercised.

| Strategy | What to test |
| --- | --- |
| All prior messages | Track cumulative bytes. A constant-sized turn appended to full history can produce quadratic total traffic. Estimate before launch. Stop at the profile's context boundary. |
| Last N turns or token window | Pin required instructions and complete call/result pairs. Compare the actual retained window before and after eviction. |
| Compacted history | Check whether a summary retains current facts, retires corrections and separates actor scopes. Keep source turn references. |
| Retrieval | Insert known markers, distractors and near duplicates. Assert which excerpts returned, at what rank and under which identity. |
| Provider continuation | Send only the new input and scoped previous ID where supported. Expire or delete a reference and verify recovery. |
| Branch and merge | Fork two actors at turn 200, edit the same fact differently, join with a declared policy and check branch leakage. |

**Fact probe.** Give conversation A a synthetic order number at turn 1. Correct it at turn 401. At 800 request the current value. Plant a different value under account B. Assert what was actually presented to the model and what the client displays. A mock that always answers the expected value cannot demonstrate memory. Use a rule that depends on the observed request, visible retrieved data or verified stored continuation. Track a missing observation as unknown.

Allow repeated user messages, scripted edits, random walks over allowed topics, tool-result feedback, looping until a file condition, delayed inputs, session churn, approvals, refusal, agent delegation and scheduled context overflow. Guard repeated tool requests by a fingerprint of actor, action, relevant input and state progress. A deliberate repetition test can raise the guard within hard limits. Include graceful stop, drain, abort and restore controls.

## Workloads

The [qualification manifest](../checks/qualification.json) freezes numeric budgets and reference hardware before measurement. Rehearse small versions first, then record each full target separately. L01–L04 start in M15A, L05–L07 in M18A and L08 in M45A. Regressions scale with the feature under test.

| ID | Full case | Independent checks |
| --- | --- | --- |
| L01 | Emit 0, 1, 4,095, 4,096 and 4,097 bytes, then 1 MiB and 64 MiB as text | Count and digest decoded output across multiple chunk sizes. Validate exact-fit and impossible padding cases. |
| L02 | 100,000 complete JSON records plus the nested report in the example | Incremental parser, stable keys, final separator, marker positions and digests. Test combining marks and a single huge line. |
| L03 | Stream 1 GiB synthetic content into a bounded counting consumer | Measure peak and settled server memory independently of client buffers. Repeat using low and high variation. Never require a 1 GiB chat UI buffer. |
| L04 | Stall and cancel at the first, middle and final block. Pause the clock and disconnect an inspector | Bound pending bytes, cancellation latency, open handles, spool residue and orphan tasks. |
| L05 | 10,000 short and long turns with the example driver | Exact rule counts, headers, rows, rolling-window bounds, unique receipts, correct identifiers and time. |
| L06 | Context limit minus one, exactly at limit, plus one and repeated compaction at multiple boundaries | Verify forwarded fields, current fact, suppression of obsolete value and separation of two accounts. |
| L07 | Restart at a checkpoint, during generation and after a tool effect before acknowledgment | Compare decisions, counts and output after restore. No unsafe replay. Surface genuinely unknown deliveries. |
| L08 | 100,000 synthetic turns over several virtual days, then a separate two-hour wall-clock soak with 16 independent conversations, a slow observer and cancellations | Sample resources over time, after eviction, after stop and after a second wave. Compare headless and observed runs, fair progress, no leaks and exact reported work. |

Record requested and actual duration, seed, concurrency, target sizes, dropped samples, host limits, first and last progress, RSS, allocator counters where available, file descriptors, disk, egress and time to settle. A plateau requires measurements across increasing lengths and repeated waves under the same active limits. A small final RSS cannot hide a large peak. Limit claims to tested combinations. Keep real clocks for performance and virtual clocks for behavior.
