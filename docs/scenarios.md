# How a scenario decides what to send

[Roadmap](../ROADMAP.md) · [Long runs](long-runs.md) · [Studio](studio.md) · [Tool environments](agents.md)

## Examples

For an executable first example, [validate and explain the hello rule](rules.md#first-match). The [lost-confirmation workflow](sessions.md) uses a synthetic observer. The [long-turn driver](conversations.md) consumes a separate recipe. The [visual editor](authoring.md) preserves supported rule fields.

Use the [v1 rules reference](rules.md), [field and operator list](matching.md) and [selection syntax](probability.md#selection) for accepted inputs. The general authoring model below includes design goals. The service does not accept arbitrary expression languages or evaluate the illustrative YAML as a complete rules file.

| File | User goal | Key checks |
| --- | --- | --- |
| [hello.json](../examples/hello.json) | Respond only to one model and exact text | “Hello” matches. Lowercase or another model misses. Test both JSON and SSE. |
| [lost-confirmation.yaml](../examples/lost-confirmation.yaml) | Interrupt the stream after an approved edit | Track the call ID, distinguish approval from response delivery and verify the file. |
| [one-gib.yaml](../examples/one-gib.yaml) | Stream one large answer with numbered lines | Every decoded line is exactly 1,024 bytes including LF. Validate sequence and cancellation. |
| [long-run.yaml](../examples/long-run.yaml) | Mix small replies with large generated reports | [Chunk, count and checkpoint](long-runs.md) without building a massive response in memory. |

Profiles supply the endpoint, test key, capabilities and clock unless declared by the example. A referenced tool must be advertised by the client and separately available in the harness. Examples contain no real keys or execution permissions.

## One authoring model

A versioned scenario has a stable ID, revision, initial state, selectors, actions, transitions, limits, data sources, expected observations and optional driver. The configuration compiler maps YAML, JSON, forms, timeline edits and graph nodes to the same typed execution plan. Keep comments and layout as source metadata where supported. Warn before a lossy export. Compute a behavior digest independent of node coordinates.

Reject duplicate keys, unknown control fields, non-finite numbers, execution tags, cyclic references and undeclared capabilities at load time. Use a documented JSON-compatible YAML subset with explicit quoting for ambiguous scalars. Keep extension data namespaced. Check schema, references, rule ambiguity, action legality and resource bounds before activation. A draft can be incomplete, an activated revision cannot.

## Matching contract

1. Select the server namespace and operation. Authenticate and identify a run before executing a rule. Authorization, redaction, transport and hard limits cannot be weakened by a rule. Test failures are injected within those boundaries.
2. Derive a typed request view once. Expose safe fields from the native input alongside normalized values. Separate omitted fields, explicit null, empty arrays, false, zero and server defaults. A missing field fails comparisons except an explicit absence test.
3. Freeze the relevant state snapshot. An omitted state selector accepts any state. Evaluate candidates with the declared state, operation, actor and request conditions. Evaluate each guard against the same snapshot without side effects. Captures are private to a candidate.
4. Pick the highest numeric priority. Reject equal-priority winners with a diagnostic. Never let filesystem iteration order break a tie. An explicit fallback runs only on a miss. Schema errors, denial and unsupported capability never fall through to a friendly default.
5. In strict mode an unmatched request fails the test with a redacted difference. For operator intervention configure the [manual queue](manual.md) explicitly. A demo can opt into a named default rule. No mode forwards traffic to a real provider.
6. Reserve the winner and its decisions once against the current state revision. If the revision changed, re-evaluate or reject according to the declared policy. An inspector preview never consumes state, sequence slots or random values.

| Selector | Examples | Semantics to test |
| --- | --- | --- |
| Message | Last user, first system, developer instruction, assistant history, text in part 3, tool result, code block, language hint | Preserve role and part boundaries. Make case folding, Unicode normalization, regex flags and join behavior explicit. |
| Request | Provider, operation, route, deployment, test-key label, permitted header, query, custom JSON field | Distinguish native and normalized values. Exclude authentication values. |
| Generation | Model, temperature, output limit, stream, reasoning effort, stop sequences, response schema, modalities | Range, type, containment, set inclusion and structural equality. Never infer a missing value from a model name. |
| Tools | Offered name, schema, required choice, pending reference, prior result, error class | Match exact identities and call/result links. Do not detect protocol states by substring. |
| Runtime | Attempt, sequence, nth visit, elapsed time, remaining credits, concurrent agents, virtual file revision, prior outcome | Declare counter scope. Retries, tool continuations and new user turns have different counters. |
| Attachment | Media type, declared size, count, known digest, fixture ID, bounded extracted text | No implicit URL fetch, shell invocation or access to the user's files. |

Support nested all, any and not, bounded regular expressions, typed lists, safe [JSONPath](https://www.rfc-editor.org/rfc/rfc9535.html) queries and a reviewed expression subset such as [CEL](https://cel.dev/overview/cel-overview). Define selector cardinality explicitly. A scalar query returning multiple results fails unless the author chose any, all or count. Display match reasons and path-level differences with redacted values. Enforce evaluation budgets even on diagnostics.

## Choice, action and timing

Static replies, sequences, shuffled lists, weighted outcomes, generated data, state machines, manual actions and recorded snippets may appear in the same scenario. An [optional inference companion](inference.md) is a separate capability. Raw bytes require an isolated fault-capable transport.

This design sketch illustrates three weighted outcomes. In v1 the executable equivalent uses a sequence with `selection.mode` set to `weighted`. Start from [the working example](../examples/probability.yaml) for the accepted labels, weights and scopes.

```yaml
choose:
  purpose: coding-behavior
  scope: operation
  options:
    - weight: 70
      actions:
        - {summary: "Checking the project file."}
        - {wait_ms: 800}
        - tool: {ref: inspect, name: read_file, args: {path: src/status.txt}}
        - {finish: tool_request}
    - weight: 20
      actions:
        - {text: "Which file should I inspect?"}
        - {finish: stop}
    - weight: 10
      actions:
        - error: {status: 429, retry_after_seconds: 5}
```

Weights are relative nonnegative integers. Zero excludes a branch. Reject total zero and overflow. Draw from `[0,total)` in declaration order. With an injected test draw, 0–69 selects the first, 70–89 the second and 90–99 the third. Force every branch in tests. Frequencies over a short sample are not proof of correctness.

- **Per operation** keeps the same draw across identified retries. **Per attempt** redraws. A temporary 429 that must succeed on retry needs an attempt counter or explicit transition. Avoid endless retries behind a sticky draw.
- **Per actor and purpose** isolates timing jitter from content, session choice and agent scheduling. Store the algorithm version, seed, counters, draw and result. For parallel clients record the schedule and barriers too.
- **Per session** can emulate a slow region or one customer's intermittent account. A shared outage should be an explicit shared state with onset, duration and end.
- **Sequences** specify fail, repeat-last, cycle or wait on exhaustion. Weighted decks without replacement specify when to refill. A retry consumes another slot only when configured.

Provide text and structured parts, templated data, tools, citations, files, usage, waiting, conditional branching, timers, loops, state updates, forks, assertions, stop and transport faults. Render structured arguments through a serializer. Require explicitly unsafe test data mode for intentionally malformed JSON. A response has one terminal outcome or one explicitly injected interruption. Out-of-band notes never appear as provider reasoning.

## Lost confirmation

The [example](../examples/lost-confirmation.yaml) tests an observable action across several requests. Wire adapters assign native tool identifiers and translate the symbolic references. The client or test harness performs every operation.

| Incoming observation | Winner | What changes | What the test independently verifies |
| --- | --- | --- | --- |
| User asks to fix status, offers both tools, temperature missing or below 0.8 | inspect | On complete call commitment, ready → reading | No write yet. A truncated argument never authorizes a call. |
| Result for the read proposal is exactly the expected old line | propose | On complete call commitment, reading → checking | Proposed edit matches the file revision and client approval policy. |
| Matching declined write | denied | After response finishes, checking → refused | No write receipt, content unchanged. |
| Matching successful write, streaming requested | interrupt | At reservation, checking → interrupted | Observe the receipt independently. Deliver one text event and interrupt before success. |
| New explicit verification message | resume | After independent owner verification, interrupted → done | Exactly one accepted write, correct final bytes and no second edit request. |

A different read result, a tool result belonging to another conversation or an unexpected retry is a strict miss. A replay of the identical request with a known receipt may return a stored disposition. Without a trusted operation ID, treat it as a new attempt and surface the ambiguity. Never deduplicate two legitimate calls solely because their text matches.

## State, interruption and replay

| Boundary | Meaning |
| --- | --- |
| request_reserved | Atomically claim the rule, draw, sequence position and explicit early transition. |
| call_committed | The simulator has committed a complete call proposal with a pending identity. Client receipt or execution is still unknown. |
| response_finished | The response producer has finished successfully. A broken stream cannot take this transition. |
| result_observed | A matching tool result was supplied. Trust depends on the configured observer. |
| effect_verified | A separate probe confirmed a durable effect, including exact scope and count. |

On interruption, preserve committed facts. Release temporary reservations that provably had no effect. Mark unknown deliveries indeterminate and require reconciliation before allowing any external effect. A checkpoint includes versions, pending decisions, timers and cursor positions. Restoring a trace must never cause a real write.

**Debugging workflow.** Inspect the first divergent field, fork before the decision, force a different outcome, replay from there and compare the trace. Permit removal of irrelevant turns only if necessary IDs, dependencies and the original failure are preserved. Store a regression as reviewed synthetic data plus an assertion. Keep layout and diagnostics out of response bytes.
