# 11 · Documentation, Git and qualification

[Roadmap](../ROADMAP.md) · [Design and cases](../docs/service-scenarios.md) · [Common checks](../docs/verification.md#service-regressions) · [Progress](../progress.md)

**Milestone outcome** — Clone, operate, document and share a reproducible project under scoped control.

Every phase requires the preceding phase's verified evidence, [operator MCP parity](../docs/service-scenarios.md#ai-and-human-control), the relevant [case matrix](../docs/service-scenarios.md#cases) and cumulative checks. Record target-specific exclusions. Never infer live authorization from a test fixture.

<a id="m59"></a>

## M59 · Living API reference

After [M58](../phases/10-protocols.md#m58). Generate documentation from the exact active design.

- [x] **M59.1** Produce versioned reference pages for services, operations, headers, parameters, media, examples, identity, validation, errors, socket events, limits, retries and side effects. Link fields to rules and relationships.
- [x] **M59.2** Export declared OpenAPI, JSON Schema and AsyncAPI subsets with stable operation IDs, local references, provenance and loss reports. Preserve nonrepresentable workflow behavior in linked material.
- [x] **M59.3** Provide searchable offline HTML and Markdown, printable PDF and an interactive try panel bound to an isolated local fork. Expose the same generated resources through MCP.
- [x] **M59.T** Validate exports with independent readers. Change one constraint, remove a field, include hostile text, deny an unauthorized try request and interrupt generation. Check links, rendered pages, accessibility and absence of secret material.
- [x] **M59.E** Pin generator and source revisions. Restore an earlier reference set and show when generated pages are stale.

<a id="m60"></a>

## M60 · Production implementation handoff

After [M59](../phases/11-collaboration.md#m59). Give developers and coding assistants a testable specification.

- [x] **M60.1** Generate relationship diagrams, workflow and sequence diagrams, state transitions, invariants, transaction boundaries, timing rules, examples, unsupported behavior and integration checklists.
- [x] **M60.2** Produce TypeScript types, portable request collections, contract tests and sample client calls. Separate simulator controls and fixture identities from the public application contract.
- [x] **M60.3** Add change impact, dependency navigation, compatibility notes and a machine-readable handoff bundle with operation-to-test traceability. Preserve authored annotations across regeneration.
- [x] **M60.T** Have an independent fixture client implement a sample interaction from the bundle. Detect a wrong field type, missing failure path, changed default and stale artifact. Interrupt packaging and resume from a verified revision.
- [x] **M60.E** Record omissions and a reproducible build recipe. Restore an earlier bundle and avoid making production-readiness claims from simulation results.

<a id="m61"></a>

## M61 · Project export and local Git

After [M60](../phases/11-collaboration.md#m60). Version the whole portable design as a coherent change.

- [x] **M61.1** Integrate the M50A layout with standalone and nested repositories. Show status, file and semantic diffs, staged content, branch, selected root and affected operations. Support an existing repository without taking over unrelated files.
- [x] **M61.2** Package workflows, collections, environment templates, contracts, generated docs, optional reviewed source and approved synthetic seeds. Deny private data, executable hooks, path escapes, credentials, local grants and live database files. Scan actual selected bytes.
- [x] **M61.3** Support explicit initialize, branch, stage selected paths, commit, inspect history and restore to a copy via human or delegated controls. Bind approval to tree, base and message. Preserve original index and unrelated changes.
- [x] **M61.T** Use disposable repositories for a clean clone, a nested app, conflicting staged edits, secret marker, symlink, failed hook and lost commit response. Reconstruct S06 from the exported tree without copying a working database.
- [x] **M61.E** Compare two exports for deterministic content. Demonstrate recovery of an unshared commit and preservation of unrelated work. Document private backup versus portable seed export.

<a id="m62"></a>

## M62 · GitHub storage and synchronization

After [M61](../phases/11-collaboration.md#m61). Let users keep projects in their own repository.

- [x] **M62.1** Add explicit remote selection, existing GitHub repo or separately approved creation, account and branch display, private default for new repositories, credential broker and scoped host grants. No cloud account required for local work.
- [x] **M62.2** Support clone, fetch, reviewed pull, fast-forward push and independent remote-tip confirmation. Bind grants to the exact repository, ref and reviewed commit. Treat protected branches, authentication errors, cancellation and offline work as recoverable.
- [x] **M62.3** Expose synchronization through Studio, CLI and MCP. Provide object-level conflict views for schemas, workflows and collections, safe fork or branch resolution and a fresh review after divergence. Never force push or auto-execute a checkout.
- [x] **M62.T** Run S12 and S13 against a disposable local bare remote and simulated GitHub API. Exercise wrong destination, stale grant, concurrent writers, non-fast-forward, interrupted push and lost acknowledgment. Separate any expressly authorized live GitHub evidence.
- [x] **M62.E** Record exactly which transports were verified. Confirm a second clean clone can run the suite and regenerate docs. Disconnect the remote and revoke credentials while preserving the local project.

<a id="m63"></a>

## M63 · MCP management coverage and AI iteration

After [M62](../phases/11-collaboration.md#m62). Prove every supported workflow is available to a delegated assistant.

- [x] **M63.1** Generate a complete operation inventory from all modules. Compare UI, CLI and management MCP by capability, input, output, errors, concurrency and effects. Close parity gaps including jobs, approvals, replay, export and Git operations.
- [x] **M63.2** Provide task-oriented discovery, bounded context resources, atomic batch edits, progress, cancellation, retry receipts, resumable sessions, impact analysis and least-privilege role presets. Keep destructive and external grants host-controlled.
- [x] **M63.3** Build an offline scripted agent journey from an empty project to tested backend, revised validation, docs, shared commit and clean restore. Include a second agent, owner intervention and explicit revocation.
- [x] **M63.T** Run S13 and the full inventory with an independent pinned MCP client. Detect a missing tool, malicious data instructions, expired capability, stale version, duplicate operation, lost reply and disconnect during a job. Compare with human results.
- [x] **M63.E** Publish the coverage denominator, measured interaction costs, exclusions and recovery guide. Revoke management access and prove the simulated peer remains isolated.

<a id="m64"></a>

## M64 · Starter projects and onboarding

After [M63](../phases/11-collaboration.md#m63). Make a first useful backend possible without reading the entire manual.

- [x] **M64.1** Ship reviewed synthetic starters for a form-based inventory app, authenticated shop, chat, media processing, SaaS permissions, simulated ledger and device telemetry. Include data, collections, tests and expected outputs.
- [x] **M64.2** Create guided first-run flows for humans and assistants, keyboard and small-screen support, offline troubleshooting, storage location and recovery guidance. Keep the initial AI chat workflow available.
- [x] **M64.3** Provide cloneable examples of a no-code flow, optional script and fixture-only external action. Label required features, resource budgets and any unavailable target clearly.
- [x] **M64.T** Start from a fresh profile without external credentials. Complete a POST, restart, fetch, run a collection and generate docs. Reject unsupported features, abandon a wizard and resume without losing an existing project.
- [x] **M64.E** Observe independent walkthroughs, verify provenance, links and D04. Restore the prior onboarding path without modifying saved work.

<a id="m65"></a>

## M65 · Isolation, privacy and failure audit

After [M64](../phases/11-collaboration.md#m64). Verify every newly introduced boundary before distribution.

- [x] **M65.1** Map listeners, tenants, secrets, uploads, storage, scripts, workers, MCP, outbound clients, documentation, backups and Git operations to enforceable host policies and independent denial probes.
- [x] **M65.2** Exercise quota limits, parser failures, permission revocation, partial migrations, corruption, disk exhaustion, abnormal shutdown, child cleanup and restoration. Audit retained and exported bytes including generated examples.
- [x] **M65.3** Review licenses, dependency provenance, minimal builds, shipped assets, update behavior, unsafe defaults and unsupported hosts. Produce a per-feature withdrawal procedure.
- [x] **M65.T** Run V01–V12, S01–S14 and affected L workloads on pinned targets. Include negative controls for observer failure, secret leakage, unexpected destinations, duplicate effects and a missed permission check.
- [x] **M65.E** Record each host boundary and unresolved risk. Disable any unverified live capability, recover a clean project and keep mandatory failures open.

<a id="m66"></a>

## M66 · Independent client and performance qualification

After [M65](../phases/11-collaboration.md#m65). Measure supported combinations under realistic pressure.

- [x] **M66.1** Freeze protocol profiles, client versions, operating systems, storage modes, datasets, resource budgets, latency targets and test durations before running. Separate raw, SDK, browser, MCP and live evidence.
- [x] **M66.2** Run independent readers and senders, concurrent projects, socket fan-out, sustained CRUD, large data, background jobs and agent operations. Measure service, storage, UI and client costs separately.
- [x] **M66.3** Repeat after restart, migration, downgrade rehearsal, disabled optional features and clean clone. Compare reports by digest and preserve the first divergence and failed inputs.
- [x] **M66.T** Run all required V, S and L cases for the candidate with measurement and observer passes. Verify the declared workload counts, fairness, bounded memory, cancellation and stable post-run resources. Detect a deliberately incomplete run.
- [x] **M66.E** Publish exact limits and unsupported combinations. Restore previous profiles and invalidate claims affected by regressions.

<a id="m67"></a>

## M67 · Portable delivery and release review

After [M66](../phases/11-collaboration.md#m66). Review the expanded product against its exact packaged artifacts.

- [ ] **M67.1** Build authorized minimal and full artifacts with the embedded handbook, examples, notices, schemas and migration guides. Pin versions, target support, inputs and digests. Keep the prior release available for recovery.
- [ ] **M67.2** Verify fresh setup, private storage, offline operation, upgrade, backup, import, project cloning, management tools and rollback against the exact candidate. Reconcile UI and CLI help with tested capabilities.
- [ ] **M67.3** Review the candidate with a complete requirement-to-evidence index. Record release, hold or withdrawal per target, unresolved issues, recovery owner, support window and follow-up queue.
- [ ] **M67.T** Repeat mandatory offline, integration, independent client, security and long-run gates on the candidate. Include a broken archive, interrupted upgrade and restoration into a copy. Require zero unreviewed network activity or unintended effects.
- [ ] **M67.E** Record the target decision and preserve verified evidence. Keep publication, signing, tagging and installation separate from the authorized source commit and push.
