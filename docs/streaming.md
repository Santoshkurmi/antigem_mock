# Stream timing and interruptions

[Use the visual editor](stream-editor.md) to review or apply a schedule from the owner studio.

[Rules](rules.md) · [Editable timing example](../examples/slow-stream.yaml) · [Offline timing checks](../checks/timing.py)

Run `target/release/antigem-mock serve --scenario examples/slow-stream.yaml`. Stream the user message `Hello` to inspect the initial delay, paragraph pause and heartbeat comments. Send `Interrupt` to receive a truncated second record. These rules target streaming requests. A non-streamed response does not use a stream schedule.

## From a logical action to the wire

The adapter converts actions to provider records. Each record is marked with a boundary. The pure scheduler builds a list of absolute due times using an injected virtual clock and a deterministic jitter pattern. The HTTP body yields byte slices on demand, driven by the [provider clock](timeline.md#pause-a-real-local-client) which follows monotonic time until paused. The receiver independently reconstructs logical records. A clock plan, a write to Hyper, a successful socket write and a client observation are four distinct measurements.

Use `wire.schedule` on a rule. All durations are nonnegative integer milliseconds.

| Field | Default | Meaning |
| --- | ---: | --- |
| headers_ms | 0 | Wait before handing headers to the HTTP driver. Counts against the connection deadline. |
| first_text_ms | 0 | Earliest visible text record after the first body poll. An earlier role or start event may already have arrived. |
| interval_ms | 20 | Gap between groups of records. Zero allows immediate delivery. |
| burst | 1 | Records sharing a group, from 1 to 512. |
| jitter_ms, seed | 0, 1 | Add a deterministic offset from 0 to jitter_ms per group, at most 10,000 ms. |
| pauses | empty | Up to 64 extra waits. Each specifies before, one-based occurrence and ms. |
| heartbeat_ms | 0 | When at least 10, add SSE comments during gaps longer than this amount. Disabled for arrays. |
| usage_ms | 0 | Additional wait before a dedicated usage record when one exists. |
| close_ms | 0 | Delay before ending the body after the final record. A client may disconnect first. |
| slice_bytes | 16384 | Maximum size of each HTTP body frame, 1–65,536. Socket, proxy and reader buffering can coalesce writes. |
| split_utf8 | true | Split the first multibyte character inside a record after its leading byte. A correct incremental decoder must reconstruct it. |
| before_headers_close | false | Terminate the connection without a response. Mutually exclusive with an event fault. |

The scheduler caps normal planned duration at 55 seconds including headers. The default connection ceiling is 60 seconds. A client stall or deadline may terminate sooner. Basic native fixtures retain at most 2,048 rendered records and 8 MiB of encoded record data per response, with at most 8,192 schedule entries. Pending body slices share their source buffers. There is no background writer queue. The current cap is for ordinary authored responses. The large generator has a separate [M15A contract](long-runs.md).

## Pick a boundary

| API | Useful labels |
| --- | --- |
| Chat | start, text, stop, usage (when requested and configured), end |
| Responses | start, text, stop, end, other for structural records |
| Messages | start, text, arguments, thought, usage, end, other |
| Gemini content | text, thought, arguments, end. JSON array punctuation uses other. |
| Interactions | start, thought, text, arguments, end, other |

A fault selects a label and a one-based occurrence before mutation. An absent target fails scheduling. A duplicate emits the same record twice. A swap exchanges adjacent logical records. Drop omits one record. Unknown replaces an event with an unfamiliar test shape. Malformed emits invalid bytes. Invalid JSON emits broken JSON in the matching transport. Abort after stops just after a chosen record. Cut bytes stops inside the selected record. Partial arguments deliberately cuts an arguments record. Example action names are literal schema values.

```yaml
wire:
  schedule:
    interval_ms: 35
    pauses: [{before: text, occurrence: 2, ms: 400}]
    fault: {at: text, occurrence: 2, effect: cut_bytes, bytes: 17}
```

Effects are `duplicate`, `swap`, `drop`, `unknown`, `malformed`, `invalid_json`, `abort_after`, `cut_bytes` and `partial_arguments`. Supply bytes only with cut_bytes. The cut must be strictly within the selected record. Use the [Messages fault](messages.md#fixture-controls) for a valid JSON delta carrying incomplete tool input. Reordered or damaged responses do not create saved continuations. Terminating a transfer early leaves a small 5–20 ms flush opportunity before signaling the HTTP error.

Only dedicated fixtures opt into corruption. The server never emits arbitrary HTTP framing from a scenario. The isolated raw test peer writes a short fixed-length body to verify client handling of a length mismatch. It cannot be selected by a server client. See [fault campaigns and isolated peers](faults.md) for the TCP reset, fixed DNS error, TLS alert and retry profiles. When a transport lacks an exact boundary, leave that capability unavailable.

## Observe

GET `/control/v1/metrics` before and after one request on a quiet instance. Subtract `stream_body_bytes_offered` for body bytes given to Hyper. Subtract `data_http_bytes_written` for all data-listener HTTP bytes accepted by the socket, including headers, chunk framing and other connections. Do not equate either with successful application processing. Since M15A the Linux test requests a 128 KiB socket send buffer and measures backpressure with a stalled 600,000-byte response alongside four active readers. Measure host-specific results directly. Canceling a client drops the timer, cursor, pending data and any unsent commit hook.
