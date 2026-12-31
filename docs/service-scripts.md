# Add JavaScript to a simulated service

[Discount declaration](../examples/discount-script.json) · [Checkout graph](service-flows.md) · [Independent wire cases](../checks/service_scripts.py) · [Browser exercise](../studio/scripts.mjs)

## Try an extra discount

Build the CLI with the `studio,scripting` features on Linux x86-64. Add `realtime` for WebSocket hooks. The `distribution` feature includes these options. The worker needs procfs, resource limits and seccomp. Other targets and builds without the engine refuse `--scripts`.

1. Start `antigem-mock ui --services --scripts`. Load the private owner file into Studio. Activating scripts disables automatic browser sign-in. Keep this file outside your project.
2. In **API Studio**, select **Shop with flows**, choose **Use template**, then **Review changes** and **Activate**.
3. Open **Scripts → Discount example**. This reduces the result of `charge.discount` by another 25 percent. Expand **Database fields, events, variables and seed**. The script can read only the price of product p1 from records the buyer can already read.
4. Choose **Lint and review**. Compare the source, hook, target, declared access and digest. Choose **Approve fixture only**. Enter `discount` in **Breakpoint** and run the fixture. Inspect the projected price check, virtual time and repeatable draw. Clear the breakpoint to rerun from the start and see 840 cents. Fixture reads come from the supplied example rows.
5. Review again and choose **Attach to service → Confirm attachment**. Send the following request to `POST /services/v1/shop/api/orders` from [API Client](api-client.md). Use JSON, the service test key, a fresh run and a unique Idempotency-Key.

```json
{"items":[{"id":"p1","quantity":1},{"id":"p3","quantity":1}],"coupon":"SAVE20"}
```

The original total is 1,120 cents. The live order now saves 840 cents. A GET on the same run reads it back. Repeat the same body and idempotency key to recover a lost response without a second purchase. The declarative graph debugger and route preview stay independent of runtime grants.

## Hook contracts

Every declaration uses `antigem.javascript/v1`, a unique local ID, service ID, hook, target and a strict JavaScript function body. Return a finite JSON value. Inputs are frozen copies. Lint checks syntax, bindings and declared capabilities. It cannot predict all runtime errors. Unavailable operations fail. Use only synthetic data throughout.

| Hook | Binding and input | Result |
| --- | --- | --- |
| validation | HTTP route ID, after normal matching and input checks | Return true to proceed. A false result produces 422. |
| mapping | Same route, request method, raw JSON body and safe typed fields from selector bindings, response body in value | Replace the JSON payload. Forms supply declared fields. |
| response | Same route after mapping, response status and body | Replace the JSON payload. Recheck the output contract before returning it. |
| workflow | Function.node on Calculate, Map or Return, current value, body and scoped projections | Transform a typed value within the existing transaction. Errors roll back staged writes. |
| socket | Declared incoming event after its schema and guard, original event data and turn | Transform outgoing data. The declared destination, timing and event name remain fixed. |
| pre_request | Collection.step, case variables and prepared JSON request body | Return a JSON object or null for a bodyless request. Keep the original method, target, headers and identity. |
| post_response | Same collection step, status and JSON result, including receipt recovery | Add assertions and case variables. An assertion failure fails the step. A committed mutation remains committed. |

Simple HTTP hooks require a JSON response. HEAD, uploads, extensions and conditional behavior programs use their own execution paths. An invalid or deliberately negative contract fixture keeps its original behavior. Collection hooks apply to matching IDs within the chosen service revision, across environments and actors. Do not reuse a target name for unrelated collections. Login and token exchange steps under `/_auth` are excluded. Changes to live grants invalidate waiting workflows and active collection cases. Reconcile any earlier writes by receipt.

| Declaration | Available API and checks |
| --- | --- |
| access | List any of `value`, `request`, `response` and `event` to expose the corresponding property on `api`. Unused inputs are null. Sensitive property names and credential markers are filtered. |
| clock, random in access | `api.now()` returns fixture now_ms or elapsed workflow milliseconds, otherwise zero. `api.random()` and Math.random use a per-invocation 32-bit seed. Use the sequence for simulated values only. |
| assert, debug in access | `api.assert(name, boolean)` and `api.checkpoint(name, value)` allow 16 entries each. Only a fixture can pause. Rerun with the same inputs to continue. |
| reads | Up to eight exact table, ID and field selections. `api.db.get(table, id)` reads the current staged row under normal read authorization. Hidden fields, undeclared rows and new dependencies between parallel writers and readers are rejected. |
| events | `api.emit(name, object)` stages up to eight named event payloads in a workflow function that already supports events. The graph retains its aggregate limit. |
| variables | `api.vars.get(name)` and `api.vars.set(name, string)` read and write up to 16 named case variables. Capture names, credentials and nested variable substitutions are protected. |

### Collection assertion

For a checkout step in a collection named prices, use `post_response`, target `prices.buy` and access `["response","assert"]`.

