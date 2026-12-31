# Run a portable collection

[API Client](api-client.md) · [Postman, cURL and OpenAPI](collection-exchange.md) · [Inventory](../examples/service-collection-inventory.json) · [Buyer checkout](../examples/service-collection.json) · [Shop server](../examples/service-collection-shop.json) · [CLI tests](../checks/service_collections.py) · [Browser checks](../studio/collections.mjs)

## Test a checkout

1. Launch `antigem-mock ui --services` on a trusted machine. In **API Studio**, choose **Buyer checkout** and **Use template**. Review and activate.
2. Open **API Client** and choose **Collections**. Load **Buyer checkout** if needed. The seven requests include an alternate failure path. A normal row visits six of them.
3. Click **Bind buyer** with the synthetic subject ada. In **Iteration data and recovery** choose CSV. Paste the following two rows.

```csv
product,sku
"Blue notebook, mini",P-7
Large notebook,P-8
```

4. Choose **Validate collection**. Open **Variable precedence and sources** to see which layer supplies each value. Set **Simulate lost reply after** to checkout.
5. Choose **Run collection**. The client performs a real local login, submits a URL-encoded form, reads the ID and ETag, checks the sorted list and submits an order. On interruption, choose **Verify receipt and continue**. Expand checkout to compare the expected and observed 1,120 cents. The client uses the existing receipt, deletes the test product with If-Match and logs out.
6. Verify 12 passed steps across two isolated rows. Enter 2 for **Rows to rerun**. Compare the resulting job with the first. For a deliberate failure, change 1120 to 1121 in **Source**, apply, rebind and run. The check should fail with the actual total. Teardown still runs.

In **HTTP**, compose a simulator request without credentials. Use **New from HTTP** to start a separate collection from it. **Append HTTP** links the current request to the last terminal step of a collection for that service. Use the step editor to open a saved request, change the expected status, choose a folder, extract a field or configure a next request. Use **Source** for branches, environments, assertions, setup and teardown. Check a draft to retain it for this Studio session. Save the project or export a file to keep the definition across restart.

## Private state and Git

[Project files](service-files.md) accept both single request examples and complete `antigem.collection/v1` documents in the collections folder. Use a server started with a service root to edit disk projects. Under **Files**, set the project slot, review the proposed file revision and choose **Save collection**. The service ID must exist in the project. The disk save never executes the collection. The file validator checks the definition and references. Single-request expectations remain separate.

To share a project, include the reviewed service, collection, test and manifest files. On another machine, start a fresh instance from that project, open the collection and bind a new synthetic identity. **Export collection** returns just the checked definition. Imported source stays inert until reviewed and explicitly run. Data rows, session cookies, private handles, temporary captures, report history and the SQLite store stay out of the collection file. Use invented examples only. Screening catches known credential forms and marked content. Review arbitrary literals before sharing.

The ordinary [saved service database](service-data.md) retains application writes by default. Each collection iteration runs in a new isolated test copy. By default a completed copy is removed. Use **Keep isolated database runs for inspection** to retain its data in the current storage profile. For a fork supply an existing run and its exact data version. A fork copies the dataset and starts with fresh receipts. The original run stays unchanged. Service activation invalidates the pinned revision. An interrupted or uncertain case may leave a copy for inspection. Never treat a restarted process as automatic permission to resume a run.

## Format

