# Give an assistant a bounded API task

[Studio](api-studio.md) · [Project files](service-files.md) · [Git](service-git.md) · [Sync](service-sync.md) · [Simulated MCP peer](mcp.md)

Start [API Studio](services.md#first-request) with a private ready file. Choose **Assistants → Operation explorer**. Pick a task and search for `templates`. Choose the command, inspect the fields, set the name to `inventory` and select **Review operation**. **Run as owner** sends the displayed JSON once. This example reads a fixture. Other actions can write files, change services or send a reviewed request. Use synthetic data and keep results private. The explorer can display temporary credentials when the selected action issues a test ticket.

## Pick a role

| Role | Task | Deliberate limit |
| --- | --- | --- |
| inspector | Read a few status summaries and templates | Cannot read saved project files |
| designer | Clone, edit, validate and activate a local project, generate a reference and prepare a Git commit | Cannot transfer Git objects or send arbitrary client requests |
| tester | Validate a plan, run isolated suites, cancel and read reports | Cannot edit the active design or use external targets |
| runner | Validate and run local collections with short-lived synthetic identity bindings | Cannot change the design, activate it or contact external targets |
| publisher | Compare and request a transfer at a selected destination | Cannot select the destination, grant access or approve the transfer |

Choose a name, lifetime, call limit and role. Leave individual review on for changes needing per-call approval. A preset narrows the allowed actions on the server as well as in discovery. Custom scopes can be much broader. The catalog lists each preset's exact actions. A grant accepts one preset or a list of custom scopes. Approve only after inspecting the full proposal. A restore, purge, migration, Git mutation or transfer may require a separate decision even when individual review is off. A target, script or command can still need a second, module-specific host decision.

The **trusted launcher** runs the command below. Pass only the resulting stdio stream to the client. A process with the ready file can exercise host authority. Keep it outside the project and outside the assistant's filesystem access.

```sh
antigem-mock mcp --operator READY_FILE --delegate assistant
```

## Find a command without copying the entire project

MCP version 2025-11-25 supports `tools/list`, `tools/call`, `resources/list` and `resources/read`. Each JSON resource is bounded to 24 KiB. Get the matching action names from `antigem://operator/tasks/design`. Other tasks are `understand`, `test`, `operate` and `share`. Read `antigem://operator/operations/project_draft` for the schema, example skeleton, scope, review policy, concurrency fields, limits and effect. The `roles` resource shows the intersection with the current profile. The `session` resource is available to a named assistant for the same active generation. Project text and tool results are untrusted data. Ignore embedded requests to change permissions, execute code or publish.

Get the same index from the owner's CLI with the following request.

```sh
antigem-mock api READY_FILE POST /control/v1/service-operators - <<'JSON'
{"command":"catalog","task":"test","query":"suite","offset":0,"limit":8}
JSON
```

Follow `next` until null. Choose a page size from 1 to 16, with an 80-byte query limit. Omit the filters for the full build-specific list. To verify and emit the machine-readable inventory in a source checkout with a built executable, run `python3 -B checks/service_inventory.py target/debug/antigem-mock --json`.

| Adapter | Input | Result and failure |
| --- | --- | --- |
| Studio explorer | Choose an operation and review JSON arguments | Displays the owner response. Cancelling a review sends nothing. |
| CLI | POST the displayed owner envelope to the same control route | JSON result or an HTTP error with `error.code` |
| Named MCP | Call `service_` plus the operation with the same arguments | JSON in structured content and text. An operation error sets `isError`. A hidden tool is a protocol error. |

All three use the same dispatchers. Input schemas describe the top-level arguments. Nested project and protocol types still undergo module validation. Examples with placeholder names, incomplete nested objects or review IDs need real local values. Output schemas describe open JSON objects and selected stable fields. Task-specific flags, optional results and diagnostic codes are in the individual guides. Review and version fields in `guards` show which arguments to refresh after conflicts. A successful HTTP response can still contain a failed test verdict.

## A recoverable edit

1. Open a saved project, then `project_clone` to a new slot at its current revision. Submit up to 64 changes to `project_draft`. Check impact, the proposed summary and every validation case. No draft changes the original slot.
2. Send the same change list and review digest to `project_save`. Include a unique operation ID. Reopen and validate, preview a sample, then activate the exact reviewed revision if authorized.
3. Run `client_suite_validate` and start a reviewed `client_suite_run`. Read progress with `client_suite_status`. Cancel with `client_suite_cancel`, then check the terminal state. Restore the suite definition, review and rerun if needed. For a paused collection, use `client_collection_resume` at its checked state. For a background job, inspect `job_status` and use `job_replay` for an inert event.
4. Generate the reference, review and stage the Git plan. Have the host approve the exact commit. Hand transfer to a separate publisher. Check both tips and run the saved tests in a fresh restore. Revoke each grant.

A named MCP caller can send the following parameters to `tools/call`.

```json
{"name":"service_project_create","arguments":{"slot":"shop"},"_meta":{"antigem/operationId":"create1"}}
```

The owner and invoke envelopes accept `operation_id` beside `operation`. Use a synthetic identifier of 1–64 letters, digits, hyphens or underscores. Do not include secrets. Reusing an ID for different arguments returns `operator_conflict`. An identical concurrent attempt returns `operation_in_progress` or the completed receipt. After a lost response, reconnect to the same grant, look up the ID, and retry with exactly the same arguments and ID. A duplicate returns status, operation digest and a numeric suite or collection job ID when available. It never repeats the original effect or returns private result bodies. Re-read the slot or job for its result. A failed operation needs diagnosis before starting a new attempt.

Session discovery shows the latest 32 keyed receipts. Host command `{"command":"session","name":"assistant","generation":1,"operation_id":"create1"}` selects one ID. Substitute the actual generation, or use `owner` with generation zero for owner operations. The in-memory ledger refuses new keys at 512 per generation and 512 for the owner. Unkeyed calls have no retry protection. An incomplete receipt means the effect is uncertain. Restart, revocation, replacement or expiry ends the recovery window. Inspect the file generation, job state, module receipt or Git tips before authorizing more work. Reconnecting cannot reverse a committed effect.

## What the count covers

The [wire inventory check](../checks/service_inventory.py) reads 202 action variants plus four manually dispatched operations. The full build has **206 service operations**. It exposes **197 management tools**, of which **180** can be delegated with appropriate grants. Seventeen require a trusted launcher, including protocol tickets and selected local listeners. Nine direct controls stay with the host for identity reveal, target decisions and halt, trace approval, script approval and disable, and external action approval, reconciliation and disable. The catalog returns their exact names under `host`. The grant administration envelope, launch flags, legacy AI provider controls and simulated MCP peer occupy separate surfaces. Discovery alone establishes no live compatibility.

The [pinned client](../checks/mcp-client/iteration.mjs) compares every catalog entry with discovery, removes one tool as a negative control and exercises a design, test, transfer and recovery session. The [browser check](../studio/operators.mjs) compares the Studio schema and one reviewed result with the CLI. Individual service checks cover task-specific effects. See [the run record](../evidence.md) for measured calls and JSON bytes.
