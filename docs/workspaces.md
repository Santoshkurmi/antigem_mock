# Disposable real-file jobs

[Virtual files](projects.md) · [Tool registry](toolbox.md) · [Sample job](../examples/workspace.json) · [Host checks](../checks/workspace.py) · [Isolation requirements](safety.md#real-workspaces)

Use this opt-in CLI profile to test a file replacement on an actual Linux filesystem, compare the bytes read back from the file and restore its initial contents. The project exists only in a new, size-limited tmpfs. Supply a small synthetic JSON fixture. There is no host project argument, shell, compiler, plugin loader, provider connection or HTTP route for executing jobs.

The client is a fixed, isolated test application. The worker runs as a separate confined process. Installing a mock API server still leaves any other application you run responsible for isolating its own tools.

## Review and run

Use an ordinary unprivileged account on the [verified target](#target-and-limits). Prepare the [locked build cache](replay.md#run-a-turn), including optional effects dependencies. The default and minimal builds keep real effects disabled.

```sh
cargo build --offline --locked --release --no-default-features --features effects
mock=target/release/antigem-mock
job=examples/workspace.json
"$mock" workspace probe
"$mock" workspace preview "$job"
```

The probe creates no job. Continue only if it reports `available: true`. Inspect the complete file map, actor, every action, fault, preimage and replacement in the preview. Check the CLI and the selected machine are trusted. If those exact inputs are acceptable, copy `review_digest` from that preview.

```sh
"$mock" workspace run "$job" --grant REVIEW_DIGEST
```

Replace `REVIEW_DIGEST` with the reviewed value. Re-review the document after any edit. The digest binds an explicit local invocation to a particular typed document. It is public, has no standalone authority and provides no publisher authentication. Each invocation creates a new project and a separate execution grant per step. Never auto-approve a file received from someone else.

The sample fixes an arithmetic operator, calls `assert_text` to read the result and restores the file. Look for three independent receipts, `client_accepted: true`, revision 3 and matching initial and final hashes. The assertion checks bytes. It does not invoke a TypeScript compiler or claim a software test passed.

To start from Studio, edit and save a text file in **Virtual files**. Expand **Disposable file test** and select **Export review job**. It exports only the selected change, one initial file, a byte check and a restore. Treat the downloaded file as private. Preview and approve it separately with the CLI. Studio never launches the job.

## Input and runtime model

The `antigem.workspace/v1` document contains a short `id`, an `actor`, a `files` map and `steps`. Use 1–16 simple relative paths, up to four components, with 16 KiB per text value and up to 96 KiB of normalized job JSON. No hidden paths, parent references, absolute paths, links or binary attachments are accepted. Only use synthetic text that passes the same sensitive-value screen as recording packs.

Every step has a unique `id`, `path` and `action`. `replace` updates an existing file using `text`. `assert_text` compares the actual bytes to `text`. `restore` copies that file's initial snapshot back into the tree. Include optional `expected` for the current revision and `before` for the SHA-256 of the exact UTF-8 bytes. Successful writes advance the revision. Successful assertions leave it unchanged. Choose at most 16 steps.

1. A fresh isolated client derives requests from the reviewed plan. The supervisor checks those requests and materializes a new fixture tree.
2. The supervisor binds a grant to the run identifier, plan digest, actor, step, revision, target inode, parent directory and project identity. The grant expires after five monotonic seconds and cannot apply to a later run.
3. The worker opens entries with directory-relative [openat2](https://man7.org/linux/man-pages/man2/openat2.2.html) and checks containment, mount boundaries, link count, permissions and input digest. It saves intent and the proposed file identity before rechecking the grant, handles and content.
4. A [rename exchange](https://man7.org/linux/man-pages/man2/rename.2.html) preserves the old file long enough for a second comparison. The worker syncs the change and creates a separate receipt. Content replacement and receipt creation have distinct failure windows.
5. The supervisor reads the postimage and receipt independently. A separate client instance compares all receipts to the requests. The CLI reports the outcome after the disposable namespace closes.

## Interruption and recovery

Use `--cancel-before STEP_ID` after the grant to stop before a particular step. The report includes only already verified work. Terminating the CLI tears down the disposable job. A worker process can restart inside its surviving sandbox to reconcile the journal. Killing the entire sandbox destroys the files and journal. There is no cross-host or cross-reboot recovery. Keep the reviewed job and an approved report for reproduction.

For fault tests, add a `fault` to the last step of a job ending in `replace`. Recompute and review the preview after each change. All injections target only the created disposable project.

| Fault | Expected observation |
| --- | --- |
| `cancel`, `expire`, `revoke` | Refuse before the approved content replaces the target |
| `swap_file`, `swap_directory`, `read_only` | Reject the changed inode, parent or permission |
| `link`, `hard_link` | Refuse link resolution or a file with more than one name |
| `disk_full` | Fill the limited tmpfs, preserve the reviewed target and report capacity failure |
| `interrupt` | Kill the worker after preparation. Recovery finds the original and records an interrupted step |
| `lost_ack`, `lost_receipt` | Kill after a durable receipt or between file and receipt. Recovery checks the existing journal or exact prepared inode and postimage, with one execution |
| `ambiguous` | A conflicting postimage leaves the step unverified. Inspect the report and never infer success or retry automatically |
| `hold` | Keep the worker waiting for four seconds so an observer can inspect or cancel the job |

Exit 0 means a successful probe, preview or verified run. Exit 1 reports an incomplete or rejected execution. Exit 2 covers unavailable support or invalid input. If confinement fails, the CLI reports virtual mode and a reason. It never silently reruns a job on the host. Use the [separate in-memory project](projects.md) to continue.

## Target and limits

The verified profile uses Linux x86_64, unprivileged user namespaces, [Bubblewrap](https://man.archlinux.org/man/bwrap.1.en), the system glibc loader and root-owned libraries at the paths checked by the launcher. The service account must be able to verify ownership. A nested root-mapped namespace may fail that check. This is an expected refusal. Do not weaken the checks to run on a different host.

The launcher creates separate user, PID, network, mount, IPC, UTS and cgroup namespaces. The root and private process view are read-only. The only writable mount is a 1 MiB private project volume, including its journal. No user home, host filesystem tree, ambient credentials or external interface is provided. The supervisor runs one fixed worker at a time. Leaf processes have a [seccomp allowlist](https://man7.org/linux/man-pages/man2/seccomp.2.html), no socket, process creation or program execution calls, and [resource limits](https://man7.org/linux/man-pages/man2/getrlimit.2.html) of five CPU seconds, 256 MiB address space, 32 descriptors, zero additional processes and zero core file size. The launcher bounds each sandbox exchange to 15 seconds and each worker exchange to six seconds. The supervisor and launcher are trusted components.

Run `bash checks/workspace.sh target/release/antigem-mock` on the selected target with strace available. This independent test observes the live restricted worker, procfs limits, network calls, file exchanges, intent ordering, restored preimages, worker restarts, denial controls and a killed launcher. A nearby host file with the same relative name must remain byte-identical with unchanged inode and timestamp. Re-evaluate the boundary after kernel, runtime, launcher or dependency changes. The measurements apply only to the tested fixed application and worker.
