# Follow a checkout while other services are running

[Connected shop](../examples/service-mixed.json) · [Order journeys](service-journeys.md) · [Mixed client](../checks/service_mixed.py) · [Studio walkthrough](../studio/mixed.mjs)

## Trace one purchase

1. Start `antigem-mock ui --services` on the full Linux build. In API Studio choose **Connected shop**, **Use template**, **Review changes** and **Activate**. Additional device and TLS listeners stay closed until requested.
2. In **Journeys** keep buyer1 and ada. Select **Create journey** and **Run journey**. Look for order o1, 1,120 cents and an acknowledged event. Expand the changes. Both p1 and p3 should now have no stock. The status model uses the committed order, without a provider account.
3. In **API Client** select **GraphQL**, **Purchase receipt**, then **Run operation**. The receipt shows o1 and totalCents 1120. Change the actor to bea. The operation must fail and clear the old result.
4. To compare with another client, use the same service key and send X-Mock-Run and X-Mock-Actor with the journey values. Read `GET /services/v1/shop/api/orders/o1` or send this JSON to `POST /services/v1/receipt/graphql`.

```json
{"query":"query Receipt($key:ID!){order(id:$key){id totalCents}}","variables":{"key":"o1"}}
```

The owner can also send the following body through `antigem-mock api READY POST /control/v1/service-graphql -` using the private ready file. Substitute the reviewed revision, key ID, run and actor. These examples contain no bearer token.

```json
{"action":"graphql_run","service":"receipt","expected":1,"key_id":1,"run":"buyer1","actor":"ada","request":{"query":"{order(id:\"o1\"){id totalCents}}"}}
```

For the independent MCP client use protocol 2025-11-25 and client 2.6.0. A named operator with read and state scopes can load the mixed template, start and execute a journey and compare its event ID and amount. The host retains the authority to use a service key for a raw operation. See the [scoped interaction](../checks/mcp-client/services.mjs). Revoke the grant after use.

## Pinned integration matrix

The fixture uses antigem.services/v1, routes/v2, service-flow/v1, journey/v1, a version 1 shop dataset and v1 configs for each named optional protocol. Use a fresh project slot. On the first activation the project revision is 1. The ordinary service key is scoped to the default tenant. The journey binds that key, tenant, actor, run, order and correlation. Changing the design requires a new review. These are synthetic test permissions only. [Client pins](../checks/protocol-requirements.txt) apply to the independent wire checks.

| Interface | Supported combination and independent reader | Limit, observation and withdrawal |
| --- | --- | --- |
| [HTTP shop](service-data.md) and [media](service-uploads.md) | Both mounts coexist. Python HTTP checks checkout and media separately. | Versioned rows, receipt and counts per run. Media uses bounded parts and private handles. Purge only the affected upload scope. |
| [WebSocket](service-sockets.md), model and workflow | The Python RFC 6455 peer observes the same event as the HTTP chat client. | Four recipients per event. Delay an acknowledgment while a second run completes. Reconcile from the receipt after a disconnect. |
| [GraphQL](service-graphql.md) | graphql-core 3.2.6 reads the two fields from the REST result independently. | The receipt profile requires an active journey and a matching ID. Pause or revoke denies reads. No mutations, subscription or introspection through this link. |
| [Socket.IO](service-socketio.md) | Engine.IO 4 and Socket.IO 5, client 4.8.4. The events profile is separate from the order room. | Per-namespace limits and acknowledgment inventory. Disconnect or drain that service. |
| [TCP and UDP](service-peers.md) | Meter and beacon exist in the same design. Independent Python sockets test their frames separately. | Extra loopback ports require an explicit start. Observe counters and stop the affected peer to discard permissions. |
| [MQTT](service-mqtt.md) | Paho 2.1.0, MQTT 3.1.1, QoS 0 and 1. Rain and sun deliveries span checkout and two other listener stops. | Tenant topics and bounded sessions. Inspect pending counts, stop the broker and discard tickets. Restore only an explicitly saved compatible snapshot. |
| [gRPC](service-grpc.md) | Station v1, grpclib 0.4.9 and protobuf 6.33.6. The native comparison runs beside the broker and TLS fixture. | Fixed descriptor, bounded streams. Observe active and cancelled calls. Stop while a buyer awaits acknowledgment. |
| [Documents](service-documents.md) | Zeep 4.3.1 and Python format readers check the paper profile separately. | Local bytes and allowlisted operations. Compare document diagnostics, remove the profile if invalid. |
| [HTTPS](service-compat.md) | TLS 1.3, HTTP/1.1 and h2 4.3.0. The native HTTP/2 request still completes after stopping the station. | One ephemeral identity and scoped tickets. Review negotiated protocol and close the listener. Discard the client trust context. |
| Absent adapters | Server-only builds reject the combined design. [Inventory](../examples/services.json) works without the optional protocols. | Minimal builds expose no project server. Never silently omit a service. |

## Failure and recovery

Use distinct run IDs for separate buyers. To cancel before checkout, pause on creation, revoke the run and verify zero orders. To reset only one dataset, revoke its run first. A live run blocks reset or a fork into its slot. Replaying a completed purchase with the original request and key returns its receipt. Reusing that key with changed input fails. A failed publication after commit leaves the same event pending. Reopen the saved project, explicitly recover the original inputs, check the paused receipt and resume publication. Never infer delivery from the order count.

The [cumulative checks](../checks/offline.sh) include S01–S03 forms, restart, cursors and validation, S04–S05 upload cancellation and identity, S06–S09 transaction races, replay, disconnects and operator loss, S10–S11 isolated actions and a deliberately wrong total. [S14 recovery](../checks/service_recovery.py) includes earlier schema copies and a [separate full-volume check](../checks/service_full_disk.py). A design rollback does not reverse stored purchases. Take a private backup before schema changes. Open a compatible earlier copy separately. Drain the failing combination, activate the inventory fixture and confirm the original endpoint is absent. Reinstate only reviewed profiles. No active grant, listener, session or client trust is portable.
