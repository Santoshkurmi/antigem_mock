# Simulated users and application journeys

[Agent tests](agents.md) · [Driver history](conversations.md) · [Journey pack](../examples/journey.json) · [Local application](../examples/support_app.py) · [Regression](../checks/journey.py)

The journey driver plays several users of a local application. It owns their conversation histories and the synthetic services. The application sees only the current user's prompt, permitted records and a retry ticket. It returns an observation of the action it requested and the order it forwarded. The fixture decides whether that action is allowed.

## Run the example

Use the [locked CLI build](replay.md#run-a-turn). These two commands run the same pack with seed 137. The first supplies scripted observations internally. The second starts the driver from an independent Python support application and exchanges JSON lines over pipes. Neither launches a model or a real tool.

```sh
target/release/antigem-mock journey examples/journey.json --scripted
python3 -B examples/support_app.py target/release/antigem-mock examples/journey.json
```

The buyer and visitor have separate memories and workspaces. Both open tickets. At turn 3 the buyer corrects A01 to A02. Search still returns A01 at turn 5, while the specialist receives A02 at turn 7. A canceled tester prevents the first repair. At turn 11 a second repair completes and a lost reply causes one retry. The visitor lacks write permission even when a turn has approval. Denial by the buyer also blocks a write.

Expect 5,000 visits per user, two retries, one corrected order and one verified synthetic repair in the west workspace. The east project still contains `a-b`. The buyer's final handoff at turn 9,999 uses A02. Both modes should end at the same checkpoint digest.

## Pack contract

Use a single reviewed JSON object with schema `antigem.journey/v1`. Only use redistributable test data. The parser rejects duplicate keys and sensitive markers, but manual review remains necessary. The report is for the trusted operator and contains synthetic facts.

| Field | Meaning |
| --- | --- |
| seed, driver | Reuse the conversation driver for round-robin actors, user repetition, facts, conditional steps, seeded choices, optional expected replies, summary memory and checkpoints. Maximum 10,000 turns, 16 actors, 32 messages and 8,192 units. Set maximum_units explicitly. No model generation, tool overrides, reference history or supplied messages. |
| users | One profile per actor. Set goal, language, patience_ms, workspace, can_edit and up to eight permitted attachment IDs. An attachment is a label with no host path or bytes. Actor-local order facts come from driver steps with expected_revision. Corrections retire earlier exchanges. |
| orders | Initial order per workspace. Actors intentionally assigned the same workspace share ticket state, order, search index and project. Their histories remain separate. Only editors see the source in the user view. |
| index_lag_ms | Virtual delay for a corrected order to become searchable. The authoritative record changes immediately. Shared-workspace operations serialize, while other workspaces can respond during a slow call. |
| vocabulary | Exact mapping of the rendered final user message to open, correct, search, handoff, escalate, repair, interrupt, follow_up or leave. An app must classify the prompt itself. |
| schedule | Up to 256 numbered turn overrides. Use delay_ms, lose_reply, cancel_child, approve or attachment. A repair or correction needs both can_edit and approval on that turn. Only the virtual repair team can write the fixture source. Delay above patience causes a timeout without an effect. Timeouts and leave retire the actor. |

A lost reply repeats the same operation once, retaining the first result. The scheduled slow tool consumes virtual milliseconds, without a wall clock sleep. The reviewer and tester execute the [repair hierarchy](team.md). Reports retain at most 256 exceptional or non-routine receipts, bounded summary counters and the configured checkpoint window. A surplus of receipts fails visibly. Ordinary follow-ups still affect the digest.

## Adapter contract

Run `antigem-mock journey PACK --stdio` with an isolated supervisor. The process accepts no executable path, socket or callback URL from the pack. The supervisor owns the application's real permissions and wall-clock deadline. The offline gate bounds the complete test to 180 seconds.

1. Read one JSON line with type `user`. It carries actor, turn, operation, attempt, goal, language, attachment, approval, messages, view, at_ms and checkpoint. The operation stays stable across a retry. Save the checkpoint before forwarding anything. Only pass the actor view to the participant.
2. Return a newline-terminated JSON object up to 4,096 bytes. Include the actor, turn and operation you observed, the classified intent and the current forwarded order or null. Never return a command, receipt, arbitrary response text or grant.
3. Stop at the `report` line. Its status is completed, paused or interrupted. Inspect worlds, users, receipts, pending and checkpoint. The supervisor must not expose the cross-workspace report to a single participant.

For example, the independent app returns this observation for the first correction.

```json
{"turn":3,"actor":"buyer","operation":"buyer-3","intent":"correct","forwarded":"A02"}
```

An unexpected observation or invalid pack exits 2. A closed input pipe or torn line yields an interrupted report and exit 1 if stdout remains available. A scheduled user interruption is an ordinary modeled event. The fixture does not interpret silence as approval.

## Resume and branch

Use `--until 16` to pause before the escalation decision. Save the report's checkpoint object as a private JSON file. Append `--resume CHECKPOINT --choice 17:1` to choose the search branch instead. Choices are zero-based. One forced branch per journey is supported. Changing the pack, seed, prior choice or recorded digest fails replay.

For an interrupted turn, inspect the pending operation and any independent app receipt. A restart requires `--resume CHECKPOINT --retry` for a pending ticket. The driver rebuilds the accepted prefix in a fresh seeded world without contacting the app, then presents the same pending operation ID. The app must deduplicate that ID. Keep unresolved external work pending until verified. If the driver dies without a report, use the last ticket saved by the supervisor. Checkpoints detect accidental divergence and grant no external authority. Start without a checkpoint to restore the seed.
