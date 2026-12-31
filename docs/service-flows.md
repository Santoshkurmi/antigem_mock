# Build an API workflow

[Shop project](../examples/service-flow.json) · [Database Studio](database-studio.md) · [Wire cases](../checks/service_flows.py) · [Keyboard checks](../studio/flows.mjs) · [Fixture-only workflows](workflows.md)

This editor runs business logic on generated HTTP collection routes. The same compiler checks visual edits, source edits and operator drafts. A debugger run starts with synthetic seeds and cannot commit. An activated flow can change the selected service dataset.

## Keyboard walkthrough

Run `antigem-mock ui --services` with a Studio build. Use Tab or Shift+Tab to reach controls and Enter to activate buttons. Use arrow keys and Enter to select options. To replace a field, focus it, select its contents, type and tab out.

1. In **API Studio → Design**, choose **Persistent shop** in Template and press **Use template**. The products, orders and favorites schema and seed generate 15 routes. Open **Flows** and select **Add checkout to this schema**. This keeps the same schema and seeds and replaces the order creation and product listing handlers. Alternatively load **Shop with flows** directly as a separate project.
2. Choose **pricing** in Function. Focus **Node delay**. Arrow Down moves to **Node match**. Use the remaining arrow keys, Home or End to navigate the graph. **Use outline** provides a linear list with the same controls and destination names.
3. Select **Node offer**. Change **value integer** from 20 to 10 and choose **Apply node**. An edited node has a colored edge and a text marker. **Check graph** should compile eight functions. See **Changes** for pricing.nodes.offer and the side-by-side source. **Export edit log** downloads the change paths, operations and old and new digests.
4. Return to **Graph**. The top **Undo** button recovers the prior draft. Reapply the 10 percent edit. Choose **checkout**, focus **Node save** and press B to set a breakpoint. You can also use **Set breakpoint** in the inspector.
5. Choose **Debug**. Press **Step** to evaluate the first middleware node. The next stop is channel.gate. Choose **Continue** to pause at checkout.save. Inspect the total of 1,260 cents. The seed has two staged stock changes. Choose **Continue** again. Expect HTTP 201, an order and a proposed event. Nothing is committed.
6. Return to **Graph → pricing** and expand **Functions and contracts**. In Earlier revision, choose a revision with pricing v1. Press **Restore function**. Select **Node offer** and verify 20. **Undo** recovers 10. Revisions belong to the in-memory editing session. Use [project files](service-files.md) to keep a reviewed definition across restart.
7. To slow down checkout, select **Node delay**, set ms to 5000 and choose **Apply node**. Check the graph, then **Review changes** and **Activate**. Use a second local client to submit an order. In **Running** inspect its run, revision and staged changes. Press the matching **Cancel** before the wait ends. The client receives 409 and stock is unchanged.
8. To add another route, expand **Generate a route flow**, select products and get, enter a unique handler ID and press **Generate handler**. Open Debug and run the generated GET sample for p1. Expect Blue mug. A generated detail read respects row visibility and hidden fields.

For the unedited shop, a POST to `/services/v1/shop/api/orders` with a service test key, a unique Idempotency-Key and the following JSON produces 1,120 cents.

```json
{"items":[{"id":"p1","quantity":1},{"id":"p3","quantity":1}],"coupon":"SAVE20"}
```

Add decline true to exercise a payment rejection. Set X-Fixture-Channel to blocked to reject before stock lookup. Submit an empty item list for a 422 validation error. Compare the service and [collection](collections.md) examples using a fresh run for each test.

## Compose the graph

Every HTTP service with a database can include workflows with schema antigem.service-flow/v1. A route names the collection, operation, ordered middleware, handler flow and successful status. Bind list, get, create, patch, replace or delete to enabled generated operations. In **Route and middleware**, edit the handler, status or comma-separated middleware names. Each middleware function accepts and returns an object, can reject a request and cannot write or publish. It passes its output to the next handler.

Open **Add a node** to choose a unique ID and kind. Inserting after a single next link rewires that edge. For a branch select the intended destination in the inspector. Delete leaves references available for repair. Under **Functions and contracts** add a function, set its input and output kinds and connect it by a call, middleware or route. **Make entry** starts a function at the selected node. Edit the complete graph under the service's **Source** tab. An invalid draft can be repaired before activation.