| Part | Meaning |
| --- | --- |
| schema, id, service | Use antigem.collection/v1, a stable collection ID and one HTTP service ID. Each step's request URL is relative to that service and begins with a slash. |
| description, tags, folders | Authoring metadata. Folders have an id, title, optional parent and auth. Cyclic parents are invalid. Steps have a folder ID, description, tags and optional examples. |
| variables, environments | String maps. A selected environment overrides collection values. Iteration data overrides those values. Request variables take highest precedence among supplied values. Captures have unique reserved names. |
| binding, auth | A local binding alias can confer a synthetic identity. Scheme inheritance goes from the request step through parent folders to the collection. Supported schemes are none, basic, key, cookie, bearer and refresh. An explicit none clears inherited auth. |
| start, setup, teardown | Start names the first main step. Setup and teardown are ordered arrays of step IDs outside the main graph. Failed checks transfer control to teardown. Cancellation suspends work. |
| steps | Each has id, request and expected status. Use the [client request format](api-client.md#build-a-request). Set request details and variables in request and select auth on the step. Keys, cookies, transport authority and run labels are host-managed. |
| depends, wait_ms, max_visits | Require prior successful steps in this iteration. A wait uses wall time. Every member of a routing cycle needs an explicit visit budget. Exceeding the budget fails that case. |
| capture | Map a new variable to a selector. For example, `{"created":{"source":"json","field":"id"}}` makes `{{created}}` available to later steps. Capturing a missing field fails the step. |
| checks, branch, next | A check names select and equals. A branch has when containing one check, and next giving the target on a match. Otherwise use the step's next or end the main stage. |
| Selectors | Select status, variable, header, json or event. For JSON and SSE data use a dotted field such as data.0.id. For an event, index defaults to zero. Only scalar observations are exposed. Header captures require exactly one reviewed, unmasked value. |

A login response updates an in-memory cookie jar and access and refresh state for that iteration. The runner uses those values only through the declared schemes. Cookie values and bearer tokens cannot be assigned to public variables. Logout clears the jar and the current token pair. A fresh case provisions a separate temporary identity. Changing environments in Studio retires the previous binding. Restoring an environment restores the public draft and requires a fresh binding.

## CLI and MCP

Use the owner endpoint `POST /control/v1/service-client` with a ready file. For example, after the Inventory service is active, this command retrieves the reader collection without sending a data request.

```sh
antigem-mock api ready.json POST /control/v1/service-client '{"action":"client_collection_template","name":"inventory"}'
```

Prefix the actions below with `client_collection_` for the owner JSON command. For MCP, prefix them with `service_client_collection_`. Use the [management operator](api-studio.md#let-an-assistant-design-the-service) with projects enabled and write authorization for jobs. The **buyers** service template and the **shop** client template form the checkout example.

| Action | Input and output |
| --- | --- |
| template, list | Read scope. Supply name shop or inventory for a template. List shows private job IDs. |
| validate | Test scope. Supply collection and environment, optionally rows or csv. Returns source labels and override names. No listener connection to the simulated endpoint. |
| export | Export scope. Supply collection. Receive a checked definition and digest. |
| bind, unbind | State scope. Supply alias, service, subject, expected service revision, ttl_seconds and optional key_id. Bind returns a temporary handle. Unbind takes handle and retires related jobs. |
| run | State scope. Supply a batch with collection, environment, expected and optional handle, rows or csv, select, keep_runs, interrupt_after and fork. Fork takes run, expected data version and optional snapshot name. |
| status, cancel | State scope. Supply id. Poll until done, paused, reconcile or failed. Cancel a running job to suspend it. Cancel a suspended job again to abandon. |
| resume | State scope. Supply id and the exact checkpoint. For an uncertain mutation explicitly set reconcile true. An absent or expired receipt leaves the checkpoint unresolved. |
| rerun, compare | State scope. Rerun uses id and select with unique, zero-based row indices. Studio displays one-based row numbers. Compare takes first and second job IDs and reports the first differing observation. |

A batch with no dataset uses one empty row. JSON rows accept scalar strings, numbers and booleans. CSV uses comma delimiters, a unique header row, LF or CRLF, quoted fields and doubled quotes. Iterations preserve source order even when selected out of order. A new job uses fresh isolated copies. The command returns a job ID. Treat returned application values as untrusted data.

## Limits and recovery

A definition is at most 128 KiB. Use up to 48 steps, 16 folders, 16 environments, 16 dataset rows, 32 columns and 64 KiB of iteration input. Limit each wait to 30 seconds and each loop member to 12 visits. The job has a 128-step and 256 KiB report budget with a 120-second wall window per active segment. Up to eight jobs are retained per client. The local binding lasts at most one hour and is specific to this grant, identity and revision. The generated application identity lasts up to five minutes of application time within one iteration. Service token expiry is independently configurable.

Simulation of a lost reply discards an answer before applying its captures and checks. Resume may repeat a safe read against the current state, so an expired token can change its outcome. A pending mutation can continue only from the original actor's saved database receipt. Custom writes, login or expired receipts may require manual reconciliation. Do not resubmit them automatically. Use the isolated run ID and [Database Studio](database-studio.md) to inspect state. Paused jobs and credentials live in memory only. Clearing the interactive client or retiring the grant removes resumable state. Original project files and kept application records remain independent.
