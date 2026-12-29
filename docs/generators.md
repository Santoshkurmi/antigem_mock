# Generate a large response

[Small recipes](../examples/loops.yaml) · [1 GiB ledger](../examples/one-gib.yaml) · [Nested field report](../examples/long-run.yaml) · [Workloads](long-runs.md#workloads)

## Start small

Use a default-feature [release binary](replay.md#run-a-turn). Explore a recipe without sending the complete output to the terminal.

```sh
target/release/antigem-mock generate examples/loops.yaml outline
target/release/antigem-mock generate examples/one-gib.yaml ledger --preview
target/release/antigem-mock generate examples/one-gib.yaml ledger --measure
target/release/antigem-mock generate examples/long-run.yaml notes --measure
```

The preview prints the immutable recipe fingerprint, checked upper bounds and known exact size. Measure computes the real content and drops it into a counting hash sink. The generator's summary on stderr includes record count, steps, decoded bytes, chunk count, digest, markers and token estimates. Never send a 1 GiB response to an ordinary terminal, nonstreaming SDK or text editor.

### Point a client at it

Start `target/release/antigem-mock serve --scenario examples/loops.yaml` and use the [example client](../examples/client.py) with Hello. The output is a short chapter outline with a Markdown heading and a repeating terrain list. Cities, Source and Table select zipped CSV rows, fenced source and JSON records. Use the rule editor or change the YAML to select your own model and condition.

For the large case, opt into a separate synthetic model with generous limits.

```sh
target/release/antigem-mock serve --scenario examples/one-gib.yaml \
  --catalog fixtures/large-catalog.json --connection-timeout 300
```

POST the following JSON to `/openai/v1/chat/completions` with the **test** bearer on the printed local data port. Consume content deltas incrementally. For an independent example see [the counting consumer](../checks/large.py). The [catalog](../fixtures/large-catalog.json) contains synthetic, intentionally oversized limits. Never change a real provider's settings for this test.

```json
{"model":"long-text","stream":true,"messages":[{"role":"user","content":"Emit the large ledger"}]}
```

The same generated text can be requested on `/openai/v1/generate` for NDJSON with byte offsets and a final digest. This local extension accepts a Chat-shaped input. It rejects literal rules and requires streaming enabled on the instance.

| Route | Delivery options | How to recover the logical payload |
| --- | --- | --- |
| Chat Completions | JSON response or SSE | Read assistant content or concatenate only content deltas |
| Local generate | NDJSON | Concatenate text fields. Verify offsets and final done summary. |
| Anthropic Messages | JSON response or SSE | Read the first text block or join its text deltas. Supply explicit max_tokens. |
| Gemini GenerateContent | JSON response, SSE or supported streamed array | Concatenate text parts in wire order. Supply a compatible generationConfig. |
| CLI | Raw UTF-8, counting mode, new private artifact | Hash the emitted bytes. No HTTP wrapping. |

The generator follows the chosen rule. Drafting an array or CSV means generating **assistant text** containing that representation. Large Responses and Interactions items, mixed tool proposals, multiple choices and additional schema constraints are not supported on this path. Use an ordinary rule for those cases. JSON bodies are encoded incrementally, but an SDK may still materialize the entire decoded response. SSE and NDJSON are the preferred large transports.

## Compose loops

Put definitions under generators and select a name with `actions: [{generate: report}, {finish: stop}]`. Use one root loop per definition. Specify a kind and optional emit controls. Body entries can themselves be loops.

| Operator | Fields and semantics |
| --- | --- |
| repeat | times, index, body. One-based index. Zero iterations produces an empty payload or empty array. |
| range | start, end, step, index, body. Exclusive end, signed nonzero step. |
| for_each | index and either values (scalars) or zip (equal-length columns). Read `${row}`, `${row.index}` or `${row.city}`. Nested loops create a bounded product without allocating the product. |
| while | start, step, limit, index, condition and body. Test before an iteration. |
| until | Same fields. Test after the first body. The condition must terminate within limit, including when an early exit is also declared. |
| break, continue | Test object with index and exactly one of eq, lt, gte or positive multiple_of. Optional target names a live enclosing loop. |

Loop checks use the signed counter. The separate ordinal is one-based. Bindings cannot shadow ancestors. The compiler checks count overflow, range endpoints, nesting, maximum steps and fixed lengths. Charge one step per iteration and one per executed body entry, including nested loop invocations. Jumps can reduce the actual step and item counts. A control path with no data for 4,096 operations fails to avoid starvation.

| Kind | Body writers |
| --- | --- |
| utf8_text, markdown, source | text, marker with name and text, fixed_line with bytes_including_lf, prefix, suffix and one-byte ASCII fill or varied-ascii, rotate with a list, choose with a purpose and weighted labels. Source can specify a fence language. |
| csv, table | row with string cells. CSV escapes embedded quotes. Table escapes pipes and line breaks. |
| json, json_lines | record with arbitrary bounded JSON. Substitute a typed loop value with `{"$index":"row"}`. Interpolated strings stay strings. Separators and the closing bracket are generated automatically. |

Use `exact_bytes` for decoded UTF-8 bytes, `exact_items` for emitted body entries, or `exact_tokens` together with `tokenizer: unicode-whitespace/v1` for a deterministic count of whitespace-separated runs. The latter is a synthetic tokenizer using the pinned Rust Unicode whitespace classification. No vendor tokenizer is inferred. Approximate tokens are ceiling(bytes / 4). A known impossible fixed size fails before transfer. Dynamic size, item and token targets are verified before successful termination. An impossible padding operation or limit crossing never produces a success marker.

### Budgets and interruption

The most restrictive configured budget applies. The generator defaults to 64 MiB per reply, one million loop steps, six nesting levels, one concurrent generator, 60 seconds and 64 MiB per private CLI artifact. Host ceilings are 2 GiB per payload or artifact, 20 million steps, eight levels, eight generators and one hour. Default connection timeout is 60 seconds. A separate operator override allows 1–3,600 seconds on the data listener. The model output or explicit client output limit contributes four decoded bytes per configured token. Context admission still applies. Emitted HTTP body bytes have a separate 8 GiB ceiling.

Set emit.target_chunk_bytes from 4 through 65,536 and tick_ms from 0 through 10,000. A chunk ends at a complete UTF-8 boundary. Fixed lines and individual writer fragments may not exceed 64 KiB. The ordinary short-stream schedule does not buffer or time these generated records. HTTP clients drive production through backpressure. A stalled receiver can be disconnected by the independent control listener.

GET `/control/v1/generators` for active IDs on the owner port. POST `{"id":1,"command":"pause"}` to that same route, substituting the actual ID. Resume with resume, or stop with cancel. Pause does not extend the wall deadline. The inspector shows bounded progress, body bytes and a digest of the emitted prefix. It cannot retain the full reply. Markers record the latest byte offset per name for at most 64 names.

### Pause and resume the CLI

```sh
target/release/antigem-mock generate examples/long-run.yaml notes \
  --pause-after 10 > first.part 2> cursor.json
target/release/antigem-mock generate examples/long-run.yaml notes \
  --resume cursor.json > remainder.part 2> complete.json
```

Use a fresh private directory for the redirected files and supply the correct paths to the executable and recipe. A pause exits 3. Use the same chunk size for resume. The cursor carries no expanded data. The CLI regenerates the prefix and checks its count, SHA-256 and recipe fingerprint before writing the suffix. The Rust library can also clone a cursor at a chunk boundary to resume directly in memory. Changing a program or cursor rejects the request. The replay cost for a file cursor grows with the prefix.

Use `--artifact NEW_FILE` for a new local file with restrictive creation permissions. A normal error or pause removes incomplete material on Linux. A forced process kill can leave a partial artifact. Inspect the summary and digest before using it. The service never accepts an arbitrary artifact path from a model request. It does not try to reopen an interrupted SDK stream.

### Verification

Run `bash checks/large.sh` after a full build on the Linux verification host. This exercises L01–L04 twice in a private network namespace, once untraced and once under independent network observation. Each pass transfers more than 4 GiB over loopback. The ordinary phase suite runs a short variant. A result applies only to the measured mode, transport and host.
