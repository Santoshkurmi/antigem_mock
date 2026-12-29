# Test failures, retries and lost replies

[Campaign file](../examples/faults.yaml) · [Streaming boundaries](streaming.md) · [Retry tests](../checks/sdk.py) · [Transport tests](../checks/faults.py)

Run two failures before a successful reply.

```sh
target/release/antigem-mock serve \
  --scenario examples/preview.yaml \
  --faults examples/faults.yaml
```

Send the Chat Completions request from the [preview](preview.md). The default account gets two HTTP 429 responses before the normal reply. Each failure carries a 75 ms OpenAI retry hint and a unique request ID. Run with retries enabled to observe a client recover, then set the client's retry budget to one to see it stop. Inspect the owner log to count actual attempts. The campaign can advise a delay. Only the client chooses whether and when to retry.

## Activate, inspect or clear

On the [owner listener](server.md), GET `/control/v1/faults` returns the versioned catalog, current policy, revision, last 128 injections and any outstanding acknowledgment records. Newly started servers have revision zero unless started with a policy file. Secrets, authorization headers and request text are absent from the log.

POST to the same route with the current `expected` revision and a `policy`. Validate a standalone JSON or YAML policy first using `antigem-mock validate FILE`. For example, install the following JSON on an instance with revision zero.

```json
{
  "expected": 0,
  "policy": {
    "schema": "antigem.faults/v1",
    "revision": 1,
    "seed": 137,
    "rules": [
      {"id":"slow-args","priority":70,"route":"chat","kind":"stall_arguments","delay_ms":2500,"limit":1},
      {"id":"recovery","priority":20,"provider":"openai","kind":"overload","attempt":2,"retry_after_ms":500}
    ]
  }
}
```

Use the [parallel notes scenario](../examples/tools.yaml) with this policy. Ask for Notes with streaming and the read_note tool. A client with a short read timeout sees the call proposals and can time out before receiving all the arguments. A result posted for a canceled partial proposal is rejected. Always test the recovery path with a new, complete proposal.

To clear revision one, POST `{"expected":1,"policy":null}`. The next policy must have revision three. Clearing removes future injections and resets their counters. It leaves the active scenario, model catalog and unresolved operation receipts intact. Invalid changes, incompatible kinds and stale updates leave the prior policy active. The owner can reapply an earlier reviewed policy with a fresh revision.

## Selection

A policy applies to authenticated generation POSTs on Chat, Responses, Messages, Gemini GenerateContent and Interactions. Model discovery, health, diagnostic previews and control requests bypass it. The test key still needs the provider scope. A selected early error precedes normal payload validation and does not reserve a scenario action. A selected stream fault or delayed response runs the normal adapter.

| Fields | Behavior |
| --- | --- |
| id, priority, kind | Require unique IDs and priorities. The largest priority among eligible hits wins. One injection per request. |
| provider, route | Optional. Choose openai, anthropic or gemini. Choose chat, responses, messages, generate_content or interactions. Compatible aliases share the native family. |
| account, run, actor | Optional synthetic account label and conversation identity. Counters remain isolated by key ID, run, actor and rule. |
| state, operation, attempt | Optional session state before reservation, x-mock-operation ID and explicit x-mock-attempt number. Send an explicit run ID when relying on provider continuations. The attempt defaults to 1. SDK retries without this test hint can use first, every and limit. |
| first, every, limit | Start at one, visit every matching request by default. Count matching occurrences even when a higher-priority rule wins. Limit counts actual selections. |
| start_ms, duration_ms | Include the start, exclude the end. Use the [provider clock](timeline.md) or inject x-mock-time-ms. Omit duration to keep the rule active. |
| chance_ppm | Integer probability in millionths from 0 to 1,000,000. Omission means always. The indexed campaign-v1 draw uses the seed, rule, account label, run, actor and matching occurrence. The log records its value. |
| cooldown_ms | After a hit suppress that rule until this interval elapses. Other eligible rules can still win. |
| retry_after_ms, retryable | Provider errors only. The HTTP Retry-After header rounds up to a whole second. OpenAI also receives retry-after-ms. An explicit retryable flag sets x-should-retry. |
| delay_ms | 1 through 45,000, required only for delay_headers, delay_body and stall_arguments. Long delays still count toward real deadlines. |
| after, occurrence | For stream_error choose start, text, thought, arguments, usage, stop or other. Default text. The one-based occurrence also selects which arguments record to stall. |

