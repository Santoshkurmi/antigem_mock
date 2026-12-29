# Responses and Open Responses

[Launch the preview](preview.md) · [Program rules](rules.md) · [Pinned SDK checks](../checks/sdk.py) · [Raw HTTP cases](../checks/responses.py)

Use the data listener and a test bearer credential with OpenAI scope. The following examples assume the preview scenario. The separate native and common profiles share a catalog but have different continuation contracts.

| Capability | `/openai/v1/responses` | `/openresponses/v1/responses` |
| --- | --- | --- |
| POST JSON and SSE | Yes | Yes |
| Rule provider selector | `openai` | `openresponses` |
| Text string or ordered typed messages | Yes | Yes |
| Native input fields | Model, input, instructions, temperature, max_output_tokens, stream, metadata, client function declarations and results, store and previous_response_id | Same text subset. Stateless. Additional namespaced fields are retained in the transient native value. They confer no capabilities and do not act as commands. |
| GET or DELETE by ID, prior turns | Opt-in storage | Unsupported operation |
| Background jobs, hosted tools, MCP and additional input items | Future work | Future work |

The [Open Responses specification](https://www.openresponses.org/specification) is tracked separately from [OpenAI state](https://developers.openai.com/api/docs/guides/conversation-state). A common subset does not establish complete conformance. This implementation ends a healthy stream with a terminal response event and sends no extra Chat Completions marker.

## Two turns

POST the following document to the native path. Set `store` only for synthetic content you intend to keep for this run.

```json
{"model":"demo-a","input":"Hello","instructions":"Use a short answer","store":true}
```

Use the returned `resp_` identifier in a second POST. The `msg_` output ID is different. Tool-call identifiers belong to their own identity domain.

```json
{
  "model":"demo-a",
  "previous_response_id":"REPLACE_WITH_RESPONSE_ID",
  "input":[{"role":"user","content":[{"type":"input_text","text":"Hello"}]}],
  "stream":true,
  "store":false
}
```

Assembly starts with the stored parent input followed by its output items and this turn's new input. Only the current instructions are prepended for evaluation. Pass explicit system, developer, user or assistant message items for persistent context. Assistant content uses output_text. Other roles use input_text. Use explicit input history for stateless calls. Two children can independently reference the same parent. A stored child owns its assembled snapshot. Deleting a parent blocks new branches but does not rewrite existing children.

## Stream lifecycle

Created and in-progress frames precede a message item, a part and ordered output_text deltas. The final text, part, item and response must agree. Sequence numbers start at zero. Frame indexes refer to the owning item and part. A text-only reply emits one assistant item. [Synthetic reasoning](reasoning.md) can precede it as a separate item. The fixture sequences exercise four outcomes.

| Input | Expected end |
| --- | --- |
| Hello | `response.completed` with the complete item and fixed usage |
| Incomplete | `response.incomplete` with an incomplete message and max_output_tokens reason |
| Fail | `response.failed` with the scripted server error |
| Interrupt | Partial deltas followed by abrupt transport termination. Streaming required. |

Closing the stream cancels unsent work. An interrupted or canceled stream cannot publish a saved response before its terminal event. A producer completing its final local write does not prove delivery to a remote consumer. HTTP errors such as unsupported_operation happen before the first event. Background cancellation is outside this profile.

## Private, opt-in history

Storage defaults to off for individual requests, even where a commercial provider might choose another default. `--response-ttl SECONDS` sets the instance limit from 0 to 86,400 with default 900. Zero disables storage and chaining. At most 128 responses and 16 MiB of serialized inputs and outputs are held in volatile memory, evicting oldest entries first. Assembled input has a 512-message and 1 MiB limit. Each response stream also has a 2,048-record and 8 MiB preparation limit pending incremental scheduling.

Use GET `/openai/v1/responses/{id}` for the response or append `/input_items` for its assembled input. DELETE the response path to remove one item. The Python SDK discards the deletion body. The independent client checks the wire acknowledgment. Wrong key, expired, deleted or unknown IDs return 404. Malformed IDs return 400. Continuation requires the same model spelling. Key revocation clears associated records. Data never persists through shutdown. Keep the operator and test credentials private.
