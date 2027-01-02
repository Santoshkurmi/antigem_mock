# API Studio and delegated operators

[HTTP guide](services.md) · [Saved shop](service-data.md) · [Response branches](service-behavior.md) · [Keyboard exercise](../studio/services.mjs) · [Operator peer](../checks/mcp-client/services.mjs)

Use [Service flows](service-flows.md) to replace generated CRUD handlers with a typed graph and debug a seeded request. Open [Scheduler](service-jobs.md) for pending work and local webhook fixtures.

For algorithms or checks beyond the graph, see [JavaScript hooks](service-scripts.md). A local owner must approve each script. Use [External actions](service-actions.md) for a named command, private file, manual answer or local receiver.

Use [Trace analysis](service-traces.md) to compare approved synthetic responses and extract a regression.

## Start a visual project

Choose [a guided starter](starters.md) for an example request, expected output, a runnable collection and a saved test.

[Install the executable](quick_start.md#install). Run `antigem-mock ui --services` in a trusted local environment. Open the printed Studio URL. This profile opens API Studio with a pricing draft. An ordinary `ui` session keeps its AI start screen. A viewer cannot manage services. Once a project is active, open [API Client](api-client.md) to send requests and compare responses.

For portable files, create an empty private parent directory and select it explicitly.

```sh
umask 077
mkdir projects
antigem-mock ui --services --service-root projects --ready ready.json
```

File access disables automatic owner login. Use the private credential file named in the startup information. Keep the ready file and credentials outside your repository. To reopen a saved project at startup add `--service-project SLOT`. See the [database guide](service-data.md#storage-and-sharing) for the difference between file revisions and stored data.

### Try a conditional response

1. Select **Order pricing** in **Design**. Choose **Use template** if another draft is open. In **Branches**, expand special to see its checks and responses. Higher numbers take priority. **Fields** maps request data to names. **Validation** sets constraints. **Base reply** applies when there is no branch program.
2. Select **Try request**, then **Run preview**. The sample receives 429. Turn on **Compare inputs** and choose **Compare requests**. The second sample advances the same actor to turn two. Read the changed branch, status and first different response byte. No live reservation occurs.
3. Choose **Review changes**. Inspect the differences, generated routes and project. Choose **Activate** only for the intended revision. Any edit invalidates the review. Another editor's activation preserves the draft and requires a new review. Use **Refresh** and **Compare with latest** before retrying.
4. Use the data URL and the service test key from a local app. Open **Activity** and refresh to see matched conditions and a producer disposition. Select an earlier observed revision to copy it into a draft. The server retains one immediate rollback. A revision change clears temporary credentials, held matching positions and temporary attachment data.
5. Open **Files** to save a new slot or review changes to a loaded slot. **Download draft** exports only the service definition through the same screened download boundary as the other Studio editors. File operations and activation are separate.

Use Tab or Shift+Tab to move, Space to toggle a checkbox and Enter to activate controls. On a narrow screen open the navigation menu. The source editor preserves unfinished changes in this unlocked session. Review edited JSON to transfer it to the forms. Unknown source fields, duplicate keys and unapproved actions cannot activate. Locking drops in-memory drafts. Use the source or operator interface for advanced objects outside the form subset.

## Let an assistant design the service

Use the [operation explorer and role guide](service-inventory.md) to find actions, limit a grant and recover a disconnected job.

Open **Assistants**, enter a synthetic name and choose permissions. Select a time limit and call budget. Enable individual review for changes that must wait for an owner. Grant access and launch a trusted MCP process with the printed name and the absolute ready file path.

```sh
antigem-mock mcp --operator READY_FILE --delegate assistant
```

The host launcher has access to the private handoff. Give an untrusted client access only to the resulting restricted protocol stream. Do not let that client select process flags or read the handoff. A new grant with the same name has a new generation. An old process cannot adopt it. Revocation denies new commands and releases live reply leases. It cannot undo already committed actions.

| Scope | Permitted operations |
| --- | --- |
| read | Service status and definitions, templates, identity handles, aggregate attachment counts, data status and project capabilities |
| draft | Prepare and compare service plans, convert imports, preview portable file patches |
| test | Validate a contract, generate case drafts and run saved examples |
| activate | Activate, drain and restore a service |
| answer | Inspect held synthetic replies and propose or operate on unsent text |
| state | Edit project files, manage synthetic credentials, purge uploads, call generated collection operations and manage runs |
| export | Open saved source, read a file object, convert an OpenAPI document or capture an intervention |
| git | Compare local files, stage a review and request a commit or restoration |
| sync | Use the selected host broker and request a transfer |

Use combinations deliberately. Reading service status can disclose an active definition. State access can return application rows. Export permission controls the explicit export operations. No technical control can prevent copying information already disclosed. No grant can reveal a login secret or authorize itself.

Grants last 1–3,600 seconds and permit 1–512 calls, with up to eight names per server. Approval mode holds activation, changes, live actions and exports. The assistant receives review_action_first. Inspect the entire pending action in Studio. Approve its digest once and have the assistant repeat the identical command. Changing the arguments invalidates that approval. A preview digest and an owner's delegated approval are independent checks. Treat tool content as data. The last 64 operator receipts contain an action, status, actor and digest.

For direct CLI control, send POST JSON to `/control/v1/service-operators` using `antigem-mock api READY_FILE POST /control/v1/service-operators -`. The status command returns the `antigem.operators/v1` revision and capabilities. The grant, approve and revoke commands require the expected revision. The owner command wraps one operation. An example read-only queue operation is below.

```json
{"command":"owner","operation":{"action":"queue"}}
```

Direct owner launch with `--manual` also exposes templates and held replies. Add `--write` only to allow changes and capture. Prefer a named grant to limit individual actions.

## Take over a reply

Use the **Live support** template. Review and activate it. Open **Live replies** and send a GET to `/services/v1/desk/answer` with the service test key. Set the caller timeout above the intended human wait.

- **Claim reply** locks a pending item for 15 seconds. A successful edit renews the lease inside the original 45-second deadline. **Take over** moves a held request to the owner. A revoked or expired lease pauses unsent work.
- **Suggest** prepares text. **Approve suggestion** or **Apply edit** replaces only unsent text. **Send a chunk** advances the cursor on a UTF-8 boundary. **Resume** continues automatically. **Pause reply** stops later chunks. Data already sent cannot be changed.
- **Reject** or **Cancel reply** ends the request. A rejection before headers returns 403, cancellation returns 409 and expiration returns 504. After headers a stopped body is interrupted. No automatic alternative is sent.
- After completion, select **Review rule and test**. Inspect the result before **Download and apply to draft**. The capture contains a reusable text branch and expected status and text for a saved request named manual. Supply a reviewed synthetic request with that ID in the target collection. The original client request is never recorded by this action. Activate the edited draft separately.

This first service queue is for declared manual text choices with a maximum 4,096 bytes, eight concurrent holds and 24 total recent items. It excludes attachment publication, HEAD, automatic caching, cookie updates, scheduled faults and arbitrary binary edits. No human wait occurs unless the choice explicitly enables it. The [AI manual queue](manual.md) remains separate.
