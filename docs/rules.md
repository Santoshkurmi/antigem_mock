# Response rules v1

[Hello](../examples/hello.json) · [Retry sequence](../examples/retry.yaml) · [Request example](../fixtures/hello-request.json) · [Safety](safety.md)

## First match

Build the [CLI](replay.md#run-a-turn). From the repository root run the following commands.

```sh
target/release/antigem-mock validate examples/hello.json
target/release/antigem-mock explain examples/hello.json --request fixtures/hello-request.json
target/release/antigem-mock serve --scenario examples/hello.json
```

The example matches the exact last user text `Hello` on `demo-a`. The explanation prints the selected ID `greet`, revision, slot and candidate reasons. It never prints request text or reply content. A CLI explanation uses a fresh cursor, OpenAI provider identity and a permissive synthetic capability profile. It evaluates the supplied request offline, without checking a running server's catalog. Exit 0 means a winner, 1 a miss, tie or exhausted sequence, and 2 invalid input.

Use the server's [data key](server.md) to POST a JSON chat request to `/openai/v1/explain` or `/openai/v1/simulate`. Both enforce the active catalog and key. Explain is read-only and returns a decision. Simulate returns a provider-independent plan and commits its sequence position. A simulated 429 here is an error plan inside the response, separate from delivery on a native provider route. A miss, ambiguity, exhausted sequence or absent scenario returns 409 on these diagnostic routes.

## Author a rule

Use schema `antigem.rules/v1`, a short ID, positive integer revision, `on_miss` policy and 1–256 rules. Rule IDs are unique and restricted to 1–64 ASCII letters, numbers, hyphens and underscores. Give each an integer priority. A normal rule has a [guard](matching.md) with one or more comparisons, optionally nested. Compare `provider`, `model` and `last_user.text` with `eq`. Literal `contains` is available for text selectors. Values are case-sensitive, numeric coercion is disabled and an empty substring is invalid. Text parts join with a newline. The ID is matched as supplied, including aliases, after the model's visibility is checked.

The highest matching priority wins. Equally ranked winners produce `ambiguous_match` and consume nothing. Distinct non-overlapping rules can share a priority. Diagnostics identify the first failed field or a lower priority. A miss is `no_match` under `on_miss: fail`. Demo mode requires both `on_miss: demo` and exactly one explicit `catch_all: true` rule without a guard. Fallback runs only on a miss. An exhausted or ambiguous match never falls through.

A rule supplies exactly one of the following.

- `actions` describes a reusable response. Use one or more text actions or a single JSON value, then optional fixed usage with nonnegative input and output counts, then finish with stop, length, failed (scripted generation failure) or interrupted (deliberate streaming failure). An error response consists of a single error with a 400–599 status, safe code and optional retry_after_seconds.
- `sequence` holds 1–128 action arrays. The zero-based slot is local to this scenario, rule, test key, run and actor. Without stateful sessions there are 512 active key, run and actor combinations per scenario. Replacing the scenario clears this table. On exhaustion choose fail (default), repeat_last or cycle. Reserve once on acceptance. A client retry is another attempt, even after the connection drops. A preview never advances the position.

For shuffle, weighted alternatives, force and tapes see [selection controls](probability.md).

The [retry example](../examples/retry.yaml) emits a 429 plan, then JSON and usage, then reports exhaustion. Changing `exhaustion: fail` to `exhaustion: cycle` makes the fourth selection the second plan again. Each plan allows up to 512 steps with the standard input and output bounds. Metadata and extensions do not confer any execution authority.

## Edit while running

Use the control listener and an owner bearer credential. GET `/control/v1/scenario` reports the active ID and revision, or revision zero if absent. POST to the same path with a JSON object containing `expected` set to that number and `scenario` holding the complete new document with a strictly larger revision. A stale revision returns 409. Invalid input returns 400. A valid update atomically swaps the scenario and resets its sequence positions. Accepted plans are already owned by the request and cannot be rewritten retroactively.

For recovery, submit the prior reviewed document with a fresh revision or restart using a known-good file. There is no automatic watch, persistence of positions, content recording or fallback to a real endpoint. For more complex examples see [weighted replies](probability.md), [session recovery](sessions.md) and [the scenario design](scenarios.md).
