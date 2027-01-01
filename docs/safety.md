# Isolation, privacy and effects

[Architecture](architecture.md) · [Agent environments](agents.md) · [Release checks](verification.md)

The [Linux boundary review](boundary-review.md) and [service audit](service-boundaries.md) map these controls to implementation, tests and recovery procedures.

Treat the request, client, operator, imported pack, extension, tool worker, local inference process and stored trace as separate trust domains. A scenario may describe a failure or request an action. Only the trusted host can grant a capability.

## Named service actions

[External actions](service-actions.md) use a separate opt-in host file and one-use grants. They have no access to the disposable workspace supervisor. Only the five pinned read-only programs in the Linux command profile can execute. Preflight and confinement failures stop the operation. No project import can register a live adapter. An uncertain delivery needs a separate observation before reconciliation.

## Optional development client

The [approved target client](client-targets.md) requires an explicit private host configuration. Development profiles additionally require the matching build feature and startup opt-in. They never extend the simulator routing table. An operator can request access. The trusted host controls approval, retention and revocation. A project cannot add a target. Keep connection details and credentials outside every portable project.

## Release maintenance

The standalone release has a [separate update client](updates.md). It contacts GitHub for release metadata at interactive startup or when starting the demo. Automatic installation is opt-in. Set `ANTIGEM_NO_UPDATE=1` before launching for a fully offline session. Developer builds begin with automatic checks off. The owner can request a check from Settings unless updates are disabled by the environment. Keep the independent network boundary for tests and untrusted clients in place.

## Personal computers and phones

On a trusted personal machine the local Studio browser gets a temporary owner session from the control port. The request must come from the Studio origin, use the expected Host and send the Studio header and same-origin browser metadata. These checks limit access from other websites. A local process can reproduce those headers. For a shared computer or an untrusted local client, start with `--require-key` and keep the session files private. [Lock and viewer behavior](dashboard.md#connect-without-sharing-the-owner-key)

The optional `--host 0.0.0.0` setting is for [testing a phone](user_guide.md#use-a-phone-on-the-same-wi-fi). It binds the data port on every IPv4 interface and accepts loopback, private and link-local peers. On the LAN only the AI provider paths and `/health` are available. Use a trusted network, a firewall scoped to the phone and short-lived, model-limited test keys. HTTP is unencrypted. Avoid public networks, port forwarding and real conversations.

## Profiles

| Profile | Enabled | Excluded by default |
| --- | --- | --- |
| Offline CI | Fresh run, assigned loopback ports or in-memory peers, fake credentials, synthetic fixtures, virtual tools | External network, implicit proxy or DNS fallback, personal directories, human waits without deadlines |
| Local studio | Same data boundary plus authenticated owner controls and opt-in local storage | Shared network listener, external assets, silent body capture and privileged imports |
| Disposable effects | Explicitly granted bounded operations inside one isolated project | User checkout, ambient tools, unconfined clients, system credentials and arbitrary commands |
| Optional inference | Explicit local destination through a separately enabled companion | Fallback on a miss, inherited login, automatic upstream recording and live inference in ordinary CI |

For other developers prefer a per-user local instance or portable pack. Treat a future shared server as a separate reviewed deployment with tenant isolation, transport protection, rate limits, authentication, secret rotation and administrative controls. Do not expose a default loopback server publicly.

## Default controls and tests

| Boundary | Control | Evidence of refusal |
| --- | --- | --- |
| Network | Pin numeric local endpoints and allowed peer identities. Reject remote references, proxy inheritance and redirects. Test in an independently isolated environment. | Unknown route, external artifact, callback and extension requests never leave the allowed set. Record attempts even if blocked. |
| Control and data | Distinct authorities, scoped owner sessions, short-lived claims, expected Host, origin checks, restricted CORS, anti-forgery protection for mutations | A model key cannot export, edit or answer another user's request. A stale claim cannot send output. |
| Content | Escape logs, HTML, Markdown and filenames. No active content, remote previews or implicit URL reads. Validate allowed media separately. | A synthetic marker cannot execute in a dashboard, report or error view. |
| Identity | Generate local test credentials, scope by account, operation and model. Redact authorization, cookies, query keys, token responses and derived fields before persistence. | No credential sentinel in diagnostics, files, URLs shown to users, shell examples or trace exports. |
| Resource exhaustion | Per-user and shared caps for bytes, expansion, recursion, queue length, sessions, disk, CPU, clock and wall time. Apply before allocation. | Nested loop, slow reader, compressed upload and idle session end with bounded costs and explicit diagnostics. |
| Imported data | Manifest review, bounded entry and byte counts, checksums, canonical paths, no executable auto-load, local schema references only | Unknown version, conflicting path, links, damaged content or missing required artifact cannot mutate an active run. |
| Tool authority | Credentials belong to the host. Separate proposal, grant, execution and observation. Prevent permission escalation through delegated jobs and replay. | A different actor, changed argument, stale revision or revoked grant cannot reuse permission. |

Follow revision-specific [MCP security guidance](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices) when implementing MCP. A container with [no networking](https://docs.docker.com/engine/network/drivers/none/) is one possible network boundary. Separately review filesystem, process, credentials and local peer communication on each target.

## Real workspaces

The [implemented Linux profile](workspaces.md#target-and-limits) accepts only a reviewed synthetic job and an isolated fixed client. The server cannot launch it.

1. Use a newly created project from a reviewed synthetic fixture. Put an isolated client and worker in a dedicated execution environment with only the test service and necessary scratch storage. No user home, cloud metadata, unrelated mounts, agent plugins, sockets or existing sessions.
2. Verify confinement independently on the actual platform. A temporary directory alone cannot confine a process. If the boundary cannot be established, disable real effects and offer the virtual project.
3. Bind the grant to the run, actor, operation, exact arguments, target identity, accepted preimage and expiry. Resolve paths within the granted root with handle-based containment and recheck before mutation. Reject links and ambiguous target revisions.
4. Journal intent, execute within quotas, then record receipt and observed postimage. An interrupted operation with unknown outcome requires reconciliation. Retry only a known-safe operation. Do not rerun real effects from a recording.
5. Cancel and reap children, revoke handles and inspect remaining state. Destroy disposable material after the selected retention period. Preserve a private, content-free failure record if cleanup fails. Demonstrate no off-target effects with an independent observer.

## Trace privacy

Metadata-only inspection is the default. Retain IDs, timings, sizes, safe route labels and outcome classes. Full replay of arbitrary private content is impossible from metadata alone. For authorized synthetic sessions, opt into bounded storage of selected bodies and artifacts. Screen copies, logs, traces, generated snippets, errors and exports independently. Replace related volatile identifiers consistently. Secret-derived values need the same protection as their inputs.

Studio checks download names and serialized files for common credential patterns and private test markers. It also checks joined application bytes on timeline exports. If a download is blocked, remove the flagged input or regenerate the draft from synthetic data. Edits stay available. This screen can reject harmless examples and miss unfamiliar encodings. Review content before copying, recording or sharing it. A browser download can outlive a server reset.

See [Replay packs](packs.md) for the implemented logical text profile, quotas and purge procedure. Import only recordings the user supplies or local synthetic sessions. Give the owner a field-level preview of removed and retained data and a local delete operation. A redacted pack that no longer satisfies a rule needs reviewed synthetic substitution or a replay warning. No telemetry, automatic online updates, public uploads or recording against a paid endpoint in the core design.

A release is blocked for an affected surface when tests find unauthorized access, unexplained network attempts, data loss, undisclosed sensitive content, unbounded expansion or a duplicate effect. Withdraw the capability until the affected tests and regressions pass again.
