# Run thousands of turns from a short recipe

[Long workload](../examples/long-run.yaml) · [Correct a fact](../examples/memory.yaml) · [Branch and call a tool](../examples/tool-driver.json) · [Independent checks](../checks/conversations.py)

Use the default Rust build from the [setup guide](replay.md). The driver launches an ephemeral OpenAI-format HTTP listener on numeric loopback, connects to it, reads the actual response and supplies the next message. Each actor has its own generated test key. The process has no configurable remote destination and does not load an SDK profile.

```sh
mock=target/release/antigem-mock
"$mock" run examples/tool-driver.json
"$mock" run examples/memory.yaml
"$mock" run examples/long-run.yaml
```

The last example generates 10,000 exchanges, including ten streamed reports. Each report carries 10,000 chapters and eight varied observations per chapter. The reader checks every header, row, end marker and final SSE record. It keeps a small text prefix and an incremental digest. The final summary counts logical reply bytes separately from HTTP body bytes.

The result label `protocol_client` means this program chose the history. A real editor or SDK may forward different context. Point that client at [serve](server.md) to inspect its behavior separately.

## Design the caller

Add a driver to an [ordinary rules file](rules.md). Give the root `limits.turns` a sufficient finite budget. The hard limit is 100,000. The driver owns its conversation state. Run a separate client for scenarios using the server's [session state graph](sessions.md).

```yaml
driver:
  actors: [left, right]
  model: demo-a
  think_ms: 50
  history: {strategy: rolling, maximum_messages: 12, maximum_units: 2000}
  repeat:
    times: 20
    index: turn
    user:
      every: 5
      then: "Review ${turn}"
      otherwise: "Observation ${turn} for ${actor}"
  steps:
    - at: 3
      messages: [{role: developer, content: "Use fixture data."}]
      choices: ["Keep going", "Summarize"]
    - every: 7
      if_last: "Next."
      user: "Show the earlier observations"
  checkpoint: {every_turns: 5, keep: 3}
  stop_on: [assertion_failure, repeated_pending_call, operator_stop]
```

- Turns start at one and alternate between declared actors in order. Use `${turn}` for the global turn, `${actor}` for the actor and `${visit}` for the actor's own visit number. The server also gets `x-mock-event` equal to the global turn. Use a [capture](templates.md) to insert that number in a reply.
- A step selects one turn with `at` or multiples with `every`. Optional `actor` and `if_last` constrain it further. A step may add system, developer, user and assistant messages before the final user prompt. Two matching steps are ambiguous and fail. Use `user` to replace the normal prompt or `choices` for a seeded choice. Pass `--choice 3:1` to choose the second entry on turn three. An invalid index or unused choice fails.
- `instructions` pins one developer message. `think_ms` advances simulated time before each turn. `stream_every` selects a positive interval for streamed Chat Completions. Zero keeps plain responses. Use `max_output` for a request limit. The `long-text` model selects the large-response catalog. Other model names use the demo catalog.
- Use `expect_reply` to assert a particular response. `stop_if_reply` ends a branch at an exact text match. Root `expect` can require completed_turns, rule_hits, external_calls equal to zero and the field-report-specific per_report assertions in the long example. The reply checker uses complete text up to 8 KiB. A longer reply cannot pass on a matching prefix.
- `tools` maps allowed function names to synthetic result strings. Offer several names to test a batch. The driver accepts complete Chat tool calls, verifies IDs through the provider and returns results within the same turn. These results have no shell, plugin or filesystem access. A matching fingerprint twice without a state change stops the turn. There is a 16-call ceiling. This driver uses plain Chat replies for tool feedback. Test streamed arguments separately with the [tool fixtures](tool-calls.md).
- The run stops on a failed assertion, repeated pending call or operator stop. These safety stops always apply. Ctrl+C requests a drain after the current turn. A 90-second wall timeout guards each turn. Timing in the single-caller harness fast-forwards configured waits. The reported virtual duration is independent of elapsed host time.

## Measure the conversation window

Use `maximum_messages` from 1 to 256 and `maximum_units` from 1 to 65,536. The per-message history estimate rounds up (4 + UTF-8 bytes) / 4 separately for each text message. The provider applies its [context check](output.md) independently across the normalized request. Neither is a model tokenizer. The message count alone cannot keep a giant previous response within a context limit.

| Strategy | What reaches the server |
| --- | --- |
| full | Every retained prior exchange. Refuse a new turn if a prior reply exceeds the 8 KiB retention limit or the full history cannot fit. |
| rolling | Drop oldest whole exchanges until both limits fit. A reply above the retention limit clears the rolling tail. |
| summary | Pin the current fact markers with their source turns, plus the recent rolling tail. Reset the tail at a fact update or optional refresh_every boundary. |
| retrieval | Use the same compaction policy. Retrieve the exact requested fact key on a probe. |
| reference | Use the Responses API with store and previous_response_id. The next request supplies new messages. The provider resolves the stored prefix. A checkpoint preserves the scoped reference data. |

