# Test an API with repeatable suites

[Shop suite](../examples/service-suite.json) · [Inventory suite](../examples/service-suite-inventory.json) · [Collections](collections.md) · [Offline CI](../checks/service_suite_ci.sh) · [Wire checks](../checks/service_suites.py) · [Browser exercise](../studio/suites.mjs)

## Find a one-cent checkout error

1. Start a Studio build with `antigem-mock ui --services`. In **API Studio**, load **Shop with flows**, review changes and activate.
2. Open **API Client → Suites**. Load the checkout example. Choose **Check plan**. The seed selects a repeatable order for four cases. The stock case contributes two rows. **Run suite** sends the requests over the local service port.
3. Expand the result labeled **Detected**. The negative control deliberately expected 1,121 cents. The actual 1,120 cents is correct. This control passes only because the specified assertion on the buy step detected the mismatch. A different failure or an unexpected success fails the control.
4. In purchase → buy enter `/total_cents` as JSON pointer and `1121` as expected JSON. Choose **Set field check**, check the plan again and run. Now purchase fails. Compare the first difference and the step bookmark. The server recorded just one purchase in that case.
5. Choose **Select purchase-0 for rerun**. Change the expected total to 1120, check the plan and run. Only this case runs in fresh state. Choose **Export report** for JSON, JUnit XML, text or Markdown. **Restore suite** loads the job’s definition for editing. It does not activate rules, recover credentials or send requests.

Use **Use HTTP draft** to start from a credential-free local request. Enter an expected status independently. Expand **Suite source and matrix** for additional steps, assertions or iteration data. **Generate boundary cases** makes an inactive draft from a schema and a valid object. It tries missing and null fields, bounds and adjacent integers. Supply expected statuses for every case before running. Schema-generated examples cannot establish the expected behavior of the service under test.

Use [performance profiles](service-performance.md) to repeat reviewed cases with warmup, independent lanes and explicit throughput and latency limits.

## Run in CI

The [executable CI example](../checks/service_suite_ci.sh) runs in an isolated Linux network namespace with a temporary home. It creates the shop from embedded examples, starts a memory-only service, executes two shards, checks the expected negative control, shuts down and parses both JUnit reports. Run it from the workspace root with the path to an existing full executable.

```sh
bash checks/service_suite_ci.sh target/release/antigem-mock
```

For an existing instance, replace READY with its private readiness file and SUITE.json with the suite definition. Use the current active revision. This example expects revision 1.

```sh
antigem-mock suite READY SUITE.json --expected 1 --format text
antigem-mock suite READY SUITE.json --expected 1 --shard 1/2 --format junit
antigem-mock suite READY SUITE.json --expected 1 --only purchase-0 --format json
```

Exit 0 means all selected cases passed. Exit 1 means a failed or interrupted report. Exit 2 covers invalid input, an invalid plan or a connection problem. Standard output contains the selected report. For private identity bindings, use the client or management commands below with a separate short-lived handle. Keep readiness files, handles and journals out of source control.

## Author a suite

Use `antigem.api-suite/v1` with id, environment, seed and cases. A scenario provides a service, setup, steps and teardown. Use existing [collection request syntax](collections.md) for each step with an ID and an explicit status. The runner links ordinary scenario steps in order. For branching, login, capture or repeat behavior, embed an existing collection instead. Each case can include a matrix of string-variable maps. The case ID and zero-based row index form the rerun ID.

```json
{
  "schema": "antigem.api-suite/v1",
  "id": "catalog",
  "seed": 137,
  "environment": "local",
  "cases": [{
    "id": "visible",
    "service": "shop",
    "matrix": [{"sku":"p1"},{"sku":"p2"}],
    "steps": [{"id":"read","status":200,"request":{"method":"GET","url":"/api/products/{{sku}}"}}],
    "assertions": {
      "read": {"absent":["/cost"],"no_effects":true,"privacy":true,"max_ms":3000}
    }
  }]
}
```

