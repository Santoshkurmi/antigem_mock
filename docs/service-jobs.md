# Schedule work and receive webhooks

[Scheduled shop](../examples/service-jobs.json) · [HTTP flows](service-flows.md) · [Target grants](client-targets.md) · [Independent receiver](../checks/service_jobs.py) · [Studio exercise](../studio/jobs.mjs)

## Try a retry

Start `antigem-mock ui --services` in a trusted local environment. In API Studio choose **Scheduled shop**, **Use template**, **Review changes** and **Activate**. Open **Scheduler**.

1. Pause the shared simulation clock. Leave the initial delay at 1,000 ms and duration at 500 ms. Set Attempts and Fail first to 1. Schedule invoice1.
2. Advance 1,000 ms twice. The job starts, then enters dead letter after its first unsuccessful attempt. Select it and inspect the timeline.
3. Choose **Retry job**. Advance another 1,000 ms. The synthetic effect count should be one. Choose **Compensate** and confirm. The synthetic count returns to zero.
4. Select **Replay locally**. Review the recorded progress. Replay never dispatches a webhook. Resume the simulation clock before running a timed HTTP workflow.

Job IDs are unique within a service, tenant and run. Use dependencies to wait for prior jobs. The clock applies to every simulated service, while credential and target-grant expiry still use their independent host limits. The existing manual records in [Database Studio](database-studio.md) continue to use their original transition commands.

## Scheduled shop behavior

The HTTP service carries an antigem.jobs/v1 scheduler policy. It declares a synthetic tenant, a different callback account, named events with local schemas, timer defaults and an inbound schema map. The template uses default for application traffic and callback for webhook input. Each service requires a database. This first profile uses account-scoped synthetic keys, without an application identity policy.

- An accepted order emits order_created. The same SQLite commit records its synthetic invoice work and one pending delivery per matching subscription. Repeating the same checkout receipt does not create another task.
- POST a synthetic PNG or JPEG up to 65,536 bytes to `/services/v1/shop/_jobs/attach/products/p1/photo` with the matching image Content-Type and a service key. The simulator validates the file and row, stores the attachment and returns 202 with the job ID. The same bytes and name return that ID with duplicate true. Changed content conflicts. A failed validation exposes no file or job. A reviewed attachment in Database Studio uses the same upload_attached trigger.
- A triggered thumbnail or invoice job simulates progress and a counted completion. It does not perform image conversion, charge a payment method or start an executable.
- Use `GET /services/v1/shop/_jobs/JOB_ID` to poll, or append `/events` for a server-sent progress stream. Use the X-Mock-Run header to select the run. Reconnect with `?after=CURSOR` from the last complete packet. A gap means some history has been evicted. Read the current job again. A live tail lasts at most 12 seconds and ends on a terminal state, grant expiry or a revision change.

## Inbound callback

Issue a separate temporary service-only test key labeled callback. POST application/json to `/services/v1/shop/_callbacks/payment` using that key. The application key labeled default cannot call this endpoint. The caller is authenticated as a local synthetic sender. No public provider signature format is implied.

```json
{"id":"payment1","sequence":1,"data":{"order":"o1","status":"paid"}}
```

Validate data against the declared payment schema before storing it. Each topic starts at sequence 1. A later sequence can wait in a 16-entry reorder window. When a gap closes, the receiver applies the contiguous records in order. An identical ID and payload receives an acknowledgment with duplicate true. Changed data under the same ID or another ID at an occupied sequence returns 409. The durable inbox retains at most 128 delivery identities per topic. Full history refuses more input. Use a fresh run for a new test series.

## Outbound callback

