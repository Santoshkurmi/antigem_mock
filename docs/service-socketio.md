# Simulate Socket.IO events

[Room project](../examples/service-socketio.json) · [Independent client](../checks/io-client/peer.mjs) · [Raw packets](../checks/service_io.py) · [Browser](../studio/socketio.mjs) · [Standalone WebSocket guide](service-sockets.md)

## Try the local client

Use a build with the realtime feature. Start `antigem-mock ui --services` and select **Socket.IO rooms** in API Studio. Choose **Use template**. The service editor displays the public path, namespace roles, allowed rooms and event contracts. Add a reply event with a JSON value and an optional input schema. Choose **Review changes** and **Activate**, then **Open Socket.IO client**.

In **API Client → Socket.IO**, choose root, role buyer, event echo and a JSON object. Enter the same JSON in **Expected ACK**. **Emit and check** opens a new real loopback connection, sends that event, compares one acknowledgment and disconnects. Change the expected quantity to see a failure. Choose picture for a binary round trip. For inventory select staff and role agent. A wrong role fails namespace admission.

Keep an independent client connected for persistent rooms and server-driven tests. In **Send from server** specify the namespace, run, room and optional socket ID to exclude. **Publish event** uses the event data above. To check a reply from one connected engine, supply the expected value, select the engine and choose **Request ACK**. Inspect the pending acknowledgment outcome in Connected engines. A timeout or disconnect does not prove that a receiver applied an operation.

## Independent application

