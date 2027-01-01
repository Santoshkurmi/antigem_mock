# Save a portable service project

[First HTTP service](services.md) · [Reviewed Git export](service-git.md) · [File and recovery checks](../checks/service_files.py) · [MCP exercise](../checks/mcp-client/services.mjs) · [Storage design](service-scenarios.md#what-survives)

Use a trusted private parent directory. Keep each project in its own subdirectory. A **slot** is the local directory name. The **project ID** travels with the files. A local copy can have a new slot and keep the same project ID.

## First saved project

Run in a fresh working directory using a server-enabled build. No listener is needed.

```sh
mkdir projects
antigem-mock services projects init shop
antigem-mock services projects open shop
antigem-mock services projects validate shop
```

The test called `available` should pass. It evaluates the example against the service plan in memory. For an actual HTTP check, start the [service profile](services.md) and use the project in a preview. The files store the design and test inputs. For stored CRUD records use the [saved shop](service-data.md).

```text
projects/shop/
  project.json
  services/inventory.json
  collections/stock.json
  tests/available.json
```

Save a complete [collection](collections.md) in the same collections directory through a reviewed edit. Its own step expectations are checked during an explicit collection run.

The inventory fixture reads a region from the query and an item from the path. The saved request `stock` names the inventory service. The test refers to the request by ID and requires the specified status and exact JSON value. A mismatch produces a failing validation result. The CLI exits with 1 for an expectation mismatch, 2 for invalid input and 0 for valid input without failed cases. Check the case count before interpreting an empty suite.

To clone the project under a different local name, run the following from the original working directory.

```sh
antigem-mock services projects exec '{"action":"project_clone","slot":"shop","to":"shop-copy","expected":1}'
antigem-mock services projects validate shop-copy
```

For Git, select only the reviewed `shop/` subtree. A repository can contain this one project or an application with multiple project folders. Keep Git metadata in the parent. On a new machine, point the command at the cloned parent and validate before activating. A project never imports keys, owner authority, local execution permissions, private SQLite files or a running session. Use synthetic fixtures only. Review actual files before sharing. No remote is created or contacted by these commands.

## Edit through MCP

Start the owner service with a ready file **outside** the projects directory.

```sh
antigem-mock serve --services --service-root projects --require-key --ready ready.json
```

Launch the trusted assistant transport with `antigem-mock mcp --operator READY_FILE --projects`. Use an absolute ready path. Add `--write` to delegate edits and activation. The service root disables automatic Studio owner login. Only use a parent containing projects that the operator is authorized to manage.

A file tool name is `service_` followed by the action below. For example, use `service_project_open` with `{"slot":"shop"}`. CLI users can pass the same object plus `action` to `services ROOT exec` as JSON, `@FILE` or stdin with `-`. The local management endpoint accepts the same JSON at `POST /control/v1/service-files` with an owner credential.

| Action | Fields | Effect |
| --- | --- | --- |
| project_capabilities | None | Get file versions, limits and operation classes. The actual delegated tools appear in MCP discovery. |
| project_open | slot | Read the summary and an inert service project for preview. |
| project_read | slot, kind, id | Read one named object at the reported revision. |
| project_validate | slot | Check file integrity, links and saved JSON expectations. No network calls. |
| project_draft | slot, expected, changes | Apply edits in memory, report affected IDs and calculate the next receipt, validation and review digest. |
| project_create | slot, optional project | Create an inventory starter or import a reviewed `antigem.services/v1` document into a new slot. |
| project_save | slot, expected, changes, reviewed | Save the exact reviewed result if the base and revision still match. |
| project_clone | slot, expected, to | Copy a checked revision to an unused slot. |
| project_recover | slot | Reconcile interrupted directory moves and retain incomplete drafts separately. |

The first five tools are read-only. The final four need write access. To operate a stored service, pass the `project` returned by open to `service_preview`, review the result and call `service_activate`. File and running-service revisions are independent. A save never replaces a running plan.

### A coordinated rename

Preview a change with this input. The two references in collections and tests update together.

```json
{
  "action": "project_draft",
  "slot": "shop",
  "expected": 1,
  "changes": [
    {"op":"rename","kind":"services","id":"inventory","to":"catalog"},
    {"op":"rename","kind":"collections","id":"stock","to":"lookup"}
  ]
}
```

Inspect the impact list and validation. Change the action to `project_save` and include `reviewed` equal to the returned `review`. To replace or add an object use `put` with its kind and a complete `value` containing an ID. To remove one use `remove` with its kind and ID. The final graph must have valid references. A draft with a failing expectation can still be saved as a deliberate regression. The operator decides whether to activate it.

## Format and recovery

- The manifest uses `antigem.project/v1`. It lists sorted object IDs by kind, an increasing revision, a digest of the parsed definitions and a receipt that also covers the revision. Format v1 has an empty migrations list. Reject unknown migrations and newer schemas. For a future upgrade, preserve the old checkout, run the matching converter into a new slot, review the ledger, compare both test results and keep the old version for rollback.
- Each object is UTF-8 JSON with an ID matching its filename. Use 1–64 ASCII letters, digits, hyphens or underscores. Names must remain unique within each kind ignoring ASCII case. A collection request names a service and contains a method, relative API path beginning with a slash, account label and optional body. A test names a request with the expected status and JSON. Existing M50 route and parser limits apply.
- Limit a project to 96 objects and 512 KiB of compact object data. The formatted files including manifest have a combined 1 MiB read budget. A batch contains 1–64 edits. Unsupported properties, foreign files, duplicate keys, links and executable files are rejected on the Linux profile. An unrecognized source remains on disk for manual review. Generated files are integrity checked. Use reviewed patches for edits, as a changed source with an old digest is refused.
- Writers take an advisory directory lock on the trusted local parent. Do not allow another process to replace paths or edit files outside this protocol during a save. Concurrent cooperating writers get a conflict or stale revision. Use local storage with directory locking, rename and sync support. Other host filesystems require their own qualification.
- The writer syncs and rereads a sibling `.shop.pending` tree, moves the prior project to `.shop.prior`, installs the new folder, syncs the parent and rechecks the old receipt before cleaning up. Readers through the API get a complete generation or an explicit error. External filesystem readers may observe a brief gap. Keep hidden transaction folders out of Git.
- On a lost reply, open the project and compare the revision and receipt returned during preview. Do not repeat an uncertain write. If recovery is required, use `project_recover`. A missing live folder is restored from the complete prior version. Remaining drafts are moved to named recovery slots with a completeness flag. Review incomplete trees privately. Keep the verified live folder while reconstructing a draft.
