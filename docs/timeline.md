# Virtual time and decision replay

[Try the race](../examples/timeline.json) · [HTTP timing](streaming.md) · [Lost confirmation](scenarios.md#lost-confirmation) · [Check the observer](../checks/timeline.py)

Use a timeline to reproduce one particular sequence of simulated events. Use the live provider clock to pause actual clients between responses. A timeline records the decisions supplied to it. The server keeps bounded diagnostic metadata by default. It never silently copies a chat to disk.

## Run the race

```sh
mock=target/release/antigem-mock
"$mock" timeline examples/timeline.json
mkdir -m 700 .private
"$mock" timeline examples/timeline.json --save .private/race.trace
"$mock" trace .private/race.trace --against examples/timeline.json
"$mock" trace .private/race.trace --bytes
```

The linter returns at virtual millisecond 20. The indexer takes 60. At 60 the cache expires, the deadline fires, the indexer completes, and the join releases the reviewer. The writer buffers 18 bytes and commits six before a disconnect. At 65 the retry fires. At 70 the writer confirms the result once. Clients can check a complete JSON response or intentionally partial application bytes. The output command concatenates the committed bytes without adding a separator.

Try swapping the first two entries in a copy of the JSON. The two arrivals have different actors, no dependency and the same timestamp. Compare the copy using `trace .private/race.trace --against COPY.json`. Strict mode reports an order mismatch. Repeat with `--semantic` to accept that independent swap. Changing the input still fails. No command modifies an existing archive.

## Author a synthetic schedule

Use a JSON document with `schema` set to `antigem.timeline/v1`. Safe YAML is available with the YAML feature. Validate with `antigem-mock validate SCRIPT`. Use synthetic IDs from 1 to 64 ASCII letters, digits, underscores and hyphens. Credential prefixes are reserved.

- Set `id`, `profile`, positive `profile_revision` and `scenario_revision`, an unsigned `seed` and a `step_limit` of 1–512. A seed alone cannot restore a run. Keep the exact outcomes and revisions.
- Define 1–512 `events`. Every event has a unique `id`, an `actor` and a `kind`. Kinds are `arrival`, `completion`, `output`, `timer`, `expiry`, `deadline`, `retry`, `manual`, `fault`, `effect` and `lost`. A loss fences later steps from that actor or participants waiting on the loss. Effects require `state_revision` and describe prior evidence only.
- Use `depends` for a list of prerequisite event IDs. Events of the same actor implicitly follow declaration order. The optional top-level `barriers` table maps names to lists of required events. Set `barrier` on the waiting event. A missing member, unknown barrier, missing dependency, lost actor and cycle have distinct diagnostics.
- `at_ms` is an absolute lower bound. `after_ms` starts at the last prerequisite, or zero when there are none. The later bound wins. At equal times, ready expiries precede deadlines, then declaration order breaks remaining ties. An expiry record does not cancel future entries automatically. Script the caller's retry, failure or fallback explicitly.
- Preserve `rule`, `draw`, `intervention`, `fault`, `artifact` and `state_revision` wherever applicable. Copy the selected draw from the [inspector](probability.md). Link an artifact by ID to `artifacts` with a positive `revision` and inline synthetic `data`. No filenames or network locations are resolved.
- `input` and `output` hold reviewed JSON. The application representation defaults to compact JSON with sorted object keys for non-null output. Set `bytes` to specify exact UTF-8 text or SSE framing instead. Set `committed` to the accepted byte prefix, including zero for a buffered but unsent record. The count can split a UTF-8 character. A response can be assembled from multiple entries.
- The optional `commands` array accepts up to 1,024 instructions. With no commands the engine runs to idle. A stopped prefix remains inspectable and can be archived. Steps are counted globally across commands. The virtual horizon is 365 days. The [input limits](replay.md) still apply, and the complete archive is limited to 4 MiB.

| Instruction | Stop point |
| --- | --- |
| `{"op":"pause"}` | Keep the current state |
| `{"op":"step"}` | One ready event, advancing to its time if needed |
| `{"op":"advance","ms":100}` | All events through the next 100 ms, inclusive |
| `{"op":"until","event":"observed"}` | The named event has just executed |
| `{"op":"idle"}` | No work remains. A deadlock or exhausted budget fails the command. |

The Rust [timeline](../crates/core/src/timeline/mod.rs) exposes the same operations one at a time. Snapshots include virtual time, steps and pending count.

## Check or fork an archive

A normal invocation prints `antigem.diagnostics/v1` metadata without inputs, outputs, digests or artifact content. Passing `--save NEW_FILE` opts into storing the **entire supplied synthetic recipe**, including unevaluated entries. Review every field first. A new file uses mode 0600 on Unix. Keep it in a private directory. Delete it locally to discard the material.

An `antigem.trace/v1` JSON Lines file stores the clock version, optional parent digest and checkpoint ID, the reviewed recipe, causal frames, buffered and committed lengths, output digests and a final count, clock and checksum. A checksum catches damage. It provides no proof of origin. Use trusted inputs. Playback validates the whole file and recomputes its deterministic schedule before exposing any bytes. A crash or short write can leave an incomplete file. Preserve it for diagnosis and write a fresh archive to a different filename. Unsupported versions are rejected.

```sh
cp examples/timeline.json .private/branch.json
# Edit only events after observed, for example the final bytes field.
"$mock" timeline .private/branch.json --fork .private/race.trace --at observed --save .private/branch.trace
"$mock" compare .private/race.trace .private/branch.trace
```

A fork reconstructs the scheduler from the immutable prefix. It checks committed output, revisions, causes and prior artifact contents before accepting changes to the future. Archive playback has no executor, network client or tool callback. The [lost confirmation test](../checks/timeline.py) runs a synthetic observer once, stops the server and reproduces its exact interrupted SSE prefix and normalized JSON records twice.

Strict comparison checks the schedule, inputs, decisions, output and commitments. Semantic comparison permits reordering independent simultaneous events and renaming only explicitly declared scalar JSON pointers such as `/output/call_id` and `/input/reply_to`. The mapping works both ways across events. Two IDs cannot collapse to one. Opaque byte strings and partial byte commitments remain exact. Undeclared differences still fail. Declare volatile paths in the source recipe before recording.

The first difference returns exit 1 with a zero-based index, event identifier when available and field category. Usage errors, malformed records, missing artifacts, unsupported versions or impossible checkpoints return 2. Success returns 0.

## Pause a real local client

Use the owner listener and owner bearer from the [server guide](server.md). GET `/control/v1/clock` returns the clock revision, provider time, paused flag, number of registered future waits and earliest and latest due times. POST a JSON command to the same route.

```json
{"id":"freeze","expected":0,"op":"pause"}
```

Give each new command a fresh ID and use the revision returned by the previous command. A stale revision or changed payload under the same ID gives 409. Exact retries in the last 128 commands return the original result.

| Operation | Live scope |
| --- | --- |
| pause, resume | Freeze at the current provider millisecond or resume monotonic progression |
| advance | Add `ms` to the paused clock |
| until | Move to absolute `ms` without rewinding |
| step | Move to the next registered due time, releasing simultaneous waits together |
| idle | Move to the latest currently registered due time |

The clock is shared by all test accounts on the instance. It drives time guards unless overridden by a hint, selected latency, session waits, scheduled stream headers and records, and generated item delays. A paused clock still permits zero-delay responses. Seeded client examples can request exact windows through [time hints](probability.md). Authentication, host timeouts, session retention and wall safety limits keep running even while paused.

A live command releases waits already visible to the server. A later network read or a newly registered timer can require another command. Wait for the expected registrations before stepping. Socket writes, Hyper buffering, packet boundaries, OS scheduling, real deadlines and the order in which independently running clients read their data have no deterministic timing guarantee. Use the explicit timeline for exact ordering. Resume the clock after an experiment or restart the instance.