| Assertion | Observation |
| --- | --- |
| status | Required on each step. The comparison uses the actual wire status or the saved receipt in a lost-response exercise. |
| headers | One exact response value per lowercase, public header. Sensitive and ambiguous values fail. |
| json, body, absent | Match selected simple JSON pointers, an exact JSON document or absent fields. A JSON null is distinct from a missing location. Use the root pointer for the whole value. |
| schema | Validate the JSON response with the supported [contract profile](service-contracts.md). |
| min_ms, max_ms | Bound monotonic time through response completion. Each transfer also has a timeout. |
| frames | Exact ordered JSON values from SSE data records or NDJSON lines. Incomplete transfers, malformed framing, missing values and permutations are distinct failures. |
| chunks, bytes, sha256 | Check HTTP data-frame count, received bytes and content digest. Chunk boundaries are transport-specific. |
| data | Compare scoped state after the request. Examples include `/counts/orders`, `/events`, `/receipts`, `/assets`, `/files` and `/actions`. |
| receipt, lose_reply | Verify a database idempotency receipt. To model loss, discard the successful transfer for interpretation and recover the response from the server receipt. Use an independent disconnect test for transport-level loss. |
| no_effects | Compare case-local dataset version, counts, job metadata digest, database receipts, file and action counts. Use the [external worker observer](service-actions.md#qualified-host) for operating-system effects. |
| privacy | Reject screened credential markers, sensitive response keys or cookie values. Use synthetic fixtures. This check cannot recognize every possible form of private data. |
| eventually | Supply deadline_ms, interval_ms and attempts for a read-only request. The hard cap is 16 attempts within five seconds. Privacy and unexpected-write failures are terminal. |

For a deliberate negative control, set `negative` to a step and a failure code, for example `{"step":"read","code":"absence"}`. Infrastructure failures cannot act as positive evidence for a partial stream. The runner reports the first mismatching field, keeps safe scalar values, and masks text, headers, response bodies and account bindings.

## Execution and recovery

Each attempt uses its own disposable service run. Every case has independent setup and cleanup. A failed step follows the collection teardown. Canceling or reaching a deadline stops the active operation. Inspect a **reconcile** result and use its private run and operation metadata before attempting any further write. An ambiguous mutation preserves its run. Ordinary completed runs are removed. The source project and its default dataset are unchanged.

Sort by the digest of the seed and row ID. One-based shards select disjoint positions in that order. A specific row selection and a shard cannot be combined. A read-only case can request up to two retries. Each gets a fresh run and the report retains prior differences. No write case is retried automatically. Limits include 48 definitions, 64 rows, 256 declared steps across rows, 64 executed steps per attempt, 30 seconds per attempt, 90 seconds per job and two simultaneous jobs per operator. Keep the most recent eight jobs per operator. A partial report never passes. Its JUnit summary includes an explicit incomplete test error.

Use the owner endpoint `POST /control/v1/service-client`. [Management MCP](api-studio.md#let-an-assistant-design-the-service) exposes the same operations with a `service_` prefix under `--projects`. Running or canceling requires a write-capable operator. A batch includes the suite, expected service revision and optionally only, shard or a private bindings map. A shard contains index and total.

| Action | Purpose |
| --- | --- |
| client_suite_template | Read shop or inventory by name. |
| client_suite_boundary | Supply service, path, schema and sample. Review the generated draft. |
| client_suite_validate | Compile a batch. Inspect its order, project digest, revision, script generation, environment, seed and mutation count. |
| client_suite_run | Submit that batch with reviewed equal to the exact review digest. |
| client_suite_status, client_suite_cancel | Use id to follow progress, inspect failures or stop. |
| client_suite_restore | Recover the inert source from a retained job by id. |
| client_suite_report | Supply id and format text, markdown, json or junit. Include the report and sanitized suite in CI evidence. |

Private binding maps are used during execution and excluded from the restored definition. Export a verified suite to preserve it across restart. Reopen the same project and check the revision and environment again. Recreate any temporary bindings. WebSocket reconnection, manual operator contention, process termination and cross-restart persistence also require their dedicated [independent scenario exercises](service-scenarios.md#cases).
