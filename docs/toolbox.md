# Tool registry and synthetic execution

[Tool-call formats](tool-calls.md) · [Inventory](../examples/toolbox.json) · [Client](../examples/tool_client.py) · [Isolation](safety.md) · [Workflows](agents.md)

Install a local tool peer when you want to test discovery, permissions, progress or missing acknowledgments. An ordinary provider simulation runs without this peer. The registry starts empty. Every handler in this guide uses synthetic data in memory. A client can still call its own tools, so use an isolated application.

## Try the complete loop

1. Build the [Studio preview](preview.md#start). Start `target/release/antigem-mock serve --scenario examples/tools.yaml`. Open the control URL with the owner credential file.
2. Under **Tool registry**, choose **Load sample tools**. Review the inventory and select **Install inventory**. Each declared example and expected result must match its schema and handler.
3. From the repository root, run one of the clients below. Give the client the public readiness JSON printed at startup. The example uses the test token for provider and peer requests. No credential goes into a command argument.
4. Inspect a call in Studio. A pending approval shows the exact arguments, key ID, actor, turn and run. Verify them to enable **Approve once** or deny it. Inspect the receipt and the separate returned-content marker. Download a trace only for synthetic input you can share.

```sh
python3 -B examples/tool_client.py notes
python3 -B examples/tool_client.py hosted
python3 -B examples/tool_client.py calendar
python3 -B examples/tool_client.py client
```

| Example | Participant | Evidence |
| --- | --- | --- |
| `notes` | A local Chat client discovers `read_note`, sends the schema to the provider, invokes two synthetic peer calls and returns their JSON | Two distinct proposal IDs, two results matched by content digest and a final assistant reply |
| `hosted` | A synthetic hosted search | Two progress events and a hosted result. No remote search or code execution |
| `calendar` | An approval-gated mock peer | Owner grant or denial. A grant permits one synthetic result, with no real calendar changes |
| `client` | A client claiming success without executing anything | The reported result has no execution receipt. Observation remains `unknown` and `verified` stays false |

The sample also includes a request-to-response HTTP lookup, an inventory reservation with a lost acknowledgment and an issue tracker visible to the actor `writer` that fails on the first invocation. A deterministic schedule uses invocation ordinal per key, run, actor, canonical tool name and tool revision. Retrying an already started call reuses the ordinal.

## Data peer

Send JSON POST requests to `/tools/v1/dispatch` at the **data** address. Supply your instance's test bearer and both `x-mock-run` and `x-mock-actor`. A restricted test key needs `tools` scope and no provider restriction. Add `generate` to use the provider bridge. Actor labels partition a simulation. Anyone who shares the same test credential can supply those labels, so use a separate key per trust boundary.

Discover first. Use the actual returned offer ID and tool revision in this example.

```json
{"action":"discover","ttl_ms":60000}
```

```json
{
  "action":"propose",
  "request":{
    "offer":1,"tool":"inventory","revision":1,"turn":1,
    "call_id":"stock1","timeout_ms":30000,"arguments":{"sku":"B1"}
  }
}
```

The alias resolves to `reserve_stock`. Approve it in Studio, then invoke it.

```json
{"action":"invoke","call_id":"stock1"}
```

This particular fixture returns HTTP 504 with `acknowledgment_lost` on its first invocation. Poll with `{"action":"poll","call_id":"stock1"}`. Leave an unknown result unresolved until the owner checks **Reconcile receipt**. The owner may disable the handler first. The retained result survives until service shutdown. Poll again to observe the original synthetic receipt and its ID. Supply the exact returned ID in place of the example below.

```json
{"action":"return","call_id":"stock1","result_id":"result_1","content":{"reserved":"B1"}}
```

A client-owned call has no result ID. Its `return` value is a claim checked against the result schema. Reusing the same call with identical arguments and results is safe. A conflicting call, result or digest is refused. `cancel` uses the same call ID and ends an unfinished operation. Once a receipt exists it cannot be canceled or recreated. A client already executing an external operation may have acted before cancellation.

Use `poll` for progressive output. Events carry virtual milliseconds and a stage. In **Settings**, pause or step the [provider clock](timeline.md) to force exact deadline cases. Offer lifetime and invocation timeout each accept 1–300,000 ms. The earlier deadline wins. A result due exactly at the deadline is available. Keys and process shutdown retain independent limits.

## Provider bridge

After discovery, use one of the offered schemas when composing a [portable call fixture](tool-calls.md). Include the same test key and actor labels plus `x-mock-tool-offer` containing the decimal offer ID on the model request. The service checks both the client schema and the registry, then registers a proposal only after complete delivery. Poll or invoke using the native call ID. Return the exact receipt content as one JSON text part for each result, preserving status. A mixed group is checked before any result is marked returned.

This bridge is exercised over Chat Completions. The plain tool peer is independent of provider choice. Legacy provider-only blocks, malformed calls and manual staged proposals cannot use the automatic bridge. Without its header, the pre-existing [provider-only path](tool-calls.md) stays available. A bare function result on that path establishes no evidence of execution.

## Author a handler

Open **Edit inventory**. Increment the relevant tool revision when changing a definition. The editor sets the next inventory revision. It preserves your draft across page changes and detects a concurrent editor's newer version. Installation is atomic. A replacement expires all offers and disables unfinished calls. Disabling a single tool expires offers and stops that tool's unfinished work. Neither operation resolves an ambiguous receipt.

- A `client` definition omits `handler`. The `peer` and `hosted` modes require one. Each tool declares `arguments` and `result` schemas, an `example` argument object and an `expected` successful result.
- Use `aliases` for additional names and `actors`, `runs` and `keys` for optional allowlists. An empty list permits any member of that dimension. The `write` class always requires review. Use `approval: true` on a read to request review too.
- `handler.output` can be a literal object, array or scalar. Insert a typed value with `{"$arg":"title"}`. Use `{"$lookup":"id"}` against a local `table` or combine scalar fragments with `{"$join":["Found ",{"$arg":"sku"}]}`. Substitutions never execute further expressions.
- `delay_ms` sets virtual completion time. Use ordered `progress` entries with `at_ms` and `text`. Set `fail_on` or `lose_ack_on` to arrays of one-based ordinals. An error receipt has `ok: false`. A write fixture simulates the receipt only. Use a stateful world for tests requiring actual state changes.

The inventory is bounded to 64 tools and 256 KiB of normalized JSON. Each example input and generated result is limited to 8 KiB. There are at most 24 progress steps per call, 512 active offers and 512 retained jobs per instance. Calls remain in memory through key revocation for owner review. Start a fresh instance to discard them. An old offer, grant or result cannot be restored by replaying a recording.

## Owner API

Use the separate control listener with an owner bearer. GET `/control/v1/toolbox` lists metadata. JSON POST actions on the same path include `example`, `source`, `install` with `expected` and `inventory`, `disable` with `expected` and `name`, and `inspect` with the returned `target`. Decisions require the precise `target` and `binding` from inspection. Use `decide` with boolean `allow` or `reconcile`. A binding identifies a request and its scope. It grants no power on its own. Never forward owner authorization to the application or a model.

The [independent test](../checks/toolbox.py) deliberately changes a grant binding, swaps returned contents, interrupts a call mid-argument, races identical invocations, revokes a delayed job and reports a client success without evidence. It also passes a denial to a two-actor conversation and compares its restored checkpoint against an uninterrupted run.
