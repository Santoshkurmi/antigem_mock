# Branching conversations and delivery receipts

[Scenario example](../examples/lost-confirmation.yaml) · [Independent observer](../checks/sessions.py) · [Rules](rules.md)

A scenario with a session declaration gets an isolated state machine. A scenario without one keeps the existing key-scoped sequence behavior. Start `target/release/antigem-mock serve --scenario examples/lost-confirmation.yaml`. The example proposes tools on `demo-b`. Only offer synthetic tools. The [observer](../checks/sessions.py) uses an in-memory dictionary and never opens the proposed path.

## Name and isolate a run

Each request must authenticate first. The server combines the test key, run and actor to select a session. A header cannot change the owner of a run.

| Field | Use |
| --- | --- |
| `x-mock-run` | A short synthetic name. Omitting it uses the configured metadata field, a supported stored reference or default. |
| `x-mock-actor` | A synthetic participant, default main unless inherited. |
| `x-mock-version` | Optional optimistic integer version. A mismatch rejects the attempt. |
| `x-mock-operation` | An optional operation ID. The same run cannot reserve the same ID twice. Limit 128 remembered IDs. |

Use ASCII letters, digits, hyphens and underscores, at most 64 characters. Never put a credential or real user identifier in these fields. For clients that cannot set request headers, configure session.metadata_key to name a body metadata member. Provide a separate test key per independent consumer. A session starts at version zero. Accepted reservations advance the version and successful HTTP responses include x-mock-version.

A stored Responses or Gemini interaction can carry forward the internal run ID and version. Cross-account access, conflicting run or actor labels and stale references cannot continue that state. Stateless Responses still supports independent children of the same parent. To branch a live state machine, fork a checkpoint explicitly and send explicit context to the new target.

## Design a transition

```yaml
session:
  initial: start
  ttl_seconds: 600
  max_turns: 20
  history: 32
  metadata_key: conversation_id
  states:
    start: {expect: [begin], wait_ms: 250}
    checking: {set: {review: true}, expect: [approve, decline]}
    done: {terminal: true}
```

On a rule put `state: start` and `transition: {at: response_finished, to: checking}`. State is an additional guard. Use the selectors state, turn, vars.review, last_rule, run and actor. Entry actions set bounded scalar values. The current state's wait_ms delays its response by up to 10 seconds. Expect lists constrain the allowed winning rule IDs. Empty lists impose no restriction. A terminal state rejects new turns. Returning to a previous state is a loop subject to max_turns and the session TTL.

| Boundary | Meaning |
| --- | --- |
| request_reserved | Take the transition when choosing a valid response. Retain it if the stream is deliberately lost. |
| response_finished | Apply on successful local body production. No proof of remote receipt. |
| call_committed | The rule proposed portable calls and the producer reached its terminal boundary. Wait for matching results. |
| result_observed | The client provided a result batch for a matching pending group. |
| effect_verified | Wait for the trusted operator's verify command after an independent probe. A tool result alone cannot verify the effect. |

Only one turn can be pending per run. A concurrent request sees turn_in_progress. The host records the branch, cursor, turn, operation and pending flag before exposing the response. A non-success HTTP rejection restores the previous branch using the advanced version. A lost transfer with uncertain delivery blocks automatic resubmission. A guarded early reservation can lead to a reconciliation state instead. Use the control plane to inspect it. An accepted terminal response is a producer observation. It is never proof that a real file was changed.

## Operator controls

Use GET `/control/v1/sessions` with the owner token. Each record includes a server-issued id, public run label, actor, pin, state, version, recent event names and recovery flags. Use the opaque id, not the user label, for mutations. POST JSON to the same path, for example `{"action":"checkpoint","id":"REPLACE","expected":1}`.

- **assert** compares an optional assert_state and expected version without changing the run.
- **checkpoint** saves a separate immutable, settled snapshot. **fork** takes a new target run label and copies a settled run or checkpoint into that branch. Pending work and unverified effects cannot be forked.
- **verify** takes the waiting transition. Use only after a separate observation of the outcome. **reset** drops the selected session or checkpoint. A live pending reservation cannot be reset. Never infer permission to repeat a real action from reset.
- **attach** binds detached state to an explicitly selected current key_id after restart, only under the identical scenario fingerprint. No old key is reissued. Indeterminate records stay blocked after attachment. Review and reconcile their external state before resetting or resuming from a prior settled checkpoint.

New runs pin the active scenario. Later rule reloads cannot silently alter their guards or steps. Use a key with pin_catalog for an immutable model list too. The ledger holds at most 128 runs and checkpoints, 128 history entries and 32 variables of at most 256 serialized bytes per run. TTL is 1–86,400 seconds, refreshed on reservation. Revoking a key removes its attached state. The tool ledger has separate bounds and is never a durable authorization.

## Optional recovery file

On the Linux target create a trusted private directory with mode 0700, outside source control. Add `--state PRIVATE_DIRECTORY/sessions.sqlite`. Default operation writes no session files. Use a new file or a private regular single-link file. The worker holds an exclusive file lock. The system SQLite development library is required by the server build.

The v2 database stores only bounded simulation state and synthetic fixture fields. It has no raw requests, replies, owner tokens, test keys or execution grants. Protect user-authored values regardless. Synchronous commits occur before sending. The storage limit per record is 64 KiB. A failed final write blocks later session work. On restart all records are detached. Prior pending calls or in-flight deliveries are indeterminate. Provider output stores and raw tool payloads remain ephemeral.

For a v1 table, the server reserves a new 0600 sibling with extension `v1-backup` before writing a SQLite snapshot. It checks the file identity and syncs the file and parent directory before the v2 transaction. Existing names, including dangling links and empty files, stop migration. Newer schemas are refused.

If the disk fills or the writer stops, treat the backup as incomplete until verified. Stop both processes and preserve all files, including any journal. On private copies, check SQLite integrity, schema version and the expected runs. Never replace a good backup with an unverified file. Move the conflicting name aside in private storage, free space and retry migration from a verified v1 copy. For rollback, keep the newer database and open a separate copy of the compatible backup with its matching reader. Do not copy a database during active writes. See the [recovery checks](../checks/boundaries.py).

The [lost-confirmation case](scenarios.md#lost-confirmation) demonstrates the difference between a recorded proposal, a reported result and a verified state change. Nothing in this example is an instruction to execute a real tool.
