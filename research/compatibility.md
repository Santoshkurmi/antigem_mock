# First provider feature matrix

This page preserves the first Python baseline. See the [dated multi-client matrix](../docs/clients.md) for the current test scope, including Open Responses and the two Messages revisions.

**29 December 2026 · Linux x86_64 local fixtures** · [Evidence](../evidence.md) · [Official client exercise](../checks/sdk.py) · [Catalog backlog](providers.md)

SDK means the pinned client executed that example against the local service. Raw means an independent protocol reader. Claims apply to the named subset only. A synthetic SDK pass cannot establish live vendor acceptance, licensing, prices, latency, reasoning quality, signature authenticity or actual tool execution.

| Profile | Verified path | Distinct behaviors and limits |
| --- | --- | --- |
| [Chat Completions](../docs/preview.md) | openai 3.76.1 and raw | Discovery, JSON, SSE, usage, 429 and interruption. Parallel streamed calls and returned results. Raw multi-choice, filter, refusal, annotations and log probability fixtures. No hidden reasoning. |
| [Responses](../docs/responses.md) | openai 3.76.1 and raw | Typed item events, optional storage and continuation, parallel call deltas, summary items and refusal. Separate IDs for call and item. No hosted background worker. |
| [Open Responses](../docs/responses.md) | Raw | Stateless text and typed stream subset. No claim of complete specification support. |
| [Messages](../docs/messages.md) | anthropic 2.25.0 and raw | Version 2026-10-21. Text, cache counts, thinking, mixed blocks, tools, partial arguments and overload after 200. Common legacy header and gateway checks are raw only. Resumable beta disabled. |
| [Gemini GenerateContent](../docs/gemini.md) | google-genai 3.12.0 and raw | v1 and v1beta, native parts, SSE, functions and candidates. Raw array, cache and safety cases. No actual cache service. |
| [Gemini Interactions](../docs/gemini.md#interactions) | google-genai 3.12.0 and raw | Typed v1beta steps, explicit and stored turns, SSE and deadlines. The full tool result loop was qualified on GenerateContent. No live peer. |

### Cross-provider behavior

The four primary clients used Chat response_format, Responses text.format, Messages output_config.format and Gemini generationConfig.responseJsonSchema with responseMimeType application/json. Each reconstructed a deterministic object with a quoted Unicode value and a bounded integer. See [structured output](../docs/output.md) for subset, billing conventions and faults. Use [the tool example](../examples/tools.yaml) to drive two parallel proposals and [the reasoning example](../examples/reasoning.json) to exercise continuation.

Each profile has distinct native error shapes. When a field is unsupported the current adapter can reject it or retain it solely as fixture data where documented. A request accepted by an inspector is not evidence of generation support. Keep every new provider or model entry pending until it has an independent operation-level result.
