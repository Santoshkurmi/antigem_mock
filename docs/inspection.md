# Inspect a local request

[Service](server.md) · [Profiles](catalog.md) · [Input fixture](../fixtures/inspect.json) · [Expected projection](../fixtures/inspect-expected.json)

Use `POST /openai/v1/inspect` on the data port. Send an OpenAI Chat Completions input with a test bearer credential and `Content-Type: application/json`. This local testing extension validates input without selecting a response rule, consuming a sequence or executing any tool. It treats the body as synthetic, even when it describes an image or a tool. No URLs are fetched.

```json
{"model":"demo-a","messages":[{"role":"user","content":"hello"}],"stream":false}
```

### Modes

- **Strict** is the default. Check the visible model, configured output limit and input capabilities. Reject unsupported top-level generation fields, unknown roles, invalid enum values, duplicate keys, malformed bodies and invalid tool shapes. An invalid field produces an error code and a safe JSON Pointer in `error.param`. An empty pointer denotes the root. Unknown field names are never echoed.
- **Explore** adds `?policy=explore`. Inspect an unsupported image placeholder, prior response reference, reasoning setting or tool offer without enabling the feature. Include up to 16 warnings. Unknown top-level fields are counted and kept in the transient native value. Invalid structure still fails. Neither mode grants tools or changes model visibility.

Message roles are case-sensitive. Preserve ordered text parts, image placeholders, function proposals and tool-result references. The local profile understands temperature, maximum output tokens, stream and optional usage, tools, metadata and reasoning effort. Generation semantics are adapter-specific and may remain unavailable even if structure passes. Model defaults apply when omitted. A null temperature suppresses the profile default. Explicit zero and false remain values. Empty tools and metadata have an explicit empty state.

### What is stored

After authentication and a successful bounded upload, the service returns `x-mock-request-id` with a process-local number. The owner can list the last 64 projections with `GET /control/v1/requests` and compare two with `POST /control/v1/requests/diff` and `{"left":1,"right":2}`. The diff omits request IDs and elapsed time. Expired, unknown or evicted IDs return 404. Model keys have no access to other requests.

Record a fixed operation, method, origin category, accepted media category, validation policy, key ID, revision, byte count, status, normalization microseconds and a field projection or safe issue. Retain only counts and roles for the first 32 messages. Names, arguments, text, IDs supplied by callers, file data, query strings and arbitrary header values are omitted. The 8 KiB per-record serialized limit includes the projection. A larger record becomes an omission marker. Service metadata is ephemeral and discarded at shutdown.

The owner can submit a separate synthetic body to `POST /control/v1/inspect/synthetic` for detailed part order and lengths, using the 8 KiB control limit. The preview does not append to history. For exact private inspection, open the original synthetic input locally alongside this structural view. The core library exposes native input on the request-local `Turn` value only. Do not log or persist it. The HTTP surface never returns a previous raw request. A separate [synthetic opt-in](dashboard.md#opt-in-to-synthetic-text) lets the owner reveal only reviewed short message text.

### Boundaries

The request body and depth limits follow [the decoder](replay.md#wire-rules). Require 1–1,024 messages. Each message may have up to 64 content parts or 128 function proposals. Allow up to 128 declared tools. Client-generated argument strings are data. The [tool loop](tool-calls.md) separately tracks pending result groups. This inspector handles the first chat dialect. Other native formats receive their own adapters and independent examples in M07–M09.
