# Follow an order across services

[Example project](../examples/service-journey.json) · [HTTP workflow](service-flows.md) · [Socket rooms](service-sockets.md) · [Independent protocol checks](../checks/service_journeys.py) · [Browser checks](../studio/journeys.mjs)

The order journey links an HTTP shop, a scoped WebSocket room and a local status model. It uses the same service data listener as an external test client. The model formats a status from a confirmed database read. It never calls an inference provider or spends API credits. Use a realtime-enabled build and synthetic test data.

## Reproduce a missing notification

1. Run `antigem-mock ui --services`. In **API Studio**, choose **Order journey**, **Use template**, **Review changes** and **Activate**.
2. Open **Journeys**. Leave buyer1 and ada, select **Drop notification** and choose **Create journey**. Review the run and correlation ID. No purchase has been submitted yet.
3. Select **Run journey**. The order commits for 1,120 cents. The local model answers from the saved order. Publish remains outstanding. Expand **Committed changes** to see product and order versions.
4. Enter fixed as the fork ID, choose **No fault** and press **Fork journey**. The new run uses its own seeded state. Run it and compare with buyer1. The acknowledgment differs. Forking copies the original inputs and selected fault policy. It never shares a receipt or mutates the original dataset.
5. Select buyer1 and choose **Clear fault and reconcile**, then **Run journey**. The client completes delivery using the existing event ID. It does not purchase again. Compare with fixed. The outcomes should now agree even though the run IDs differ.

For a human decision choose **Hold for manual review**. After commit, select packed, confirmed or delayed and choose **Release status**. Run the remaining steps. Disable one adapter to see which effect stays outstanding. The controls affect linked runs. Other service routes continue to work.

## Independent clients

A service key with the authorized account label opens the shop, the application chat endpoint and the order room. For the optional provider path, the owner must separately issue an OpenAI key limited to the generate scope, the same account and the one model order-local. Bind its numeric ID as chat_key_id. Only host-local test credentials are used. The default runner uses the application chat path.

Start the run with a reviewed order. In this first protocol version a run belongs to exactly one buyer. For example, send the following through the owner endpoint at revision 1.

```json
{
  "action":"journey_begin","expected":1,
  "request":{
    "project":"order-journey","run":"sample1","tenant":"default","actor":"ada","key_id":1,
    "order":{"items":[{"id":"p1","quantity":1},{"id":"p3","quantity":1}],"coupon":"SAVE20"}
  }
}
```

Use X-Mock-Run equal to sample1 and X-Mock-Actor equal to ada for each data operation. The server returns a correlation ID. Keep the actual test key in a private client. The actor and run are test selectors. The host credential provides the access boundary.

| Step | Input | Expected observation |
| --- | --- | --- |
| Subscribe | Open /services/v1/updates/events with subprotocol shop-v1, service grant, run and actor. Send `{"op":"subscribe","room":"orders"}`. | A subscription response precedes order submission. |
| Buy | POST the declared order JSON to /services/v1/shop/api/orders. Use the returned correlation for both Idempotency-Key and X-Fixture-Correlation. | HTTP 201, the order ID and total, plus X-Service-Event and X-Service-Correlation. |
| Observe | Read order_created and acknowledge its per-session sequence with an ack operation. | The event ID equals the HTTP header. Match the order ID, correlation and total. |
| Ask | POST `{"model":"order-local","messages":[{"role":"user","content":"status"}]}` to /services/v1/assistant/chat/completions with the correlation in X-Fixture-Correlation. | The assistant response and journey object carry the same order, event and total. |
| Provider-shaped test | Use /openai/v1/chat/completions with the separately bound provider grant, the same headers and the same status body. | The same scoped result. A different grant or actor is refused. |

This model has a narrow deterministic contract. It accepts one status request and no streaming, arbitrary instructions or tool calls. Other models retain normal scenario behavior. A disconnected room member can resume using the original key, actor, run and last processed sequence within the [retention window](service-sockets.md#delivery-and-reconnect).

## Causality and recovery

The active project may contain one antigem.journey/v1 link. It names an HTTP collection, the typed event produced by its create handler, a socket room and an AI service within that same project. The initial profile supports a tenant-visible order table with public id and total_cents. It rejects hidden fields, identity-policy impersonation, unknown services, cyclic links and unbounded fan-out. The room profile has no client publication rules. Only subscribers with the matching service grant, actor and run receive the notification. Each additional buyer starts a separate run.

The checkout commits record changes, its event group and its retry receipt in one SQLite transaction. Notification and chat are separate effects after commit. The event must match the declared schema and the saved order. A missing or inconsistent event remains a reported failure. A status query uses a read-only nested data lookup. It cannot trigger a second write. No outbound effect is inferred from a successful commit.

Events have stable IDs, per-session sequences and an acknowledgment for each selected recipient. Delivery is bounded by the configured fan-out of one to eight and the socket capacity. A full recipient set blocks the whole new publication. An unacknowledged event can be delivered again. Deduplicate using the event ID. Reconcile only after checking outstanding work. A previously received event is never proof of a new purchase.

Pause blocks new stages and prevents a waiting checkout from committing. Resume before retrying that stage. Revocation invalidates the run and closes its linked sockets. Replacing or draining a project removes the live journey desk. Its saved order data stays in the selected storage profile. To recover after restart, reopen the same project, reissue any required test grants and submit the identical begin input with recover true at the current revision. The simulator needs both the matching, unexpired order receipt and the retained event group. Recovery starts paused and never silently repeats checkout. Manual status, prior approvals, open connections, timelines and acknowledgments are session-local. Verify the event ID before resuming and deduplicate any replay.

Retain at most 32 journeys in a live project and 64 timeline rows per run. The built-in exercise has a six-second wall deadline. The service clock controls workflow waits independently. Use independent clients and manual clock controls for long timing tests. An exercise disconnect may leave an uncertain result. Inspect the timeline and receipt before deciding to continue.

## Operator and CLI

Use `POST /control/v1/service-journeys` through the owner CLI or the corresponding service_ prefixed tools with the [management operator](api-studio.md#let-an-assistant-design-the-service). Enable projects for discovery and write authority for state changes. Named operators require read for status and comparison, and state for changes. Supply the active revision in expected for every mutation.

| Action | Input |
| --- | --- |
| journey_begin | request with project, run, tenant, actor and order. Optional key_id, chat_key_id, paused and fault. Set recover on the outer command only for explicit receipt recovery. |
| journey_status | Omit run for project status or supply run for the causal timeline, committed state changes, answer and pending effects. |
| journey_execute | run. Exercise the local HTTP, socket and chat endpoints. The runner checks the event and releases its temporary connection. |
| journey_fork | run and unused target. Omit fault to repeat the original policy. Set an empty fault string for a corrected replay. Optionally start paused. |
| journey_compare | first and second run IDs. Compare inputs and normalized effects separately. Identical failures do not constitute success. |
| journey_control | request containing op and run for pause, resume, reconcile, revoke or release. Supply status for release. For adapter, supply adapter http, socket or chat and enabled boolean. |

Supported injected faults are http for an early purchase refusal, socket for a missed delivery, chat for a failed answer, and hold for manual release. Use the [independent checks](../checks/service_journeys.py) for exact two-buyer, disconnect, missing event, retry and restart sequences.