There are up to 64 rules per policy and 512 active counter scopes. Crossing a limit fails closed. Retired grants release their scopes. A guard requiring a missing stream boundary fails with a diagnostic. Keep a stream_error campaign separate from an existing scheduled corruption on the same record.

## Fault and transport matrix

A dash marks an unsupported surface. The independent loopback tests cover the cases below for selected fixtures. Timing on one client or platform makes no promise about another.

| Kind | Layer | Plain native HTTP | Native SSE | Separate isolated peer |
| --- | --- | --- | --- | --- |
| auth, invalid_input | Provider | 401, 400 | Before headers | — |
| throttle, overload, timeout | Provider | 429, 503 or 529, 504 | Before headers | — |
| redirect | Transport | 303 to a fixed same-listener check path | Before streaming | — |
| loss | Transport | Close before a reply | Close before a reply | — |
| delay_headers | Transport | Delay before headers | Delay before headers | — |
| delay_body | Transport | Hold first body frame | Hold first body frame | — |
| stall_arguments | Stream | — | Scheduled argument records only | — |
| stream_error | Stream | — | Typed error after selected record, then interruption | — |
| post_success | Transport | Plain Chat with an operation ID | — | — |
| reset | Transport peer | — | — | TCP reset |
| invalid_encoding | Transport peer | — | — | Invalid UTF-8 in JSON |
| truncated | Transport peer | — | — | Premature end under fixed Content-Length |
| dns | Harness | — | — | One direct UDP name error |
| tls | Harness | — | — | Fixed handshake-failure alert |

Generated large replies use their own delivery loop and do not support named argument or SSE fault boundaries. Gemini JSON array streams do not support the SSE error record. Use the [stream scheduler](streaming.md) for dropped or reordered native records, heartbeat gaps and partial argument data. An application-level drop cannot reproduce a specific packet-loss pattern. Host-level network disruption, arbitrary redirects and OS resolver changes are outside this surface.

## Retry versus a second action

Select post_success only on a plain Chat request with `x-mock-operation`. The example uses `commit-once`. The host reserves the operation in memory, lets the producer finish and then closes the connection without returning the buffered acknowledgment. The owner log records the producer's disposition. An HTTP client may see a disconnect and automatically retry.

For the same key, run, actor and operation, a repeated request gets 409. The diagnostic distinguishes a pending or unknown result, a committed result and a different URI or different body bytes. The original request ID is returned for correlation. No second scenario action is selected. A new key or operation is independent. This simulation tracks at most 512 such records per process. They survive policy clearing and end on key removal or process exit. For durable effect recovery use [session verification](sessions.md). Producer completion cannot establish whether a separate client wrote a real file.

## Raw test peers

```sh
target/release/antigem-mock fault-peer truncated --capability isolated-loopback
```

The harness prints the numeric loopback host and ephemeral port. Send one `GET /fixture` over HTTP/1.1 for reset, invalid_encoding or truncated. The other two peers expect the fixed DNS question for mock.invalid or a test TLS ClientHello. See the [independent clients](../checks/faults.py). Each peer waits a bounded time for one test input. It accepts no arbitrary reply bytes, host selection, account configuration or forwarding target. No certificate or change to the machine's trust store is needed. Use an isolated network namespace as in the offline checks.

## Reference points

OpenAI documents [request and capacity errors](https://developers.openai.com/api/docs/guides/error-codes/). The [Python SDK retry policy](https://github.com/openai/openai-python#retries) is exercised with a pinned test version. Claude documents [error envelopes and request IDs](https://platform.claude.com/docs/en/api/errors) and [rate-limit headers](https://platform.claude.com/docs/en/api/rate-limits). Gemini lists [retryable statuses](https://ai.google.dev/gemini-api/docs/troubleshooting). The isolated fixtures use [HTTP retry hints](https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.3), [DNS name errors](https://www.rfc-editor.org/rfc/rfc1035.html#section-4.1.1) and the [TLS handshake-failure alert](https://www.rfc-editor.org/rfc/rfc8446.html#section-6.2). These are synthetic profiles with bounded scope.
