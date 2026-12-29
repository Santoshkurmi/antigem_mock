# Gemini local profiles

[Server](server.md) · [Gemini fixture](../examples/gemini.json) · [Raw cases](../checks/gemini.py) · [SDK cases](../checks/sdk.py)

Start `target/release/antigem-mock serve --scenario examples/gemini.json`. Use the printed data address plus `/gemini` as the SDK base URL, choose the API version explicitly and supply the test key via x-goog-api-key. The rule selector is `gemini`. No user account, Vertex credential, external tool, model download or remote cache is used.

| Native operation after `/gemini` | v1 | v1beta | Verification |
| --- | --- | --- | --- |
| GET `/models` and `/models/{name}` | JSON | JSON | Both raw list paths, SDK v1beta discovery and detail |
| POST `/models/{name}:generateContent` | JSON | JSON | Raw and google-genai text, safety and candidate examples |
| POST `/models/{name}:streamGenerateContent?alt=sse` | SSE | SSE | SDK for both versions and independent stream reader |
| POST `/models/{name}:streamGenerateContent` without alt | Rejected locally | Chunked JSON array | Raw complete and truncated arrays |
| POST `/models/{name}:countTokens` | JSON | JSON | Raw and SDK fixed count |
| POST `/cachedContents`, GET or DELETE by returned name | Disabled | Synthetic content prefix | Raw creation, use, owner, model and delete checks |
| POST `/interactions`, GET or DELETE by ID | Disabled | Typed JSON and POST SSE | Raw lifecycle and SDK creation, GET, continuation and step deltas |

This is a local capability policy. It does not assert that real providers reject operations marked disabled here. Use `--gemini-api v1` or `--gemini-api v1beta` to select a single version. The default is both. The readiness key check is separate from versioned provider calls.

## Content requests

Send a request to `/gemini/v1beta/models/demo-a:generateContent`.

```json
{
  "contents":[{"parts":[{"text":"multi"}]}],
  "systemInstruction":{"parts":[{"text":"Use synthetic data."}]},
  "generationConfig":{"candidateCount":3,"temperature":0.2,"maxOutputTokens":48}
}
```

An omitted role means user. A model role maps to the assistant. Unsupported roles are rejected. The body retains native parts, including thought metadata and function identity fields. Supply functionDeclarations under tools to enable a scripted functionCall. A functionResponse is a separate returned part. No actual function is executed. Configure the model's context and output settings through [the catalog](catalog.md).

`wire.gemini` lets a rule supply up to seven additional alternatives, a summary, a function, a prompt block, counts and cache usage. The supplied fixture includes these cases.

- **multi** supplies the primary answer plus two optional candidates. Set candidateCount to select them. Unconfigured indexes fail. Each streamed record carries a stable response ID. The final record contains usage and finish reasons.
- **blocked** has promptFeedback and no candidates. **empty** has MAX_TOKENS and no synthesized answer. **cut** deliberately ends the transfer without the final metadata or closing array.
- **summary** adds synthetic thought text and an opaque placeholder. **lookup** requests the offered read_note function. The model and these fields are fictional. Safety settings are accepted as fixture input and do not run a classifier.
- For a test prefix, POST `{"model":"models/demo-a","contents":[{"parts":[{"text":"prefix"}]}],"ttl":"60s"}` to the cache route. Reuse the returned name as cachedContent in a request for the same model and key. Count estimates fall back to request byte length divided by four, rounded up. Use fixed counts to test accounting.

## Interactions

This [API](https://ai.google.dev/gemini-api/docs/interactions) uses snake_case fields. It is not an alias for [GenerateContent](https://ai.google.dev/api/generate-content). Start with `{"model":"demo-a","input":"multi","store":true}`. A second interaction may pass the returned ID as previous_interaction_id. Input can be text, a typed text object or a list of text, user_input, model_output, system_input and explicit thought placeholder steps. Thought data is distinct from visible answer text. Stored context includes the text history and answer. Each request supplies its own system_instruction. Use explicit history for stateless testing.

The synchronous result has status, identity, usage and typed steps. The streaming form uses event_type with interaction.created, indexed step.start, step.delta, step.stop and interaction.completed. It can emit a thought or function_call step. Named failures, blocked output and unsupported operations remain distinct. GET accepts the SDK's stream=false parameter. GET streaming, live sessions, background agents, automatic long-decode continuation and genuine thought signatures are excluded.

Set the local x-mock-deadline-ms header from 0 to 60,000. Default 30,000. Expiration before dispatch returns 504. During streaming, the next emission observes the deadline and interrupts the transfer. Cancellation or interruption before the terminal event prevents commitment. Never use a partial result to infer successful continuation.

The two v1beta reference families share a process-local budget of 64 entries, at most 2 MiB per serialized entry and 8 MiB total. Expiration is bounded by key and instance TTL. Revocation removes matching data. Interaction history defaults off unless storage is requested. `--response-ttl 0` disables storing both interaction and cache records while direct text calls continue. Unknown, expired, cross-model or cross-account references fail without disclosing their content.
