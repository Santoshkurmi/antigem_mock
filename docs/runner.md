# Offline test runner and CI

[Example matrix](../examples/suite.json) · [Reviewed pack](../examples/conversation.pack.json) · [Runner library](../crates/core/src/runner/mod.rs) · [Independent checks](../checks/runner.py)

The runner applies a deterministic matrix to the [logical text pack](packs.md). Each case gets a fresh scenario and position. It constructs normalized inputs, sets the provider and temperature, supplies account, version, attempt and seed hints and compares observed status and text to the approved turns. This measures logical replay. Native HTTP, transport timing, live credentials and SDK compatibility require separate evidence.

## Try the example

Use the [prepared locked cache](replay.md#run-a-turn). The CLI works with `--no-default-features` except for the server and signal handler. In the repository root run these commands.

```sh
cargo build --release --offline --locked --no-default-features
bin=target/release/antigem-mock
suite=examples/suite.json
pack=examples/conversation.pack.json
"$bin" test validate "$suite" "$pack"
"$bin" test dry-run "$suite" "$pack"
"$bin" test run "$suite" "$pack" --format text
```

Expect eight cases, 12 total attempts, 52 eligible pairs and 40 excluded combinations. The two mandatory cases must be selected. The dry run performs no case execution. A changed suite or pack changes its digest. The output omits pack contents, response text, credentials and local file paths. Supply synthetic account labels and a shareable title.

## Pinned offline CI recipe

Run in a fresh isolated Linux x86_64 job with Rust 1.97.0, Cargo.lock and an offline registry cache. Use one private artifact directory per job. Preserve the original process exit code even when publishing a JUnit report locally.

```sh
set -eu
umask 077
cargo build --locked --offline --release --no-default-features
bin=target/release/antigem-mock
suite=examples/suite.json
pack=examples/conversation.pack.json
dir=$(mktemp -d)
echo "Artifacts in $dir"
result=0
for shard in 0 1; do
    path="$dir/shard-$shard"
    code=0
    "$bin" test run "$suite" "$pack" --shard "$shard/2" >"$path.json" 2>"$path.log" || code=$?
    if [ "$code" -eq 2 ]; then exit 2; fi
    if [ "$code" -ne 0 ]; then result=$code; fi
    "$bin" test export "$path.json" junit >"$path.xml"
    "$bin" test export "$path.json" text >"$path.txt"
    "$bin" test export "$path.json" spans >"$path.spans.json"
    "$bin" test coverage "$suite" "$pack" "$path.json" >"$path.coverage.json"
done
exit "$result"
```

Use exit 0 for success, 1 for failed or different cases, 2 for invalid input or I/O and 3 for an interrupted run. The CLI does not create report files automatically. A partial JUnit export has an explicit error case. The spans export is a local JSON object with per-case virtual time, status, attempts and totals. It has no background exporter, listener or remote destination.

## Matrix and budget

The version 1 contract accepts up to 16 distinct values per axis, at most 2,048 Cartesian candidates, 32 mandatory cases, 128 selected cases, 256 attempts and 16 MiB of combined pack bytes across the selection. A capability filter permits OpenAI v1, Anthropic 2023-06-01 and 2026-10-21, and Gemini v1beta and v1. A mandatory excluded case fails validation. The runner inserts mandatory combinations in order, then repeatedly takes the case covering the most uncovered pairs. It breaks ties by seeded case ID. The ID derives from seed and all five axis values. The same case keeps its ID across shards and reduced suites.

Temperature uses thousandths from 0 to 2,000. Account and version are test identities. Virtual time uses the recorded per-turn elapsed milliseconds. The deadline applies to each case, up to 60,000 ms. The checks below are synthetic faults.

| Fault | Outcome |
| --- | --- |
| none | Compare the recorded exchange with the compiled scenario. |
| retry_once | One rejected admission consumes 5 virtual ms. With one configured retry, execute once more. With zero, report exhausted. |
| wrong_reply | Replace the first reply with a different status while preserving the approved expectation. |
| slow | Exhaust the virtual timeout without completing replay. |

A shard selects indexes modulo the shard count, starting at zero. Every case has exactly one owner. Coverage reports the pairs observed on that shard, global eligible count, excluded combinations and missing mandatory IDs. Compare the union of shards before declaring full coverage. Do not sum pair counts across shards. The offline regression copies the binary, matrix and pack to two fresh directories and checks both independently computed selections.

## Interruption, comparison and reduction

The server-enabled CLI handles Ctrl+C at the next case boundary. All builds accept `--until N` to stop after N completed cases. Save the partial JSON and pass `--resume PARTIAL.json` with the original suite, pack and shard. It checks the report checksum, exact selected prefix, suite identity, pack and shard, then skips that prefix. Retain trusted artifacts. Checksums detect changes but cannot authenticate an untrusted report producer.

```sh
"$bin" test compare baseline.json candidate.json
"$bin" test replay "$suite" "$pack" case-01709cba676e9584
"$bin" test minimize failing-suite.json "$pack" FAILED_CASE_ID >reduced.json
"$bin" test reset
```

Minimization explicitly replays the requested case and emits a one-case suite only for a failure. Use `pack minimize` for a failing turn in a pack. Report comparison includes matrix and pack identity, changed case IDs and the first changed ID. The headless command starts fresh on each invocation. Reset acknowledges that no persistent CLI session remains and never deletes files.

## Studio and local management

Open **Test runner** as owner. Load the example or supply a reviewed JSON pack and edit the matrix. Dry run before starting. Pause after zero means no scheduled pause in Studio. A case bookmark is local to the current view. Keep a baseline to compare a later result. Use the trace panel to replay or reduce a failure. **Save accessible report** renders a static, script-free table through SolidJS, with headings, row and column headers, checksums and replay instructions. JSON, JUnit and spans remain available without a browser.

GET `/control/v1/runner` with the owner credential for the revision, running flag, temporary host status and last completed or interrupted report. POST a JSON object with suite, pack and command. Use the current expected revision for run, open, reset and cancel. No automatic retries. A lost run response can be recovered using GET. Another run with an old revision fails. A reset detaches unfinished work and stops the temporary listener.

| Command action | Additional inputs |
| --- | --- |
| example | None. Read the checked-in suite and pack. |
| validate, dry_run | Supply suite and pack at the top level. |
| run | Optional command fields shard (index and count), until and resume. |
| replay, minimize | Case id. |
| compare | Left and right reports in command fields left and right. |
| coverage | Report with matching pack and suite. |
| export | Report and format json, text, junit or spans. |
| open | Supply a verified pack. Starts one temporary data listener for 120 seconds on numeric loopback and returns a scope-limited test key once. |
| cancel, reset | No additional fields. Cancel retains a partial report. Reset clears the last result and stops the child service. |

The complete request must fit the ordinary 1 MiB JSON limit. Only the synthetic example and explicitly selected packs contain body text. Do not put returned test keys in URLs, artifacts or logs. The CLI equivalent `antigem-mock test serve PACK` uses the [standard two-listener handoff and shutdown](server.md). Both ephemeral paths use default local model visibility. A pack that references a model absent from that catalog needs a separately reviewed catalog for wire replay.

## Rust API

The socket-free `antigem-mock-core` crate exposes `runner::Runner::new(Suite, Pack)`, validate, dry_run, run, replay, coverage, minimize, reset and last. Run accepts a Shard, an optional prior Report and a callback that can stop before any case. Report exposes verify, pass, failures, compare and export. See the [typed caller](../crates/core/tests/runner.rs). The `antigem-mock` library re-exports this interface and offers `server::serve_pack` with the server feature. Call it on its own thread outside a Tokio runtime. No standalone dependency on the optional inference companion is needed.
