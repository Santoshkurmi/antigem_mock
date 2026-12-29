# Inspect and change a stream

[Dashboard](dashboard.md) · [Wire schedules](streaming.md) · [Archive format](timeline.md) · [Fault matrix](faults.md) · [Independent reader](../checks/streams.py)

Open **Stream timeline** on the owner listener. Render a synthetic Chat, Responses, Messages or Gemini sample. Add one text block per line, a supported thinking summary or a test tool proposal. The studio reuses the provider encoders that serve local clients. It defers their reference and tool effects and discards them after rendering.

## Reproduce a broken transfer

1. Render the default Chat SSE example. Select one of the green text events. The event card shows its stable ID, timestamp, byte offset, logical payload length and body-fragment boundaries.
2. Choose **Test over HTTP**. Compare the reconstructed text and SHA-256 with the actual bytes delivered to this browser. The test returns to the authenticated control connection. It cannot send to a custom destination.
3. Select the second text event, choose **Enable fault mode**, set a cut length and select **cut bytes**. The selected record now shows the truncation offset. The frame display includes the unsent suffix so you can locate the cut. The client reconstruction excludes the incomplete record.
4. Test again. An intentionally interrupted response can match the plan exactly. If a browser or intermediary discards more bytes, the result reports a difference. A socket write alone cannot establish that the browser consumed it.
5. Export the timeline. Compare against the pinned baseline, then select **Restore valid plan**. The last validated project is kept in memory. Save the project before navigating away from a deliberate fault.
6. To reuse a schedule, choose an active scenario rule and review the changes. Confirm only when that rule generates the required event boundaries. This action publishes timing and injection settings. It never copies the sample's response text into the rule. A stale scenario revision prevents activation.

## Read the lanes

The horizontal scale is milliseconds from the start of the plan. Headers use the configured initial wait. Body offsets are relative to the first body poll plus the planned header delay. Zero-delay ties retain order. Icons with colliding times spread horizontally so each can be selected. Use the event's numeric timestamp for exact comparisons.

| Lane | Content |
| --- | --- |
| Headers | Planned release of the response |
| Reasoning, text, calls | Native deltas and argument fragments |
| Usage, stop, close | Accounting events, provider termination markers and body closure |
| Heartbeat, events | Keepalive comments, role announcements and additional native records |
| Fault, cancel | Changed bytes or injected interruption |
| Writes | Observed local HTTP write calls during the most recent test transfer |

Socket measurements begin at connection acceptance and use monotonic microseconds. They include HTTP status, headers, delimiters and transfer framing. They are independent of the virtual provider clock. The inspector keeps totals, the last write time and the first 48 observations. Consult **Observed HTTP writes** for a prior request. Active, canceled or evicted connections may have no complete sample. A write can contain several logical events or part of one.

## Edit and replay

- Drag a source event horizontally or use **Extra delay** to insert a pause before that kind and occurrence. Shift and the left or right arrow adjust the delay in 10 ms increments. Ordinary arrows step through events. Home and End reach the first or last frame.
- Change header, text, usage and close timing. Group size creates bursts. A seed and jitter generate repeatable variation. Split controls divide a logical record into body frames. A UTF-8 split is lossless when a client collects the remaining bytes.
- Playback in the browser is a visual preview with a minimum visible step. It supports pause, slower speeds, a single step and restart. A committed prefix locks its bytes, order, split points and timestamps. A later edit that would shift it fails. Reset the playhead before replacing the prefix. The HTTP test runs on an immutable snapshot and can be canceled separately.
- The ruler shows at most 48 consecutive frames at a time. Use page controls, a marker, an event number or a bookmarked record to jump. The comparison reports changed stable IDs even if the application digest stays the same.
- Fault mode permits one scheduled duplication, swap, drop, unknown event, invalid JSON, disconnect, byte cut or partial tool argument. The native event field only accepts complete SSE event source text. Invalid framing comes from the controlled scheduler. Plain JSON has one body and no direct native byte editing. Unsupported binary corruption is refused.
- The planner accepts at most 256 source records, 256 KiB of application data and 512 scheduled entries including headers. Use [the loop editor](authoring.md#preview-long-output-safely) for larger generator previews.

## Save and verify

**Save project** downloads an `antigem.stream/v1` document with the provider family, transport, mode, original records, schedule, markers and bookmarks. **Export timeline** downloads an `antigem.timeline/v1` plan. The latter carries exact committed byte prefixes, including an invalid trailing partial character. Never import private traffic as an ordinary timeline. Use only reviewed synthetic source.

```sh
mkdir -p -m 700 .private
target/release/antigem-mock timeline delivery.json --save .private/stream.trace
target/release/antigem-mock trace .private/stream.trace --bytes > .private/received.bin
```

The owner endpoint `POST /control/v1/streams` accepts render, preview, compare, play and publish actions. Preview returns the normalized project, plan and exportable timeline. Compare accepts two projects under document and baseline. Play is the actual HTTP response. Publish requires the active scenario revision in expected and an existing rule ID. The [browser test](../studio/timeline.mjs) covers dragging, marker selection, prefix locks, replay export, fault restoration, cancellation, large windows and transport restrictions.
