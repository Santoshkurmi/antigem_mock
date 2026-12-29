# Synthetic reasoning and continuation checks

[Fixture](../examples/reasoning.json) · [Rules](rules.md) · [Timing](streaming.md) · [Raw checks](../checks/reasoning.py)

Start `target/release/antigem-mock serve --scenario examples/reasoning.json` and use model `demo-a`. Its profile enables thinking. The default `demo-b` is a negative control. All exposed text is written by the fixture author. The simulator has no access to any model's private reasoning. Continuation identifiers are local data with no validity at a real provider.

## Configure a response

Attach this section to a rule alongside its text, usage and finish actions.

```yaml
wire:
  reasoning:
    summary: "Reviewed the synthetic receipt."
    tokens: 4
    visibility: summary
    duration_ms: 150
    echo: once
    ttl_seconds: 300
```

- **summary** exposes the provided text. An empty string exercises an empty summary. **omitted** emits an ordinary answer without a reasoning item. **redacted** uses an opaque Messages block or an empty Responses summary with a local opaque field. **only** emits the thought without the answer and ends at a length limit.
- **tokens** is an author-specified count. Responses and Messages include it in output usage. Gemini keeps a separate thought count. A supplied positive thinking or output budget exhausted by that count suppresses the answer. Zero thinking budget and disabled thinking suppress the visible block. This is a fixture approximation, not tokenization.
- **duration_ms** sets a lower bound on time to the first text event when streaming, or the close wait for thinking-only output. It does not artificially delay a nonstreamed response. Use a scheduled pause on a specific thought boundary to control a particular event.
- **position** defaults to zero. Messages allows insertion at a later block position, including around a scripted tool. Other profiles reject nonzero positions. Keep fixture summaries within 8 KiB.
- **echo** can be repeat, once, missing, mismatched or stale. Repeat accepts multiple matching submissions within the validity period. Once consumes a handle when the entire submitted set passes echo validation. Missing omits the field. Mismatched substitutes an unrelated token. Stale issues an already expired placeholder. TTL defaults to 900 seconds and cannot extend key validity.

## Capability table

| Route | Visible surface | Echo |
| --- | --- | --- |
| OpenAI Chat | Reasoning fixtures are rejected. Keep plain responses available with a different rule. | None |
| Responses and Open Responses | Reasoning output item, summary parts and deltas, reasoning token details. Empty and omitted are different. | Return the unchanged reasoning item at its original output index in explicit input. Only the native stored path can use previous_response_id. |
| Anthropic Messages | Thinking and signature deltas, redacted_thinking, usage details and interleaving | Return the original assistant block at the same index, including signature or opaque data. The count route validates without consuming. |
| Gemini content | Part with thought and text. Function parts can carry separate thoughtSignature values. | Replay the unchanged part under role model, preserving order. Redaction is unsupported. |
| Gemini Interactions | A typed thought step with summary content, distinct from a model_output step | Echo the typed step with its signature. A scoped previous interaction is an independent history mechanism. Redaction is unsupported. |

Model profiles, instance, route, exact model spelling, account key, index, content and expiration constrain a placeholder. Use a separate key for each independent run. Unknown, altered, moved, expired, duplicate or cross-profile fields fail. A matching field is activated only when the response producer reaches a valid terminal boundary. At most 256 records are retained, each with at most 16 KiB of synthetic block content. The registry is volatile, cleaned on expiration and key revocation and absent from inspector exports.

The [example](../examples/reasoning.json) has normal and adverse cases selected by the last user message. Try `summary`, `empty`, `omit`, `masked`, `only`, `broken` (streaming), `once`, `missing`, `mismatch`, `stale` or `expires` (one second). The `interleave` Messages case needs an offered read_note tool. Never automatically execute a tool from incomplete input. A summary is only test output. It does not establish that a tool was used or an action succeeded.
