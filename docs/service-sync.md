# Synchronize a project through a GitHub broker

[Local Git](service-git.md) · [Host adapter](../support/github_broker.py) · [Two writers](../checks/service_sync.py) · [MCP walkthrough](../checks/mcp-client/share.mjs)

The tested transport is Linux Git smart HTTP through a private IPv4 loopback broker. Qualification uses a real disposable bare repository, a simulated GitHub account and repository API, and no live account. The simulator has no direct GitHub project login. A host supplies the authenticated upstream transport. Keep this integration disabled on machines without that broker. Local Git, model tests and Studio continue to work without an account.

## Prepare the host

Use a trusted host account with exclusive access to its private directory and broker process. Keep automatic updates off during isolated work with `ANTIGEM_NO_UPDATE=1`. Keep the launch profile, ready file, project storage and test credentials out of the working tree.

For a disposable rehearsal from the repository root, start the following in a terminal and leave it running. Use a new private directory for each attempt.

```sh
mkdir -m 700 rehearsal
python3 -B checks/github_fixture.py "$PWD/rehearsal"
```

The printed profile path points at a loopback-only simulated account. The fixture creates a private empty bare repository under that same directory. Press Enter after disconnecting to stop it. In a second terminal use a server build with Studio and Git at `/usr/bin/git`.

```sh
mkdir -m 700 rehearsal/checkout rehearsal/projects
antigem-mock services rehearsal/projects init shop
antigem-mock serve --services --service-storage seeded --require-key \
  --service-root "$PWD/rehearsal/projects" --service-project shop \
  --service-git "$PWD/rehearsal/checkout" \
  --github-broker "$PWD/rehearsal/broker.json" --ready rehearsal/ready.json
```

Open **API Studio → Git**. Initialize the selected checkout and [make a local commit](service-git.md) with source slot `shop`. Keep the working tree clean during transfer. A nested app uses the same selected folder on both sides. Its unrelated history must already be present at the destination. For a new remote use a dedicated portable repository. User names, repository names and branch names in this profile use letters, digits, underscore and hyphen. The broker accepts up to 16 preselected branches.

## Review and transfer

1. Check the displayed account and repository. Choose **main** and **Select destination**. Selection alone makes no remote request.
2. **Fetch remote** checks repository metadata and reads the ref independently from Git. It can download inert Git objects. It never checks out a branch, runs scripts or activates a project. Inspect the local and remote IDs, per-object changes, file hashes and base, local and remote pages.
3. For a missing repository, the host must allow creation under its own account. **Review create** and **Create private repository** are a separate decision. Fetch again before pushing. Creation never publishes the pending design.
4. **Review push** validates every new commit, its changed paths, checksums, design, regenerated artifacts and saved tests. Review the branch, visibility, previous tip, commit IDs and subjects. Cancel at this point or use **Push commit** within two minutes. A successful receipt shows the independently observed tip.
5. Start another empty, initialized working tree with its own private broker profile. **Review clone** imports the verified history into the empty branch. **Review pull** advances an existing branch only by fast-forward. Both leave the running service alone. Validate the saved cases with `antigem-mock services /absolute/checkout validate design`. Review the copy in isolation before explicitly activating it.
6. **Disconnect and revoke** disables this instance, forgets its pending review, asks the host to revoke the profile and expires outstanding transfer permits. Verify the revocation status. Edit or restore the local project independently. A new session needs a fresh host grant.

Only a linear range of up to 16 export commits is admitted at once. Commits must use the local export identity and review trailer. Arbitrary files, extra parents, stale outputs, untracked live data and changes outside the selected subfolder cannot be transferred as part of that range. In particular, editing a generated file manually invalidates the export. A trailer by itself grants no permission. Inert source still needs an independent review before use. The host and simulator both check the destination and branch. The host must enforce non-fast-forward and policy rejection at the receiving service.

## Handle a conflict or interruption

| Observation | Recovery |
| --- | --- |
| Offline or authentication expired | Keep working locally. Renew the host grant, check the account and fetch again. No automatic fallback or retry. |
| Branch protected or both writers advanced | Preserve both heads. Inspect each conflicting schema, workflow and collection. Select a permitted new branch and review its full range. Alternatively resolve the design in a fresh copy based on the current destination. No forced push or automatic merge is offered. |
| Moved branch, changed visibility or expired review | Discard an outstanding plan, then fetch and review the new destination and local commit together. |
| Acknowledgment lost | Check the receipt and both tips. Repeating a completed review returns the stored receipt. If confirmation failed, fetch again. Compare before proposing any new effect. A confirmed matching tip shows the resulting state, independent of who completed the update. |
| Disconnection during revocation | Check the disabled and revoked fields separately. Revoke at the host if it is unavailable and destroy the private profile after shutdown. Local commits remain. |
| Interrupted import | Inspect the branch and managed index paths as in [local recovery](service-git.md#recovery-and-limits). Preserve uncommitted work and use a new copy when uncertain. |

## Operator commands

Use the [owner envelope](service-git.md#cli-and-mcp). Stdio MCP uses `service_` before each action. Owner MCP needs `--sync` and additionally `--write` for changes or fetches. Existing `--projects` grants do not publish. Named assistants require the separate `sync` scope. Selection, applying a review and disconnection always require a host decision. Compare the proposed digest with the **Git** panel before approving it.

| Action | Fields |
| --- | --- |
| `sync_status` | Read the profile summary, selected branch, observed comparison, pending review, last receipt and revocation indicators. |
| `sync_select` | Exact `repository` and `branch` from the profile. |
| `sync_fetch` | Fetch the selected destination and return `observed.fetch`. |
| `sync_file` | Use `fetch`, `path`, `side` of base, local or remote, and optional byte `offset`. Follow the next page until complete. |
| `sync_prepare` | Provide `fetch` and `direction` of create, clone, pull or push. |
| `sync_apply`, `sync_cancel` | Pass the one pending `review` value. A failed application consumes the review. |
| `sync_disconnect` | Revoke at the host and close this session. |

## Host integration contract

The optional [Python host adapter](../support/github_broker.py) is separate from the single Rust executable. Instantiate `Broker(request, account, repository, branches, revoke)`. Use its `issue(path, create=False, push=False)` method to write a private profile outside the checkout. Run `serve_forever()` on the host. The broker holds the capability table and calls the optional host revocation function. Use a dedicated broker per account and a short-lived host session. Do not expose a loopback broker on a shared or untrusted machine.

The injected callable accepts method, exact hostname, path, headers and bytes. It returns numeric status, MIME type and bounded bytes. The [independent fixture](../checks/github_fixture.py) demonstrates the interface using in-process synthetic API responses and a real Git backend. A separately authorized upstream must authenticate at the host, enforce its allowlist, TLS, time and size limits, disallow redirects, and keep private credentials out of logs and the simulator. No upstream implementation or live interoperability is certified here.

The adapter requests the authenticated account, repository and selected branch through the GitHub REST interface and only permits private creation under the approved account. It issues 15-second transfer permits for smart HTTP v0 at the exact repository. A push contains one command naming the approved old ID, new ID and branch. The adapter rechecks state before forwarding. Fetch requests are limited to the approved tip. The adapter accepts at most 16 MiB per Git exchange. Git child commands have a ten-second deadline. A real host also needs repository-level read authorization for metadata and advertised refs. Treat even unreachable objects from a fetch as untrusted.
