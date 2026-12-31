# Simulate a WebSocket service

[Room example](../examples/service-sockets.json) · [Socket.IO namespaces](service-socketio.md) · [Raw peer](../checks/service_sockets.py) · [Browser client](../studio/sockets.mjs) · [AI realtime](realtime.md)

Use a build with the realtime feature. The distribution feature includes it. Start [API Studio](api-studio.md), select **WebSocket rooms** and choose **Use template**. Review and activate the project. Open **Sockets** for the actual local URL. With the example, the path is `/services/v1/updates/events` and the subprotocol is `shop-v1`. A build without realtime refuses the socket profile and keeps HTTP available.

## Connect and send

Use the data port, host 127.0.0.1 and an unexpired service-only test key labeled default. Supply Authorization with the bearer test key and the selected subprotocol on the upgrade. Browser clients have a separate credential location. Use only synthetic data and a disposable loopback client.

For example, in a Python test with an isolated `websockets` installation, call this function with the service WebSocket URL and the private temporary test key.

```python
import json
from websockets.sync.client import connect

def one_order(url, test_key):
    with connect(url, subprotocols=["shop-v1"], compression=None, proxy=None,
                 additional_headers={"Authorization": "Bearer " + test_key}) as socket:
        hello = json.loads(socket.recv(timeout=5))
        socket.send(json.dumps({"op":"subscribe", "room":"orders"}))
        assert json.loads(socket.recv(timeout=5))["type"] == "subscribed"
        socket.send(json.dumps({"op":"publish", "id":"first", "room":"orders",
                                "event":"status", "data":{"state":"ready"}}))
        receipt = json.loads(socket.recv(timeout=5))
        event = json.loads(socket.recv(timeout=5))
        assert event["id"] == receipt["delivery"]["id"]
        socket.send(json.dumps({"op":"ack", "sequence":event["sequence"]}))
        assert json.loads(socket.recv(timeout=5))["type"] == "acknowledged"
        return hello["session"], event["sequence"]
```

Browser clients must use the local data origin. The [Chromium exercise](../studio/sockets.mjs) opens the data server's health page in an isolated context, then uses `new WebSocket(url, ["shop-v1", testKey])`. Only the application protocol is selected in the response. Never place keys in query strings, logs or a shared script. No remote origin grant, TLS, extension negotiation, proxy or upstream connection is part of this profile.

## Match messages

A socket service has a stable ID, kind socket and config. The path, protocol, labeled auth grant and allowed rooms determine admission. Use fixed text pairs for exact requests like hello and welcome. Enable binary for byte-preserving echo. The JSON format supports subscribe, unsubscribe, publish and ack. Each session has a separate room list, sequence, acknowledgment cursor, turn counter and recent command IDs.

For a publish rule, specify an incoming event and output event. Optional schema checks validate the data. An optional when condition uses the existing [guard language](matching.md) with `vars.message`, turn and time_ms. Omit data to forward the validated value or supply a literal response. Target sender, room or broadcast explicitly. Room publication requires membership. Broadcast is service-wide. An identical command ID and identical message bytes within the last 64 accepted commands produce a duplicate acknowledgment without another fan-out. Changed bytes conflict.

## Delivery and reconnect

| Capability | Contract |
| --- | --- |
| Handshake | HTTP/1.1 WebSocket version 13, one Upgrade connection header, masked client frames, one configured subprotocol, no request body or query |
| Text and JSON | Exact text replies or the scoped JSON envelope. Malformed JSON and invalid messages return local error events. |
| Binary | Bounded fragmented input reassembled by the WebSocket implementation. Echo up to 8 KiB when enabled. No file or media interpretation. |
| Application events | One event ID shared across recipients, with a separate increasing sequence per recipient. Acknowledgments are cumulative. Duplicate injection repeats the same sequence and ID. |
| Scheduling | Delay up to 60,000 virtual ms. Different due times permit reordering. Set drop, duplicate, hold or close_after deliberately. A dropped event never enters the replay window. |
| Flow control | Independently choose the unacknowledged window, replay length and pending capacity from 1–32. A full recipient rejects the whole fan-out before enqueue. Send timeout is 1.2 real seconds. |
| Expiry | 100–3,600,000 virtual ms. Heartbeat period 100–60,000 ms. Host grant expiry and a one-hour wall bound remain separate. |
| Limits | 32 retained sessions, 32 allowed rooms, 32 rules, 16 KiB per message or frame, 8 KiB per event data value, 128 recent timeline entries. |

A broken connection remains resumable until expiry unless explicitly closed or drained. Wait for the disconnected state. Send X-Mock-Resume with the original session ID and X-Mock-Cursor with the last sequence processed, using the same service, key and subprotocol. A same-origin browser may supply a third protocol string of the form `resume.SESSION_ID.NUMBER`. A resumed greeting precedes unacknowledged retained events. A cursor before the acknowledged offset, ahead of the sender or outside retained history fails with 409. Open a fresh session and refresh application state explicitly in that case. A replay can repeat a previously seen event. Deduplicate by event ID in the client.

## Operate a live service

Open **Sockets** to choose a session, room or service broadcast. Enter a named event with synthetic JSON or text. A held event stays queued. Edit the message field and select **Replace and send** or discard it. Revoke a room to purge its pending messages and prevent rejoining in that session. Protocol ping, pong and lifecycle entries have a control direction in the timeline. The timeline retains metadata and sizes. It does not retain message bodies.

The CLI owner path is `POST /control/v1/services`. Use action socket_status to inspect sessions. For socket_control supply expected service revision and request. A scheduled send might look like the following.

```json
{
  "action":"socket_control",
  "expected":1,
  "request":{"op":"send","service":"updates","room":"orders",
    "event":"status","data":{"state":"paid"},"delivery":{"delay_ms":25,"hold":true}}
}
```

Other operations include release and cancel by session and event ID, revoke by session and room, close by session and code, and drain by service. Use the [MCP operator](api-studio.md#let-an-assistant-design-the-service) with read for service_socket_status and answer for service_socket_control. Direct project tools require the corresponding launcher options. Stop the socket service or restore a prior service revision to close active sockets. The [provider-specific peers](realtime.md) remain available on ordinary AI servers.
