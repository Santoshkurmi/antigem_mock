# Answer a waiting request

[Studio](dashboard.md) · [Tool loop](tool-calls.md) · [Recording playback](timeline.md) · [Automated operator](../checks/manual.py)

The manual queue lets a person answer an application already connected to a local data listener. Use a synthetic client with fake or isolated tools. A proposal sent to an independently running application can make that application act.

## Try the workflow

1. Start `pnpm --dir studio start`. Open the owner workspace and select **Manual queue**.
2. Choose **Manual** and apply routing. For this walkthrough choose a 45,000 ms maximum wait and a 25,000 ms lease. Configure the client read timeout to allow the human wait. The service's real connection deadline still applies.
3. Send a streamed Chat Completions request with the test grant. Use the [local client](../examples/client.py) with `python3 -B examples/client.py --manual`. Add `--synthetic` to mark its fixed Hello text eligible for owner inspection. Select the pending row and claim it.
4. Add two text chunks. Enable **Keep synthetic output for review and replay** only for approved fixture data. Select **Preview exact events**. A stream includes provider framing records such as a role or start event before content.
5. **Send one event**. Wait for the cursor to advance. Edit a later queued text event, apply the edit, then **Play**. Inspect the receiving client and **Recent decisions**. One row has one final disposition.
6. Restore **Automatic** routing for future requests. The mode switch never answers an already held request. Resolve each existing request explicitly or let its deadline expire.

The bootstrap client may have a shorter timeout than the operator. For a slow walkthrough use the Python SDK setup from [the preview](preview.md#using-a-client) with `timeout=55` and `max_retries=0`.

## Routing and control

| Mode | Behavior |
| --- | --- |
| Automatic | The active scenario answers. This is the default on each new service. |
| Manual | Hold eligible native generation requests for an operator. The client remains connected. |
| Hybrid | An available scenario plan runs immediately. Hold a miss for the operator. A catch-all is a real plan. |

Optional filters restrict intervention to one account label or route. Preview, discovery, count and administrative calls bypass this queue. Authentication, quota admission and selected pre-response campaign errors occur before intervention. Choose either a stream campaign or the manual composer for a response. Overlapping interventions fail explicitly.

The active queue holds up to 16 requests, each with an input limit of 64 KiB. The upper bound for the wait is 55 seconds and the default is 30 seconds. The owner selects a lease between 100 ms and the hard wait. Both deadlines use host time. Holding or editing renews the lease within the original hard deadline. The provider clock cannot extend the HTTP connection.

- **Claim** obtains exclusive control and a one-use action token. A successful operation replaces the token. Another tab cannot operate on the same item with a stale token or an old revision.
- **Extend lease** holds the current claim. **Release** discards the preview and makes an unanswered request available. If an unstarted claim expires it becomes available again. The hard deadline stays fixed.
- **Accept suggestion** rechecks the pinned scenario identity and dry-run selection. A changed suggestion fails with 409. Scenario transitions apply when the automatic adapter accepts the answer. An operator-authored answer is separate from the original scenario sequence.
- **Decline** returns a 403 test error. An unanswered request returns 504. Client disconnection tears down the queue entry. No automatic fallback follows operator loss.
- After delivery starts, **Pause stream** stops future events, **Play** resumes and **End early** interrupts the HTTP body. Loss of a lease after the first frame also interrupts it. A network buffer can still contain bytes previously offered to the HTTP driver.

The owner can see request structure, role counts, model, route, key ID and offered tool field types. The private action context never includes transport credentials. User text and prompt-derived suggestion content require the [synthetic double opt-in](dashboard.md#opt-in-to-synthetic-text). Private metadata or instructions that could reappear in a response require the same consent. Do not use live secrets. Operator aliases are generated per page. Claims are not restored after browser reload.

## Compose a reply

The composer uses the native adapter to render one candidate. It holds generated tool registrations, reasoning handles and stored responses until complete delivery. A preview cannot satisfy a real tool-result request. A rejected argument leaves the request claimed so the operator can correct it. An already single-use reasoning handle needs direct delivery.

Choose text chunks, JSON content or an HTTP error. Enter usage values, event spacing and optional extra native JSON fields. Additional fields must be additive. Existing protocol keys and tool-control fields cannot be overwritten. Thinking is synthetic and subject to the selected adapter and model. Use Responses, Messages or Gemini for a supported thinking profile. A Chat request uses ordinary content and tool records.

A preview has at most 256 frames, 64 KiB per frame and 256 KiB in total. A non-streamed body is one event. A raw Gemini array is one serialized application body. For individually controlled Gemini events select the SSE form. The optional interruption counter stops after the selected number of complete events. Chat text deltas and Anthropic text deltas can be edited while queued and paused. Already permitted or sent events, tool arguments, signatures and aggregate provider records stay locked. Re-preview the complete response before sending to change those structures.

## Review a recording

After delivery select **Review recording**. Inspect actual application frames, remove sensitive values from any further use and approve export only after review. The history contains at most 128 decision summaries. An explicitly recorded reply occupies one of 16 in-memory recording slots. Use **Forget recording** to delete it immediately. Ending the service clears the remaining records.

**Export timeline** stores the offered byte sequence as a synthetic [timeline](timeline.md). It carries the configured pacing between events. Time the human spent editing is outside that schedule. Interrupted delivery exports only the offered prefix. Playback never executes a tool.

```sh
target/release/antigem-mock timeline manual-1.json --save .private/operator.trace
target/release/antigem-mock trace .private/operator.trace --bytes
```

**Export rule** is available when the response still has a faithful portable representation. Set a rule ID and optionally add a condition on a future user message. Model equality is included. Native additions, in-flight edits, explicit errors and partial delivery may require exact playback instead. Review the exported document with `antigem-mock validate` before activation.

## Owner protocol

GET `/control/v1/manual` returns the routing revision, queue metadata, recording IDs and recent dispositions. Use authenticated JSON POSTs to the same path. Viewer and test grants cannot operate the queue.

```json
{"action":"configure","expected":0,"settings":{"mode":"hybrid","route":"chat","wait_ms":30000,"lease_ms":10000}}
```

For an available request send `{"action":"claim","id":1,"expected":1,"operator":"left"}`. Each later action needs the returned token, job version as expected, same operator and ID. Keep tokens in memory. Never put them into a URL or recording.

| Action | Additional input |
| --- | --- |
| preview | draft with optional parts, json, thinking, usage pair, calls, native object, error_status, pace_ms, interrupt_after and record flag |
| patch | Zero-based frame index and replacement text |
| hold, release, accept, decline | Current unexpired authorization |
| play, step, pause, end | Current authorization and a prepared reply |
| recording, forget | Completed recording ID and owner key |

The [browser test](../studio/manual.mjs) demonstrates claim loss on reload and explicit reclaim. The [wire test](../checks/manual.py) compares native record bytes, rejected calls, replay and cancellation independently of the browser.