The tested pair is [Socket.IO client](https://socket.io/docs/v4/client-installation/) 4.8.4 with Engine.IO client 6.6.9 on Node 26.8.1. The data port speaks [Engine.IO revision 4](https://socket.io/docs/v4/engine-io-protocol/) and a bounded [Socket.IO protocol 5](https://socket.io/docs/v4/socket-io-protocol/) subset. The browser console uses the simulator’s Rust client. The external reader and its nine pinned packages are test-only.

In a separate local test application, supply the data origin and a service test key from private launch state. Only allow loopback destinations. This function returns a connected application socket after room admission.

```js
import { io } from "socket.io-client"

export async function connectBuyer(origin, testKey) {
  const target = new URL(origin)
  if (target.protocol !== "http:" || target.hostname !== "127.0.0.1") {
    throw new Error("Use the local simulator data origin")
  }
  const socket = io(target.origin, {
    path: "/services/v1/events/socket.io",
    extraHeaders: { Authorization: "Bearer " + testKey },
    auth: { role: "buyer" },
    reconnectionAttempts: 2
  })
  await new Promise((resolve, reject) => {
    socket.once("connect", resolve)
    socket.once("connect_error", reject)
  })
  const joined = await socket.timeout(2000).emitWithAck("subscribe", "north")
  if (!joined.ok) {
    socket.disconnect()
    throw new Error("Room refused")
  }
  return socket
}
```

Use the same manager’s `/staff` namespace with role agent for a second logical socket on one transport. For polling only, choose transports containing only polling. For a direct WebSocket connection choose websocket. The Node example supplies headers on both transports. A browser’s native WebSocket API restricts custom handshake headers, so this profile makes no direct browser-library authentication claim. Never put service keys in query strings.

## Delivery and recovery

| Operation | Behavior |
| --- | --- |
| Transport | GET the service path with EIO=4 and transport=polling. Carry sid on subsequent GETs and text/plain POSTs. Upgrading uses the same sid, 2probe, 3probe, a polling noop and 5. An aborted probe falls back to polling. |
| Namespaces | root maps to the default namespace. Other identifiers map to a single segment. Each connect verifies the required synthetic role. Bearer authentication is checked separately and bound to a service account, run, actor and revision. |
| Events | Supply one JSON application argument. Use join and leave with an allowed room name. Room publication requires prior membership. Broadcast covers a namespace in the same run and key scope. Set exclude_sender for peer-only delivery. |
| Client acknowledgments | Echo returns the submitted value. Reply returns the fixed JSON body. Room and broadcast report accepted recipients. A schema mismatch or unauthorized room returns an error when an acknowledgment was requested. |
| Binary | Echo up to four attachments, each at most 8 KiB. A binary placeholder must occur once per valid index. Polling uses base64 segments and WebSockets use binary frames. |
| Server acknowledgments | Send one JSON event with a numeric acknowledgment ID. Compare a single JSON reply against the expected value. Keep only the result and ID. Up to eight requests per engine can be outstanding. |
| Replay | A fresh namespace gets a ready event to establish the initial offset. The private pid and last received offset permit recovery of eligible rooms and later messages within recovery_ms. Unknown, expired or evicted offsets receive a recovery error. Start a fresh socket after that error. |
| Application deduplication | A deduplicated room or broadcast event requires a request ID in its JSON object. Keep the last 32 results per namespace socket. Retrying the same ID and payload returns the earlier acknowledgment. A changed payload conflicts. |

The default [Socket.IO delivery model](https://socket.io/docs/v4/delivery-guarantees/) allows losses on disconnect. [Connection state recovery](https://socket.io/docs/v4/connection-state-recovery) is bounded. This simulator keeps recovery in memory, including missed messages for disconnected members. A lost acknowledgment alone is never a reason to repeat a write blindly. In the example, submit deliberately holds its first acknowledgment. Release it explicitly or disconnect, reconnect and retry with the same application ID. A retained application result prevents duplicate publication.

## Link checkout to a room

Add the shop service from the [flow example](../examples/service-flow.json) to the same service array. In the Socket.IO editor, set **Committed workflow events** to the following array. Review and activate the combined project. Use the same test key and run for an HTTP purchase and a buyer subscribed to north.

```json
[{
  "service":"shop","event":"order_created","namespace":"root",
  "room":"north","output":"sold",
  "schema":{"type":"object","required":["order","total_cents"]}
}]
```

A successful commit emits the validated event. Aborted purchases and receipt replays emit nothing. The fan-out happens after commit and can fail independently. Check the workflow packet and the recipient. This profile requires an unprotected synthetic flow source. It grants no new account access.

## Management and withdrawal

Use `POST /control/v1/service-io` or [management MCP](api-studio.md#let-an-assistant-design-the-service) with `--projects` and the `service_` prefix. Mutation and client calls need `--write`. Each call other than io_status takes the expected service revision.

| Action | Inputs |
| --- | --- |
| io_status | Active engines, namespace sockets, rooms, pending packets, recoverable count, 64 ACK outcomes and 128 metadata-only packet entries. |
| io_client | A probe with service, namespace, role, event and data or base64. Optionally supply equals, run and key_id. Held acknowledgments require a separate persistent client. |
| io_send | Service, namespace, event, data and optional run, room, exclude socket ID. |
| io_ask | Service, sid, namespace, event, data and equals. Inspect the returned ID in io_status. |
| io_control | Service and op release or disconnect with sid. Drain or resume applies to the service. |

Limits include 32 active engines, eight namespaces per profile, 16 rooms per namespace, 32 event rules per namespace, 64 KiB polling payloads, 8 KiB text bodies, up to 64 queued packets under 128 KiB, four held acknowledgments per engine and 48 archived namespaces. Each recovery buffer holds at most 24 events within 32 KiB. Heartbeats, ping deadlines and recovery use real monotonic time. Packet history omits authentication and payload values.

No Engine.IO 3, JSONP, alternate parser, arbitrary namespace path, general multi-argument dispatch, cross-origin login, durable socket history or binary reply to a server-initiated acknowledgment is claimed. Drain to close both transports and discard recovery handles. Resume accepts fresh handshakes. Service replacement and restart clear sessions. Projects can retain standalone WebSocket services independently. A build without realtime rejects Socket.IO activation.