A fact step declares `fact: {key: order, value: A402, expected_revision: 1}`. Revision zero inserts the initial value. In an every step, use a key such as `batch_${turn}` and a value such as `sample_${actor}_${visit}` to plant unique periodic markers. A later revision must match before a correction. Use a null value to delete. Each actor has a separate table with up to 64 keys and 16 earlier markers per key. Use distinctive synthetic values. A probe specifies `probe: order` and optionally `expect_included: true`. Check [the example](../examples/memory.yaml) to see an intentionally higher-priority stale-answer rule.

**Inclusion** checks the actual normalized text at rule evaluation, including a resolved provider continuation. **Apparent recall** checks whether the answer contains the current synthetic value. A correct-looking canned answer can score recall with zero inclusion. The observer flags obsolete and other-tenant markers separately. Summary or retrieval runs refuse a stale probe, and a foreign marker fails the run. Ordinary full history or a provider reference can legitimately expose older material.

The summary aggregates original context units, forwarded units, dropped source units, summarized or retrieved additions and cached reference units across turns. Each new request counts its history again. Inspect the transcript for per-turn numbers, choices, rule decisions, effect receipts, digests, markers and virtual timestamps. Original and forwarded counts concern the initial message history of each turn. The request and wire counters also include intermediate tool exchanges. Reference reuse is a context measurement without a billing claim.

## Inspect, fork and resume

Without `--journal` the run uses an in-memory database. Opt into a private SQLite journal only for synthetic material. Its checkpoints include live conversation content, actor positions, reference data, the current recipe and catalog fingerprint, seed-derived decisions and virtual schedule. Keep the directory and its database private. Never reuse the live service's state database.

```sh
mkdir -p -m 700 .private
"$mock" run examples/long-run.yaml --journal .private/notes.db --until 1000
"$mock" transcript .private/notes.db --from 998 --limit 3
"$mock" run examples/long-run.yaml --journal .private/notes.db --resume 1000 --until 1100
"$mock" run examples/long-run.yaml --journal .private/notes.db --resume 1000 --fork .private/fork.db
```

New journals must have a fresh path. The Unix target requires a private parent directory and a single regular file. A live run holds an exclusive writer lock. After stopping, page through 1–200 metadata receipts at a time. At most 16,384 are retained. A gap indicates an older prefix or a fork whose earlier receipts live in the parent. Periodic checkpoints rotate by `keep`, with a separate latest tip between checkpoints. The driver also limits a state snapshot to 2 MiB and the SQLite main file to the smaller of the spool budget and 256 MiB. Allow space for SQLite transaction files.

Use `--resume` with the last committed turn. For an older retained checkpoint also specify `--fork` with a new journal path. A changed recipe, catalog, journal version, damaged state, missing retained record or stale starting turn prevents unsafe continuation. The digest covers the prior chain, client input, decisions, simulated times, byte counts and output digest. Volatile transport IDs and differences in the serialized size of those IDs are outside the semantic digest.

## Test interrupted delivery

```mermaid
flowchart LR
    A[Last committed turn] --> B[Write pending marker]
    B --> C[Generate and check response]
    C --> D[Commit receipt and checkpoint]
    C --> E[Interrupted delivery]
    E --> F{Verify saved prefix and effects}
    F -->|Match with explicit recovery| C
    F -->|Missing or inconsistent| G[Stop for review]
```

Try `--cancel-at 1000` with a fresh journal, then inspect its `pending` field using `transcript`. It reports unknown delivery and a reconciliation token. Check the completed turn, generator prefix and committed effect count. For this isolated synthetic test, pass `--resume 999 --recover TOKEN` with the same journal and recipe to acknowledge that exact pending record.

A partial generated reply regenerates its prefix and verifies the saved byte count and digest. No existing socket resumes. The driver checks synthetic tool fingerprints in order and returns the pinned results without applying committed effects again. A missing or conflicting receipt blocks continuation. Never treat this recovery mechanism as permission to repeat a real operation.

For a supervisor test, `--pause-at TURN:reserved`, `TURN:chunk` or `TURN:effect` reports a breakpoint to stderr after the journal write. The process waits up to 30 wall seconds for a supervisor to terminate it and otherwise exits with a diagnostic. The [recovery tests](../checks/conversations.py) force process termination and check the restored digest and effect count. Run `bash checks/conversations.sh` after the release build for the full untraced and independently audited L05–L07 workloads. The network audit requires strace with `--seccomp-bpf` support. It checks a blocked connection before tracing the full network syscall class across child processes. Kernel filtering avoids tracing unrelated file operations during the 10,000-turn run. Use the optional [rotation check](../checks/rotation.py) against the release binary in an isolated loopback namespace to exercise 16,400 turns across four accounts.