| Kind | Contract |
| --- | --- |
| parameter | Read body, params, query or approved headers, optionally one field with a type and default. Path params expose the resource id. Header access is limited to safe X-Fixture fields, X-Client-Locale and If-Match. |
| validate | Check a resolved value with a [local schema](service-contracts.md) and return field issues on failure. |
| lookup, list | Read a permitted record or the server's generated filtered, sorted and paginated result. The list uses the request query. |
| map | Construct an object from named expressions. A node ID names its result within this invocation. |
| calculate | Checked signed integer add, subtract, multiply, divide, array sum and a nonnegative discount with nearest-cent rounding. |
| branch | Compare two typed values with eq or ne, or integers with lt, lte, gt or gte. Choose yes or no. |
| call, loop | Invoke a typed function once or apply it to each array item up to a declared limit. Function inputs have separate local scopes. |
| parallel, join | Name two to eight branches and one matching join. Disjoint work shares a private transaction and starts at the same simulated time. The join uses the latest completion time. No host thread is allocated per branch. |
| transaction | Stage a create, patch, replace or delete using validated data, row permissions, conditional tags, computed values and relationship constraints. The graph controls checkout pricing and reservation when it replaces order creation. |
| wait | Advance the branch's simulated clock. The HTTP client waits on the shared service clock before commit. No SQLite transaction stays open during that wait. |
| event | Stage a bounded, screened application event. Ordered events and record changes enter one durable group at commit. |
| return, error | Return one typed value or immediately terminate with a declared error status and code. Errors discard the entire staged write set. |

Use text, integer, boolean, object, array or json as a function contract. Values are literals or references. For example `{"ref":"product","field":"stock","as":"integer"}` reads the stock field of a previous lookup and checks its type. Field extraction supports dotted keys and numeric array positions. A reference must exist along every incoming path. The compiler rejects dangling edges, cycles, incompatible expressions, missing joins, conflicting read/write sets, unreachable functions or nodes and mutations in a read-only route. Record-dependent values and declared field casts are checked when the node runs.

## Transaction and cancellation rules

Each live invocation is scoped to a service, tenant, actor and run. The scheduler computes staged work, releases the database lock, waits for simulated time, checks the host grant and any application identity, and reevaluates under the SQLite write transaction. A competing buyer can consume the last unit during the wait. The final check can then reject the second purchase. Each accepted write commits stock, order, receipt and event group together. Use the same idempotency key and identical request to recover a lost reply. Reusing the key with changed input conflicts. A bulk request cannot bypass an operation replaced by a flow.

A waiting request pins its compiled graph. Restoring a pricing function creates a new revision for later requests. An earlier request can finish at the earlier price if the project, schema and authorization still permit it. Draining the project cancels waiting work. A cancellation after commit cannot undo the write. Inspect the receipt. Owner data calls and the seed debugger evaluate logical time without waiting on a client socket.

Limit each graph to 128 KiB, 32 route bindings, 24 functions and 192 total nodes. Each function has up to 64 nodes. Runtime limits include 512 steps, call depth eight, loops of 1–32, 30,000 simulated milliseconds, 60 real seconds of waiting, 16 proposed events and 32 concurrently waiting requests. Keep at most 64 completion records. The Studio editing session retains up to 24 previous snapshots. Store important versions as project revisions.

## CLI and assistant operations

Use `POST /control/v1/services` with the owner CLI and these action names. The [management MCP](api-studio.md#let-an-assistant-design-the-service) uses the same names prefixed by service_ with projects enabled. Named grants use draft for scaffold and edit, test for debugging, read for status and state for cancellation.

| Action | Inputs |
| --- | --- |
| flow_scaffold | expected service revision, project and service. Omit route for shop checkout or pass route with collection, operation and flow ID for an individual handler. |
| flow_edit | expected, project, service and optional baseline graph or edits. A batch can put or remove nodes, replace a function, change its entry, set breakpoints or replace route bindings. Returns a checked project, callable effects and machine-readable changes. |
| flow_debug | expected, project, service and sample with tenant, actor, method, path, optional subject, headers and JSON body. Optional controls include steps, breakpoints, after, ignore_breakpoints and cancel_at. |
| flow_status | List pending transactions and recent terminal dispositions without their raw inputs. |
| flow_cancel | expected and pending transaction id. No effect on another run. |

The following edit changes the offer in a draft. Combine it with the current service revision, service name and project in a flow_edit request.

```json
{"op":"put","function":"pricing","node":"offer","value":{"kind":"return","value":10}}
```

Breakpoints use function.node names. To resume a deterministic seeded preview after a pause, repeat the same input with after set to the paused index plus one. To execute one additional node, pass the observed step count plus one in steps and set ignore_breakpoints true. A debugger trace is evidence about that seed. To verify a stored or concurrent effect, use independent calls like the [wire tests](../checks/service_flows.py).
