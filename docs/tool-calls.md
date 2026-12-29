# Tool proposals and result groups

[Runnable example](../examples/tools.yaml) · [Python clients](../checks/sdk.py) · [Raw checks](../checks/tools.py) · [Workspace boundaries](agents.md)

Run `target/release/antigem-mock serve --scenario examples/tools.yaml`. Use `demo-b` for the four primary routes. `demo-a` keeps its original Chat Completions profile without tools. The rules ask the client for two fictional note reads. No actual note access is required. Do not offer real filesystem or command tools to an unconfined client.

For an optional execution peer with discovery, approval and lost receipts, follow the [tool registry guide](toolbox.md). The provider-only example below requires no registry.

## Exercise one loop

Send this body with the test bearer on `/openai/v1/chat/completions`.

```json
{
  "model":"demo-b",
  "messages":[{"role":"user","content":"Notes"}],
  "tools":[{"type":"function","function":{
    "name":"read_note",
    "parameters":{"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}}
  }}],
  "tool_choice":"required",
  "stream":true
}
```

1. Inspect the response. The assistant proposes two calls to read_note, each with a fresh ID. Index 0 refers to note 12 and index 1 to note 13. Accumulate the argument strings per index. Wait for the tool_calls finish and a healthy stream end. Never parse an incomplete fragment as permission.
2. Return one tool message per proposal with its tool_call_id and synthetic content. The two messages may arrive in reverse order in the same request. Chat clients can include the preceding history. Place the current result group last.
3. The rule on `result.status` with `eq: ok` wins over the original message. A declined operation can set `is_error: true` in a test result and the `error` branch wins. Repeating an accepted group returns 409. A correction after a rejected partial set can succeed.
4. Try `Bad` and `Truncate`. The first returns intentionally invalid arguments. The second cuts an arguments record. Neither group becomes eligible for a tool result. A new successful turn has fresh IDs.

## Normalize, validate and render

A rule may supply up to 16 `wire.calls`. Each contains a name and an arguments object. Optional fragments must form a JSON object equal to that value after exact concatenation, within 16 KiB and 64 fragments. Duplicate fields fail. Only an explicit invalid_json fixture can supply an unparseable sequence. Such a fixture is restricted to string-argument protocols. Keep deliberately malformed calls separate from valid tests.

The proposal must match a declared client function, permitted choice and parallelism setting. Supported schema assertions at this gate include type, required, properties, items, enum and additionalProperties false. Validate after assembly. A hidden function, wrong schema or unrecognized force setting cannot grant permission. Named selection is by exact function name. A rule emitting a provider-hosted event has no right to execute a client function.

| Route | Wire proposal | Return reference |
| --- | --- | --- |
| Chat | Indexed tool_calls with interleaved argument deltas | Last contiguous tool messages, tool_call_id |
| Responses and common profile | function_call items with distinct item and call IDs. Round-robin argument deltas keyed by item ID and output index | function_call_output, call_id and output. Native stored history can use previous_response_id. |
| Messages | Separately indexed tool_use blocks and input_json_delta. Preserve block order. Hosted search and its result have separate roles. | Return the assistant blocks and tool_result entries under a user message, with tool_use_id. |
| Gemini content | Function parts carrying arguments objects, IDs and local signature placeholders | Echo the model response parts and pair each functionResponse with name and ID. Preserve supplied signatures. |

Keep binary material as references. The Chat and Responses result paths accept fixture file IDs among returned content parts. Input data is retained in the request-local native value. The server does not open paths, fetch attachments or validate a file's existence. Errors identify the expected result field and missing call indexes or names where known, without returning argument values.

## Delivery and recovery

The local pending ledger is scoped to instance, key, route, model spelling and a group of call IDs. Publish on successful producer completion only. An incomplete, altered, canceled or otherwise quarantined transfer has no valid pending group. Each complete set is consumed atomically. The current grouping contract expects a single batch, not partial result accumulation over several HTTP requests. Use a fresh key for independent test runs.

Keep at most 256 groups for five minutes or until key expiry, with 1,024 consumed-ID markers. Revocation clears the key's records. An evicted, unrelated or late ID cannot satisfy a new pending group. A restart loses this volatile state. Do not retry a real tool after a lost acknowledgment without separately reconciling the effect. Provider-specific legacy fixtures with static IDs are appropriate for isolated examples. Prefer generated IDs for repeated tests.

The SDK gate runs the four direct client loops and observes returned data only. Proof of a real edit or real subagent action requires a separate [effect observer](agents.md#tool-lifecycle).
