# Prepare a developer handoff

[Reference](service-reference.md) · [Shop](../examples/service-data.json) · [Workflow](service-flows.md) · [Independent client](../checks/handoff-client.mjs)

## Build and verify a copy

1. Start a private instance with `antigem-mock ui --services --service-storage seeded`. Select **Persistent shop**, review and activate the design. Explicit seeded mode starts from a new copy at every activation.
2. Generate and select a [reference](service-reference.md). Open **Developer handoff**, select an operation and enter an optional implementation note. Use **Prepare handoff**, inspect the digest list and select **Use handoff**.
3. Download the application contract, TypeScript types, sample client, portable requests, contract checks, implementation guide, change impact, notes and file digests. Keep the simulator map in the test harness. It contains local service mounts and revisions. It never supplies credentials.
4. Check each file against manifest.json. The bundle ID is the SHA-256 of the exact manifest bytes. Reuse the same active design, reference generation, revision, notes and base to reproduce the same ID. A comparison against a new base changes the impact report.
5. Review any changed operation, related collections, workflow, event and timing changes. Test an application transport separately before rollout. The simulated success and denial describe one fixture. No production deployment, security review or load guarantee follows.

## Use the contract

The generator is `antigem.handoff/v1.0`. A public operation uses a service-relative path and stable identifier. Supply the transport yourself. Keep routing, authentication, TLS and service identities under application control. The sample client never selects a destination. Pass a function accepting method, service, path, query pairs, header pairs, media and body. Have it return a status and parsed body.

```js
import {invoke} from "./client.mjs"
import {verifyOperation} from "./contract.mjs"

const id = "shop.data.orders.create"
const request = {items: [{id: "p1", quantity: 1}, {id: "p3", quantity: 1}], coupon: "SAVE20"}
const success = await invoke(collection, id, send, {body: request})
const invalid = await invoke(collection, id, send, {body: {items: []}})
verifyOperation(bundle, id, {
  source: verifiedSource, request, success, failures: [invalid.status], defaults: {}
})
```

Read collection from requests.json and bundle from contract.json. Supply verifiedSource from the independently selected revision. For the unchanged shop expect status 201, a total of 1,120 cents and a separate 422. The [test runner](../checks/service_handoff.py) checks the generated client and contract checker against reviewed source bytes before running either. It compiles an independent TypeScript consumer with TypeScript 7.1.2. Run `python3 -B checks/service_handoff.py target/release/antigem-mock` after [offline preparation](replay.md) and an offline locked full build.

| Artifact | Interpretation |
| --- | --- |
| contract.json | Source digest, service-relative operations with test IDs, dependencies, visible types, status codes, error probes, defaults, side effects, timing and omissions. Check observed defaults explicitly, including optional query defaults. |
| operations.ts | Input, parameter, output and status types. Unknown fields keep the unknown type. Runtime bounds and cross-field rules require validation. |
| implementation.md | Mermaid data relationships, workflow control edges, request states and sequence, per-operation invariant notes, failure cases, timing and a checklist. Use a trusted local reader and treat annotations as data. |
| requests.json, client.mjs | Portable `antigem.requests/v1` with example payloads, named services and relative paths. Supply path values and required query or header pairs. Review example values before use. |
| contract.mjs | Pure checks over observed data. verifyOperation checks revision, declared success, basic shape, required fields, bounds, a failure observation and defaults. verifyAll requires every operation. Capture actual responses independently. Pattern semantics, live identity, authorization policy, streaming, concurrent behavior and every workflow branch still require dedicated tests. |
| impact.json | Added, removed or changed operations, changed keys, default changes and retest IDs. Shared collection dependencies expand the test set. Event or timing changes request a full repeat. Treat compatibility as a review decision. |
| notes.json, simulator.json, manifest.json | Notes keyed by operation ID, local test mapping in its own file and exact file hashes. Keep retired notes for manual reconciliation. No database, grants or credentials are exported. |

## Resume or restore

The owner CLI uses `antigem-mock api READY POST /control/v1/services -`. The management MCP service_ prefix exposes the same commands with projects enabled. Use **read** for handoff_status and **export** for generation, selection, restore and artifact reads.

| Action | Required inputs and behavior |
| --- | --- |
| handoff_status | Inspect project, revision, current, previous and staged metadata. Check stale after a reference switch. |
| handoff_prepare | Pass expected revision, reference ID and current bundle ID as base when present. Optional notes patch by operation ID. Empty text removes a note. Repeating the same preparation after a lost response returns the same staged ID. |
| handoff_commit, handoff_cancel | Pass expected and staged id. Committing verifies the source, reference and base. A repeated commit returns the same selection. Cancelling a staged candidate preserves the selected files. |
| handoff_restore | Pass expected and previous id. Restoring a stale bundle allows inspection. Regenerate before treating it as current. |
| handoff_read | Pass selected id, format and optional UTF-8 byte offset. Follow next until null. Allowed formats are guide, bundle, collection, types, tests, client, notes, impact, mapping and manifest. Verify the assembled bytes. |

A partial upload has no effect. Check status before resuming. A changed revision or base returns 409. Rebuild from the latest verified reference. Annotations survive regeneration in this process and can be reapplied from the saved notes file. The desk retains at most two selected versions and one candidate. Save private copies before shutdown. Limits are 512 bytes per note, 128 notes, 16 KiB of serialized notes, 512 KiB per file and 2 MiB of generated files before the manifest.
