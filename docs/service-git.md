# Save a reviewed design in local Git

[Synchronize with a host broker](service-sync.md) · [Portable files](service-files.md) · [Reference](service-reference.md) · [Handoff](service-handoff.md) · [Disposable repository tests](../checks/service_git.py)

Use a Linux server build with Git at `/usr/bin/git`. Choose a trusted, ordinary working tree on a private local filesystem. Git is off unless you select a canonical absolute root at launch. The service profile is loopback only. Keep credentials, private backups and the ready file outside the tree.

```sh
mkdir -m 700 repo projects
antigem-mock services projects init shop
antigem-mock serve --services --require-key --service-storage seeded \
  --service-root "$PWD/projects" --service-project shop \
  --service-git "$PWD/repo" --ready ready.json
```

For an existing app, point `--service-git` at the repository root and add `--git-folder mocks` to own only the listed export paths below that single subfolder. Never grant access to another user's repository. The adapter assumes exclusive control over Git configuration, hooks and directory ownership during an operation. It checks metadata, branch, index, directory identity and selected bytes repeatedly. These checks cannot secure a tree against a hostile local writer with the same OS permissions.

## Make a commit

1. Open Studio with the local credential file. Select **API Studio → Git** and confirm the label, folder and root fingerprint. Choose **Initialize repository** only for a new root. An existing working tree keeps its current branch. **Create branch** starts a new local branch at the displayed commit.
2. Enter `shop` as the source slot to include the saved request and test. Design a shop with **Persistent shop** and activate it separately for the S06 example. Omit the slot when the active project has a different ID. Include synthetic seeds only after reviewing them. An approved script ID adds a disabled source envelope. Another host must review it before use.
3. **Compare export** generates the changes against the current commit. Check changed fields, operation IDs, added and removed files, and **Before** and **After**. Select a subset and stage it to inspect the tree. This creates objects and a private selection. Your normal staging area stays independent.
4. Stage the entire coherent change and check the message, branch, base and tree. **Commit reviewed tree** installs only those files, advances the selected branch by comparison with the reviewed base, then applies those entries to the index. Other staged and unstaged files stay in place. The local author is `AntiGem local operator`. **Discard plan** removes the pending selection. Unreferenced objects follow normal Git retention.
5. Compare again. Identical inputs should have the same manifest digest and zero changes. In another checkout, run `antigem-mock services /absolute/path/to/repo validate design` and check actual test counts. Add the selected subfolder to the parent path for a nested project. To start a clean synthetic shop, use `serve --services --service-root /absolute/path/to/repo --service-project design --service-storage seeded`. A clone without approved seeds starts without those records.

## What travels

The export contains the [M50A](service-files.md) layout in `design/`, including inline workflows, reviewed collection and test objects when selected, a placeholder environment, regenerated reference and contracts, and `antigem-export.json` with SHA-256 per file. A clean checkout starts its portable revision at 1. Reference and handoff regenerate from that screened design. The generator uses an empty comparison base and omits workspace annotations. Preserve individually reviewed notes with a separate handoff download. JavaScript and TypeScript artifacts have a final `.txt` extension. Scripts remain inactive. No action adapter, access grant or private environment accompanies them.

The data option reads declared fixtures, drops hidden columns and excludes runtime writes. Check the resulting rows and validate the export. Never commit production data, logs, tokens, captures, local SQLite, key files or passwords. Only the manifest's allowlisted regular files are managed. Screening is conservative and cannot recognize arbitrary confidential prose. Review content yourself. Keep a private, consistent [database backup](service-data.md) for live rows, receipts, events and recovery. A portable design cannot recover those.

## CLI and MCP

For a status check run this from the launch directory.

```sh
antigem-mock api "$PWD/ready.json" POST /control/v1/service-operators \
  '{"command":"owner","operation":{"action":"git_status"}}'
```

Pass `-` as the final argument to read one JSON envelope from standard input. Use the following operation fields. The corresponding MCP names start with `service_` and accept just the fields.

| Action | Input and result |
| --- | --- |
| `git_status` | Returns the root fingerprint, label, folder, branch, head, 32 first-parent IDs, pending plan and last process receipt. |
| `git_init` | Pass the displayed `root`. Initializes an uninitialized root on main. |
| `git_branch` | Pass `base` and a fresh `branch` with letters, digits, underscores or hyphens. |
| `git_plan` | Pass `options` containing active `expected` revision and optional `slot`, `seeds` and `script`. Check the returned `plan`, `digest`, `paths`, `objects` and `affected` operations. |
| `git_file` | Pass `plan`, relative member `path`, `before` and optional byte `offset`. Follow `next` until null and check SHA-256. |
| `git_stage` | Pass `plan`, selected `paths` and one-line `message`. A new selection replaces the prior review. |
| `git_commit` | Pass the complete stage's `review`. It binds the selection, root, branch, base, export, tree and message. |
| `git_cancel` | Pass `plan` to clear just that proposal. |
| `git_restore` | Pass a listed `commit` and unused project `slot` under the chosen service root. Restores only the verified design into a copy. |

For delegated MCP, grant only the `git` scope with a call count and expiry. Initialize, branch, commit and restore always require a separate host decision. Compare the pending digest with the staged operation before approval. An owner transport with `--projects --write` is trusted and can commit directly. Never expose the owner ready file to an untrusted client.

## Recovery and limits

- An existing staged edit on a managed path, different disk bytes, index lock, branch movement or changed project stops the commit. Preserve the external work, inspect status and compare again. Unsupported config, executable files, links, local hooks, detached HEAD, worktrees with linked metadata and in-progress merges require another trusted checkout. Resolve hook failures with the repository owner.
- If a response is lost, read the receipt or repeat the exact commit within the process. After a restart inspect the branch and `AntiGem-Review` trailer with Git. Restore an unshared commit to a fresh slot and compare before activation. Uncommitted plans live only in memory.
- A filesystem interruption can leave some reviewed files installed or the branch advanced before the index update. Inspect `git status`, `git diff` and `git diff --cached`. Back up both worktree and index first. Retry the same design if the old head remains. If the ref advanced, compare reviewed paths with that commit and reconcile only those index entries. Preserve unrelated edits. Never remove a live lock.
- The adapter accepts standard SHA-1 Git object IDs. Maximum 128 files, 512 KiB each, 6 MiB total, 16 MiB index and a 180-byte single-line message. Git commands have a ten-second limit each. The local adapter never invokes a remote or a checkout script.
