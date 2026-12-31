# Choose a reply and schedule its delivery

[Quote project](../examples/service-behavior.json) · [Typed selectors](service-http.md) · [Contract checks](service-contracts.md) · [Independent client](../checks/service_behavior.py)

## A retry followed by a discount

Open `antigem-mock example service-behavior.json` as an [HTTP service draft](services.md#operator-contract). Use the following sample in `service_preview`.

```json
{
  "method": "POST",
  "target": "/services/v1/sales/quote?tag=blue&tag=sale&filter[price][gte]=10",
  "account": "default",
  "headers": [["X-Client-Locale","en"]],
  "body": {"order":{"item":"p123","qty":3},"details":true},
  "timeline": {"actor":"slow","turn":1}
}
```

The first call by slow receives a 429 and a one-second Retry-After hint. Supply the same object under `versus` with turn 2. The second preview picks special, a 20% discount with quantity and item. Change only the locale to fr and the ordinary rule returns zero discount. Remove the sale tag, raise the minimum to 100 or set the quantity to 1 to see other ways to take that branch.

After activation, use the service key and `X-Mock-Actor: slow` in the real request. Send it twice. Turn numbers count successfully planned choices for one service, route, host key, run, actor and application subject. A selected error response or broken stream consumes its turn. A validation rejection, miss, tie, exhausted sequence or preview does not. The app chooses whether to retry. The mock never calls an upstream service.

## Matching and history

Inside an HTTP service, place a program in `behaviors` keyed by v2 route ID. Keep the ordinary route response for use when the program is removed. Each program contains a seed and up to 24 named branches. Every branch has an optional priority, optional when expression, selection mode and 1–32 choices. Use a low-priority unconditional branch for a default.

Use [nested predicates](matching.md) such as all, any and not. The service view includes only explicitly extracted `vars` plus attempt, turn, time_ms, actor, run, last_rule and route. Use `vars.labels[*]` with select any, all or count. A successful scalar capture can supply a reply field. Conditions can inspect typed header bindings, file dimensions or approved identity claims. Test presence on an optional value before comparing it with a literal. A native null and a missing field have different origins.

| Outcome | How to inspect it |
| --- | --- |
| Highest priority | Review decision.selection for candidate IDs, tested fields, match results, skipped counts, captures and the chosen index. |
| Equal top priorities | 409 branch_conflict. Resolve by changing a priority or making the guards exclusive. |
| No eligible branch | 404 branch_miss. Check the guards or add an explicit fallback. |
| Exhausted finite sequence | 410 sequence_exhausted. Use a fresh run, a cycle or an explicit next branch. |

The controller keeps the most recent 32 decisions. Oversized candidate lists may be truncated in history. Reapply a sample in preview to inspect the full decision. A comparison reports the first different byte offset in the encoded bodies, status equality and the changed binding names. A null offset indicates equal payloads.

### Choose an outcome

- **fixed** requires one choice.
- **sequence** uses the route turn as a one-based index into the choices. **cycle** wraps it. Changing branches does not restart the route counter.
- **weighted** uses positive integer weights up to 100,000. The seeded draw includes route, run, actor, turn, attempt and branch. Latency jitter uses a separate draw. Save these inputs with the project revision for a repeatable comparison.

The preview's optional timeline accepts turn, actor, run, last_rule, attempt, time_ms and seed. The live server uses route history and the existing simulation hints. A time hint never extends a real access grant. A reviewed activation, restore or drain resets the history. Up to 256 service owner contexts can have history per revision.

## Compose responses

A choice defaults to 200 and JSON. Set status to an integer or a binding. Use a body with literal data, `{"$get":"name"}`, or a boolean conditional like `{"$if":"details","then":{"$get":"quantity"}}`. Without an else branch a false object field is omitted. Loops expose the zero-based index binding. Rendering uses structural JSON serialization. A client value cannot introduce a new template or header.

| Encoding | Body and boundaries |
| --- | --- |
| json | One typed value |
| array | A JSON array of repeated records |
| text | UTF-8 scalar output, optionally repeated |
| binary | Static base64 decoded to at most 32 KiB |
| multipart | JSON parts in a multipart/mixed body with a closing delimiter |
| sse | Named event and one JSON data line per record |
| ndjson | One JSON value per line |
| empty | No body. Required for 204 and 205 |

Use up to eight safe x-fixture-* headers, content-language or numeric retry-after. An optional cookie object has a fixture_ name and a simple synthetic value. The host fixes scope, HttpOnly and SameSite attributes. Automatic ETags are available for GET and HEAD. A matching If-None-Match yields an empty 304. HEAD sends the representation length without its bytes. Select repeat in 1–128 for array, text, multipart, SSE or NDJSON. Output is bounded to 128 KiB and a separate expansion budget. A checked output contract requires JSON or array branches.

## Timing, failure and recovery

Each choice can include a delivery object. Delays use the service clock. The real host timeout remains independent.

| Control | Limit or effect |
| --- | --- |
| latency_ms and jitter_ms | Up to 30,000 and 5,000 respectively before headers. Jitter is a seeded addition. |
| chunk_bytes and interval_ms | At most 131,072 bytes per frame and 5,000 ms between frames. Zero chunk size selects the full response budget. |
| pause_after and pause_ms | Split at the requested byte and wait up to 30,000 ms before continuing. |
| cut_after | End the HTTP transfer with an error after the specified byte count. |
| disconnect_before | Close before response headers. Mutually exclusive with cut_after. |
| timeout_ms | A deadline of 1–60,000 ms. Timeout before headers yields 504. After headers it interrupts the body. |

Inspect the planned cost in preview. Limit a plan to 4,096 nominal chunks and 60 seconds of scheduled work. A byte boundary can split a nominal chunk. Delivery is pull-driven. Producer states include waiting_headers, headers, producing, produced, cancelled, disconnected, timeout, revoked and interrupted. Offered bytes are a local measurement. Compare a client trace to verify actual receipt.

To remove an injection, delete the delivery block and activate the reviewed revision. Reuse the same synthetic input and seed in a fresh run. Compare the payload with the unbroken preview. If a reply could be lost after committing a file, inspect its [receipt](service-uploads.md#receipts-and-recovery) before retrying.
