# Virtual projects

[Studio](dashboard.md) · [Tool execution](toolbox.md) · [Example tree](../examples/project.json) · [Example edits](../examples/project-steps.json) · [Tests](../checks/projects.py)

Use a virtual project to test a coding client, a stale edit or recovery after a lost reply. File names are keys in bounded Rust maps. No shell, host path traversal, source compilation or Git process is involved. Only named data fixtures answer simulated commands. Keep the application under test isolated if it also uses real tools.

## Fix the sample price helper

Launch [the studio](preview.md#start) as owner. Select **Virtual files → New fixture**, choose a test key and give this exercise a new run name. Review the small input tree and choose **Create virtual project**.

1. Select **test**. Read the simulated failure. Select **Save snapshot** with the default name `before`.
2. Open `src/price.ts`, change `a - b` to `a + b` and select **Save virtual file**. Check that **test** now passes while **review** still fails.
3. Choose **Stage all** and rerun **review**. The current contents and staged index must both hold the exact correction.
4. Use **Export diff** to save an independently verifiable document. The change contains both before and after text, so use synthetic data only.
5. Choose the `before` restore point, select **Restore snapshot** and confirm. **test** fails again. The new project revision prevents pre-restore writers from silently overwriting the tree.

To test a conflict, edit the same file in two owner tabs. The second save detects a stale revision and preserves the draft. Copy it before using **Discard edit and reload**. **Close view** releases the tab's copy. **Discard project** deletes the service's in-memory project, including its snapshots and receipts. Other browser tabs and exported files keep their own copies. Use a new run name after discard.

## Try the same change on a disposable filesystem

For one saved text edit, expand **Disposable file test** and export a review job. This is a data-only handoff to the [optional Linux CLI](workspaces.md). It includes both versions of that file. Inspect it before granting any real operation.

## Offline CLI

The following commands use the [local build](replay.md#run-a-turn) and require no server. `project run` returns the requested observations and a sorted virtual diff. A failing simulated command has a nonzero `output.exit` in the report. The CLI exits successfully if it ran the script successfully, including deliberate simulated failures.

```sh
mock=target/release/antigem-mock
fixture=examples/project.json
steps=examples/project-steps.json
"$mock" project inspect "$fixture"
"$mock" project run "$fixture" "$steps"
mkdir -m 700 -p .private
(set -C && "$mock" project run "$fixture" "$steps" --diff > .private/change.json)
"$mock" project verify "$fixture" .private/change.json
```

The verifier opens a fresh in-memory tree, checks the exact fixture digest and every preimage, applies both views, and compares their independent root digests. It never writes the files described by the diff. Change any content, mode or fixture without recreating the diff and verification fails. A checksum does not establish an author's identity. CLI scripts use the owner role and can contain up to 256 operations.

## Local project protocol

The owner uses `/control/v1/projects`. GET lists active project keys and metadata. POST accepts one action per request.

| Action | Additional fields |
| --- | --- |
| `example` | None. Returns the synthetic fixture |
| `open` | `key` with numeric `key_id` and string `run`, plus a complete `fixture` object |
| `apply` | `key` and `request` containing an operation from the table below |
| `verify` | `fixture` and `diff` as JSON objects |
| `discard` | `key` and current `expected` revision |

Opening the same key and fixture again returns the current summary. Opening a different fixture at that identity fails. Each instance holds up to 16 active projects and at most 512 active or retired identities. Restarting removes these in-memory identities and project data.

A client POSTs an operation directly to `/tools/v1/project` on the data listener with its test bearer, `x-mock-run` and `x-mock-actor`. A restricted key needs `tools` and no provider restriction. Projects are isolated by test key and run. Actor labels simulate multiple cooperating writers in one credential scope. Use separate credentials to separate untrusted clients. All actors with a project's key can read its accessible files. Only named `writers` may edit them. The actor name `owner` is reserved for the control plane.

| `op` | Inputs and output |
| --- | --- |
| `view` | Summary, visible entries with preimage digests, permissions, snapshots, command names and simulated Git state |
| `stat`, `read` | Supply `path`. Optional read `offset` and `limit` count bytes. Both endpoints of a text slice must be UTF-8 boundaries. A binary read returns a handle and octets |
| `list`, `search` | A directory `path` defaulting to the root, or a literal `query`. Page by `offset` and `limit` up to 128 entries. Follow `next` and inspect `partial` and `skipped`. Search returns counts and the first matching byte per file |
| `command` | `name` must match one of the fixture commands. Inspect `simulated`, `process_started`, revision, tree digests and `output` |
| `status` | Compare working content with the staged index and the staged index with the initial tree |
| `edit` | Unique `id`, project `expected` revision and a typed `change`. Optional `lose_reply: true` simulates HTTP 504 after a successful edit |
| `receipt` | Supply `id` to query the same actor's committed operation |
| `export` | Owner only. Returns `antigem.virtual-diff/v1` |

For example, read the file in a fresh run.

```json
{"op":"read","path":"src/price.ts"}
```

Use the returned `project_revision` and `digest` when patching. The values below are for the unchanged example.

```json
{
  "op":"edit","id":"fix-1","expected":1,
  "change":{
    "kind":"patch","path":"src/price.ts",
    "before":"5540d58dff6d8ded4656fa58e4225bc8f2b6fcf3ebc88e673869224de2c96cd0",
    "old":"a - b","text":"a + b"
  }
}
```

A single atomic edit either commits a complete checked tree or leaves the previous tree intact. If delivery is ambiguous, look up the receipt or retry the exact request and ID. Repeated identical edits return the original receipt, even after rollback. Conflicting reuse is rejected. Do not issue a new ID until you have reconciled the prior operation.

## Changes and protection

| Change kind | Required fields and behavior |
| --- | --- |
| `create` | New `path` and `content`. The parent directory must exist |
| `replace` | File `path`, `before` digest and replacement `content` |
| `patch` | File `path`, `before`, one unique nonempty `old` fragment and replacement `text`. Overlapping matches are rejected |
| `rename` | `path`, `before` and `to`. A directory move checks its entire subtree and cannot move inside itself |
| `remove` | `path` and `before`. A directory must be empty |
| `permissions` | Owner only. `path`, `before` and a complete `mode` with `readable`, `writable` and `available`. Omitted bits default to true |
| `stage` | `path` and `before` for the current entry. Use null for a deletion. Staged parents must exist |
| `stage_all`, `unstage` | Stage all changes using the `work` root as `before`, or reset the index to its initial state |
| `snapshot` | Save working tree and index under a unique `name` |
| `restore`, `drop_snapshot` | Owner only. Use a saved `name`. The built-in `initial` restore point is permanent |

Mode checks include ancestor directories. Read-only, missing and unavailable nodes are different conditions. A fixture command can check `exists`, `contains`, `equals` or `staged` on each path. A staged check requires a changed index entry with no further worktree change. Return values are named static outputs and exit codes. The fixture never interprets a command line.

## Fixture conventions and bounds

Start from [project.json](../examples/project.json). Only relative paths are accepted. Paths permit 16 components, 64 UTF-8 bytes each and 240 bytes total. Backslashes, traversal, empty segments, drive prefixes, trailing dots and control characters are rejected. Choose `exact`, `nfc` or `nfd` Unicode normalization and set `case_sensitive`. The insensitive policy applies Unicode lowercase before normalization. It models a chosen convention without emulating any particular operating system. Text handling supports `lf`, `crlf` or `preserve`.

Use `{"kind":"directory"}`, `{"kind":"text","text":"example"}` or `{"kind":"binary","handle":"badge"}` as content. Binary handles resolve only against the fixture's `blobs` map of immutable octet arrays. The sample uses a six-byte badge. A tree accepts up to 256 entries, 32 KiB per text file and a 256 KiB maximum normalized tree budget. The fixture may set lower limits. Binary data permits 32 handles, 8 KiB per value and 64 KiB combined. Repeated uses count against each tree's byte quota. At most eight named snapshots and 1,024 edit receipts are retained per project. Quota violations leave the revision and tree unchanged.

Revisions start at one. Logical modification timestamps advance by one millisecond for each edit, independent of wall time. Content digests cover the canonical entry, its mode and referenced binary digest, excluding timestamps and operation IDs. A restore keeps its saved content and existing receipts but advances the revision. This makes two runs with identical content and staged state comparable.

Use `bash checks/offline.sh` with the [local prerequisites](replay.md#reproduce-the-linux-gate) to exercise two isolated test keys, concurrent writers, permission changes, the lost-reply path, CLI comparison and rollback. A separate file syscall trace confirms its negative control is visible and that the fixture's marker path does not reach a host file operation.