```js
api.assert("created", api.response.status === 201)
api.assert("discounted", api.response.body.total_cents === 840)
return true
```

[Postman scripts](https://learning.postman.com/docs/tests-and-scripts/write-scripts/test-scripts) use a different API. The [collection converter](collection-exchange.md) preserves source as inactive text and reports conversion gaps. Translate tests explicitly. There is no pm object, implicit environment, global state, callback queue, package loader, external request, direct SQL or command execution. Model control flow with collection branches and the visual graph.

## Management and exchange

Use the owner endpoint `POST /control/v1/service-scripts`. The CLI accepts `antigem-mock api READY POST /control/v1/service-scripts -` with a JSON action on standard input. For an [MCP operator](api-studio.md#let-an-assistant-design-the-service) with `--projects`, prefix the action with `service_` and supply the other fields as arguments. Enable `--write` for proposals and changes. A delegated operator also needs the corresponding scope.

| Action | Fields | Authority |
| --- | --- | --- |
| script_status | None | Read session grants, limits and pending digests. Only the owner endpoint shows all pending source. |
| script_review | expected service revision, script declaration | Draft. Compiles in a worker without running the body. A new proposal gets a fresh digest. |
| script_decide | expected, id, reviewed digest, mode fixture, live or deny | Local host only. Compare the complete declaration and revision before approving. |
| script_test | expected, id, reviewed, context, optional breakpoint and delay_ms up to 5000 | Test with synthetic JSON. Poll script_result with job. |
| script_cancel, script_revoke | job for cancellation, expected and id for revocation | State. Revocation also discards previous fixture outputs. |
| script_export | id | Export a declaration inside an inactive envelope. The approved copy takes precedence over a new draft with the same ID. |
| script_disable | None | Local host only. Clears approvals and pending work. Restart to opt in again. |

Store reviewed source envelopes as independent JSON fixtures in Git. Imports cannot carry authority. The project loader never runs source. Keep the live SQLite database, recordings, keys and private owner files out of Git. Runtime filters cannot guarantee that arbitrary source or generated data is free of confidential information. Inspect every export.

## Engine review and limits

| Candidate | License and deployment | Decision |
| --- | --- | --- |
| [QuickJS-NG](https://github.com/quickjs-ng/quickjs) with [rquickjs](https://github.com/DelSkayn/rquickjs) | MIT, native C with Rust bindings, separate toolchain per target. [Runtime controls](https://docs.rs/rquickjs/0.15.0/rquickjs/struct.Runtime.html) cover heap, stack and interrupt callbacks. | Selected the pinned 0.15.0 bindings and bundled QuickJS-NG 0.18.0. Initialize the engine’s promise classes for correct cleanup. Hide the global and reject pending jobs. |
| [Boa](https://github.com/boa-dev/boa) | MIT or Unlicense, Rust. [Runtime limits](https://docs.rs/boa_engine/latest/boa_engine/vm/struct.RuntimeLimits.html) include loops, recursion and stack. | A plausible Rust option. A separate heap policy, process boundary and deterministic bridge would still be needed. |
| [Rhai](https://github.com/rhaiscript/rhai) | MIT or Apache-2.0, Rust. Its [operation limits](https://rhai.rs/book/safety/max-operations.html) need explicit configuration. | Useful for small Rust-native formulas. It adds a second language for users and cannot run their JavaScript. Keep it as a future expression option. |
| [Node vm](https://nodejs.org/api/vm.html) | External Node runtime with its own dependency notices. The documentation warns against using vm for security isolation. | Avoid relying on context separation for untrusted scripts. A named Node command would need its own host grant and worker confinement. |

The [worker](../crates/cli/src/server/custom/services/scripts/engine.rs) starts a fresh copy of the executable with an empty environment and only standard streams. Before reading input, it checks descriptors, applies resource and syscall limits, and verifies that file opens and socket creation fail. No ambient host callbacks or module loader are registered. The [bridge](../crates/cli/src/server/custom/services/scripts/runtime.js) copies only approved inputs. The host rechecks the entire result.

Limits are 8 KiB of source in 200 lines, 64 KiB worker input, 16 KiB output, 8 MiB JS heap, 256 KiB JS stack, 256 MiB address space, 80 interrupt intervals, 120 ms engine budget and 700 ms parent deadline. The pinned engine uses a 10,000-count polling interval at its interrupt sites. This is a coarse operation budget. The outer deadline also covers expensive built-ins. At most four children can execute together and a graph evaluation can invoke at most eight scripts. Synchronous hooks add process startup and execution time to requests. Keep high-volume paths declarative.

## Recovery

Revoke a single ID or disable the engine. Replacing a service revision, draining, restoring and restarting clear approvals. Saved data remains subject to the project’s storage policy. Check receipts before retrying a canceled client request. A failure to start or confine a worker returns an error without falling back to evaluating code in the server. A build without scripting can load the same declarative project.
