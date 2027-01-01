# Test a device over TCP or UDP

[Device project](../examples/service-peers.json) · [Independent socket tests](../checks/service_peers.py) · [Studio walkthrough](../studio/peers.mjs) · [Service setup](services.md)

## Read a temperature

Start `antigem-mock ui --services` with a realtime build. In **API Studio**, choose **Local devices**, then **Use template**, **Review changes** and **Activate**. Select **Open device client**. Choose **meter** and **Start listener**. Studio shows a private loopback port. Activation alone opens no device sockets.

Choose **Play and check**. The three bytes `00 2a 43` mean 42 and the letter C. Change the expected reading to 43 to see a failed check. Switch to **beacon**, start its UDP listener and choose **Generate pair**. The second datagram contains one extra byte. Stop both listeners after testing.

## Choose framing and fields

The editable service kind is `peer`, with an `antigem.peer/v1` configuration. TCP is a stream. A single read can end midway through a message or contain several messages. UDP keeps each datagram separate.

| Transport | Framing | Wire format |
| --- | --- | --- |
| TCP | `prefix` | Unsigned 16-bit payload length in the configured byte order, then the payload. Zero is valid for a layout with no required fields. |
| TCP | `fixed` | Exactly `size` bytes per message, from 1 through 1,024. |
| TCP | `delimiter` | A single `delimiter` byte from 0 through 255 terminates each frame. The payload excludes it. There is no escape convention. |
| UDP | `datagram` | Each admitted datagram carries one payload. An empty payload is valid when the field layout allows it. |

Define up to 16 named fields. Each specifies a zero-based byte offset, size and kind. The kinds are `u16`, `u32`, `utf8` and `hex`. Integer fields are 2 or 4 bytes. Text and binary slices span 1–128 bytes. Choose `little` or `big` endian for lengths, integers and counters. Missing required bytes and invalid UTF-8 fail validation.

Replies can echo a payload, uppercase ASCII, return a literal from `reply_hex` or count valid inputs with a four-byte `sequence` starting at 1 for each peer. Use fields that also describe the expected response when checking replies in Studio. Counters use datagrams, length framing or fixed frames of four bytes. Use only synthetic values.

For UDP, set `lose_every` to drop every Nth valid response per sender. Zero disables loss. With `reverse_pairs`, the first surviving reply waits for a second from that sender. The pair leaves in reverse order. An unmatched reply expires with the sender. A missing reply can time out playback.

## Use the CLI or an independent client

With an active project and a private ready file, call the owner endpoint. Substitute the current revision and a live service key ID. The commands below assume a newly activated project at revision 1.

```sh
antigem-mock api ready.json POST /control/v1/service-peers '{"action":"peer_start","service":"meter","expected":1,"key_id":1}'
antigem-mock api ready.json POST /control/v1/service-peers '{"action":"peer_client","service":"meter","expected":1,"packets":[{"at_ms":0,"hex":"002a43","expect_fields":{"reading":42,"unit":"C"}}]}'
antigem-mock api ready.json POST /control/v1/service-peers '{"action":"peer_status"}'
antigem-mock api ready.json POST /control/v1/service-peers '{"action":"peer_stop","service":"meter","expected":1}'
```

The built-in client targets only the selected running service. A playback contains 1–16 packets with nondecreasing `at_ms` offsets between 0 and 3,000. Supply one of `text`, `hex` or `generate`. The generator counts from byte 0 and wraps after 255. Compare replies in arrival order using `expect_hex` and `expect_fields`. The client sends the scheduled batch, then reads replies. The timestamps are send and read times measured from playback start. Each read waits at most the smaller of the idle timeout and one second. The whole operation has a six-second limit.

For an independent device fixture, first bind its socket to `127.0.0.1` and port zero, then read the assigned source port. On the owner control endpoint request `peer_permit` with `service`, `expected` and that `source_port`. Studio offers the same action under **Connect another local client**. Use its ticket within 10 seconds. Keep it private.

- For TCP, connect to the returned port and send the 48 ASCII ticket bytes once, followed by framed input.
- For UDP, prepend those same 48 bytes to each datagram sent from that socket. The device receives plain reply bytes. A second source needs its own ticket.

The [operator](services.md) with project tools exposes `service_peer_status`. Write access adds `service_peer_start`, `service_peer_stop` and `service_peer_client`. Only the owner can issue a raw `service_peer_permit`. A named delegate needs read access for status and state access for lifecycle or playback. A data credential cannot issue management commands.

## Limits and recovery

Each service binds only to IPv4 loopback on an OS-selected port. Capacity is 1–16 peers. Reservations consume capacity. TCP also limits pending handshakes. Payloads have a 1,024-byte limit. A response has at most eight extra payload bytes and uses the original sender. A peer can process 1,024 messages. TCP writes finish one at a time. Each UDP sender can retain one reply. The 64 newest metadata events per listener show source ports, sizes, elapsed milliseconds and outcomes without packet contents or tickets.

An idle timeout of 100–30,000 ms ends an inactive session. A TCP half-close finishes complete frames and rejects any truncated suffix. Revoke the service key or stop the listener to end sessions. Project replacement, drain, migration and restore discard live listeners. Restart explicitly and issue new tickets for the new ports. Status reconciles an interrupted start or stop. Packet counters and pending UDP responses are temporary. Replaying a batch is a new exchange.
