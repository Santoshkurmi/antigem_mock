# Realtime session fixtures

[Local server](server.md) · [Raw duplex tests](../checks/duplex.py) · [WebSocket client](../checks/sdk.py) · [Browser peer fixture](../studio/rtc.mjs)

Build with `cargo build --locked --offline --release --features realtime` after preparing the [dependency cache](replay.md). Add studio for the dashboard. The optional feature enables server-side WebSocket upgrades and a duplex event-stream adapter. The ordinary server build has neither. The browser WebRTC peer check is a separate local test.

## Enable a transport

Run `target/release/antigem-mock serve`. On the control listener, GET `/control/v1/realtime` with the owner bearer. POST a policy with the current revision. Both switches start off.

```json
{
  "expected": 0,
  "policy": {
    "websocket": true, "event_stream": true,
    "ttl_ms": 3000, "jitter_ms": 4, "reorder": true,
    "drop_frame": 2, "window": 0
  }
}
```

Issue dedicated test identities using scope `["realtime"]`, a short ttl_seconds and no models list. Use the specified provider for each profile. Do not supply real credentials, real conversations or microphone recordings. The server only keeps the byte count and event fingerprints. Its output consists of generated sample markers.

The data listener accepts local ws:// connections at the paths below. Only the specified query is allowed. No remote TLS, discovery, extension or relay is required. The connection must use WebSocket version 13, standard masked client frames and a single Connection header with Upgrade. A browser origin must match the local listener. The test clients set credential headers directly.

## Revision and transport matrix

All profiles are limited fixtures reviewed 30 December 2026. The server uses tokio-tungstenite 0.30.0. The independent clients use Python standard-library sockets and websockets 17.4. Unsupported event types fail locally. The mock acknowledgment, resume and timing fields are harness extensions.

| Reference and local route | Setup, input and turn boundary | Output and exclusions |
| --- | --- | --- |
| [OpenAI Realtime](https://developers.openai.com/api/docs/guides/realtime-conversations) `/openai/v1/realtime?model=gpt-realtime` | Provider openai, bearer. Receive session.created, update the audio input format, append with input_audio_buffer.append, commit, then response.create. | Speech markers, response.output_audio.delta, text and transcript deltas, pause tool proposal, truncation and response.done. No real VAD, model or tool execution. |
| [OpenAI Live](https://developers.openai.com/api/docs/guides/realtime-websocket) `/openai/v1/live/sessions` | Provider openai, bearer. Send session.start with session.model gpt-live and audio.input.format. Wait for session.started. Append with session.input_audio.append. Use response.create to end the fixture input. | session.output_audio.delta, session.output_transcript.delta and session.close. No backend delegation. |
| [Gemini BidiGenerateContent](https://ai.google.dev/api/live) `/gemini/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent` | Provider gemini, x-goog-api-key. Send setup.model models/gemini-4-live and wait for setupComplete. Use realtimeInput.audio with mimeType audio/pcm;rate=16000 and base64 data. End via audioStreamEnd or activityEnd. | serverContent modelTurn, outputTranscription, toolCall, turnComplete and interrupted. No video or remote tools. |
| [Gemini Live Interactions](https://ai.google.dev/gemini-api/docs/live-api/live-interactions) `/gemini/v1beta/interactions/live` | Provider gemini, x-goog-api-key. The local setup event uses event_type interaction.start with model gemini-live-1. input.audio.append takes base64 data. Use input.audio.stop for the fixture boundary. | output.audio.append, transcript and text, function_call and idle status. No hosted interaction creation or vendor WebRTC signaling. |
| [Bedrock bidirectional invocation](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModelWithBidirectionalStream.html) `/cloud/bedrock/us-east-1/model/amazon.nova-sonic-v1:0/invoke-with-bidirectional-stream` | Omit provider. Use a labeled test bearer and the [signing-scope marker](cloud.md#bedrock-runtime). POST HTTP/1.1 with chunked transfer and application/vnd.amazon.eventstream. Send sessionStart, promptStart (demo), contentStart (AUDIO, voice), audioInput and contentEnd. | Native event-stream length and CRC fields, string headers in message-type, event-type, content-type order, base64 chunk bytes containing event JSON. completionStart, textOutput, audioOutput, toolUse and completionEnd. No HTTP/2 SDK, real signing or upstream transport claim. |

For example, on the Realtime socket send each object as a separate text message. Audio is little-endian signed mono PCM16. Use 24,000 Hz on the OpenAI input and 16,000 Hz on Gemini and Bedrock. Outputs are 24,000 Hz. A single append accepts at most 8,192 decoded bytes and must contain an even nonzero number of bytes. A turn can buffer 32,768 bytes.

```json
{"type":"session.update","session":{"audio":{"input":{"format":{"type":"audio/pcm","rate":24000},"turn_detection":{"type":"server_vad"}}}}}
{"type":"input_audio_buffer.append","audio":"AAE=","event_id":"append1"}
{"type":"input_audio_buffer.commit","event_id":"commit1"}
{"type":"response.create","event_id":"play1"}
```

With simulated VAD on, the first append starts speech and commit stops it. Set turn_detection to null to suppress boundary markers. Wait for mock.input.ack before committing. Exact repeats of an event_id return mock.duplicate without advancing a turn. A changed payload conflicts. A matching function_call_output item with output interrupt, or response.cancel, drops remaining events. A truncation must reference the current item with content index zero and an offset no greater than the simulated output delivered. These are application events, not proof that a client played audio.

## Timing, flow control and recovery

Audio frame indexes 0–3 contain a numbered first sample and silence for the rest of 20 ms. Base due times are 20, 40, 60 and 80 ms. Reordering swaps the first two indexes. The configured drop removes one index and jitter adds 0–9 ms to alternate positions. A transcript is due at 20 ms, text at 30 ms, a synthetic pause call at 35 ms and completion at 100 ms. Each scheduled record carries a mock sequence, turn, scheduled time, dispatch time and optional frame index. The paused-clock test requires exact virtual timestamps, including all overdue events at the time of an advance. It makes no wall-clock latency guarantee.

Set window from 1 to 16 to stop scheduled delivery at that many outstanding records. Send `{"type":"mock.ack","sequence":1}` for the oldest outstanding sequence. Zero uses transport backpressure only. There are at most eight scheduled records per turn, 32 turns, 256 accepted or rejected input events, four sessions per key and 32 total. Frames are bounded at 16 KiB. The transport applies a two-second send limit and a 90-second wall limit per connection. Provider-time expiry is 100–60,000 ms. A stopped reader cannot extend a lease.

After a disconnect, wait until the owner view shows disconnected. Reconnect with the same identity, profile and `x-mock-resume` session ID before expiry. Check mock.resumed for the last sequence and turn. Only pending records remain. Already submitted packets are not replayed. To avoid duplicate turns, retry commands with the original event IDs. A disconnected reader may have missed data. Never infer successful playback from quiet or closed sockets. Disabling a transport closes and fences affected sessions. Restart clears all sessions.

## Separate WebRTC evidence

The [Chrome fixture](../studio/rtc.mjs) runs only inside an isolated loopback namespace. Two RTCPeerConnections exchange SDP locally without an ICE server, public discovery or signaling service. They accept only loopback host candidates and use an ordered events DataChannel plus a generated audio track. The test requires a matching control acknowledgment, negotiated Opus at 48 kHz and at least three inbound RTP packets. The page has a numeric local origin and a fake device configuration. It never captures the user's microphone. This check qualifies the browser peer fixture only. It does not qualify provider WebRTC endpoints or carry vendor media over a WebSocket.