Use an explicitly granted [fixture profile](client-targets.md#local-exercise) with one loopback path, method POST and effect write. Choose a short-lived, owned synthetic receiver. Development and public internet targets are ineligible. In this example use target ID sink and path /receive. The receiver must recognize the Idempotency-Key and validate incoming data. Never place a destination or credential in a service project.

1. In API Client → Targets request and approve a write grant. Keep its numeric ID. A grant by itself sends nothing.
2. In Scheduler, subscribe billing to order_created with target ID sink. Submit an order using the active run. The outbox entry is tied to the committed event, project, dataset generation and subscription.
3. Select the ready callback, enter the target grant ID, choose **Review delivery** and inspect the exact address and masked body. Choose **Send callback** once. A stale queue version, revoked grant, changed request or reused review fails.
4. The receiver sees id, event, source event ID and data. For success return a 2xx JSON response with ack equal to the delivery ID. A 409, 429 or 503 with not_accepted equal to that same ID is an explicit negative receipt. It can enter retry wait. Each subsequent send requires another review. The simulator never retries the transport on its own.
5. A lost or mismatched reply, an acknowledgment after expiry, or cancellation after send creates an uncertain outcome. Inspect the receiver by delivery ID. In **Reconcile job** select verified acknowledgment, verified no effect or abandon. Only verified absence permits a new manual attempt. Use **Replay locally** to inspect a fixture without sending it.

## CLI and MCP

Use the owner endpoint `POST /control/v1/service-jobs`. [Management operator](api-studio.md#let-an-assistant-design-the-service) tool names start with service_ followed by the action. Use projects for status and write for changes. An owner holding a ready file can query the default scope as follows.

```sh
antigem-mock api ready.json POST /control/v1/service-jobs '{"action":"job_status","scope":{"service":"shop","tenant":"default","run":"main"}}'
```

| Action | Fields and authority |
| --- | --- |
| job_status | Read scope. Supply scope with service, tenant and run. Returns the queue version, simulation clock, deadlines, incoming cursor positions, attempts, subscriptions and recent progress. |
| job_command | State scope. Supply scope, expected service revision, version from job_status and task. Refresh on conflict. |
| job_replay | Export scope. Supply scope and id. Read the synthetic payload and history. Always returns sent false. |
| job_delivery | State scope. Supply scope, expected, version, id and target grant. Omit reviewed for the preview. Repeat with reviewed equal to the review value to send. |
| job_clock | State scope. Supply change with a unique id, expected clock revision, op pause, resume or advance and ms for advance. This changes the shared service clock. |

Example task for job_command follows. Omit depends for an independent task.

```json
{
  "op":"enqueue","id":"remind","kind":"reminder","depends":["invoice1"],
  "timing":{"delay_ms":1000,"duration_ms":200,"deadline_ms":60000,
            "attempts":3,"backoff_ms":250,"fail_first":1,"every_ms":5000,"repetitions":3}
}
```

Other task operations are subscribe with id, target, event and ttl_ms, unsubscribe by subscription ID, retry, cancel, compensate, prune and reconcile by job ID, and tick, drain or resume for the scope. A reconcile operation also takes outcome acknowledged, not_delivered or abandon. A prune requires a resolved terminal job with no dependents. The policy can change after draining affected scopes. Existing approvals never transfer to a different process.

## Recovery and limits

| Job category | Timing and delivery guarantee |
| --- | --- |
| One-time local work | Scheduled on the application clock. A task runs only after its dependencies complete. A failed prerequisite or missed deadline enters dead letter. Local progress and the synthetic effect share one commit. |
| Recurring work | Fixed schedule from creation. Missed intervals coalesce into the most recent eligible occurrence. The skipped counter reports omitted occurrences. The absolute deadline still wins on restart. |
| Retry | At most six attempts per automatic cycle. The initial pause doubles after each explicit failure. An exhausted cycle stops for manual review. The synthetic fail_first setting counts attempts across cycles. |
| Webhook delivery | The outbox reservation is durable before a socket opens. A separate fixture grant and review are required for each send. A process loss after reservation becomes quarantine on restart. A delivery can reach a receiver even if no acknowledgment arrives. |
| Compensation | Reverses a completed synthetic job's counted effect. It does not reverse stock, an external write or a third-party transaction. Reconcile external outcomes independently. |
| Drain and restore | Drain cancels unfinished local work, withdraws subscriptions and quarantines in-flight deliveries. Restored copies and forks of scheduled work start drained with pending jobs quarantined. They cannot repeat effects automatically. |

Each queue allows 96 jobs, 16 subscriptions, 16 callback topics and 256 progress records. The event schema and queue capacity are checked in the same transaction as the application change. A full queue can reject a new application write. Prune eligible finished jobs or choose a new test run. Limit a task to 16 dependencies and 24 occurrences, with a 10 ms minimum recurring interval and a seven-day maximum deadline. The background sweep visits up to eight datasets per second and 64 transitions per dataset. An explicit status read or tick advances that scope immediately. The clock's persisted application time never goes backward.

The scheduler state is private and travels in a private backup. Keep the prior database copy when testing a downgrade. Binaries that predate these records cannot read a dataset containing the new scheduler field. Share the checked policy and synthetic seeds through [portable files](service-files.md).
