# 4 · Interactive studio

[Roadmap](../ROADMAP.md) · [Design](../docs/studio.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — A non-programmer turns a live intervention into a replayable regression test.

<a id="m21"></a>

## M21 · SolidJS dashboard and live inspector

After [M20](../phases/03-behavior.md#m20). Expand the first inspector into the [studio](../docs/studio.md). D04 applies to every UI component.

- [x] **M21.1** Build a strict TypeScript and SolidJS application using pnpm, bundled local assets and a typed management client. Provide overview, projects, live sessions, providers, models, test keys, scenarios, agents, runs and settings. Include accessible focus and keyboard navigation.
- [x] **M21.2** Stream redacted metadata with monotonic cursors, explicit gaps and resumable subscriptions. Use fine-grained signals and bounded virtual lists, on-demand details, full-text opt-in only for synthetic data, filter chips, pause display and copy-safe exports.
- [x] **M21.3** Show raw versus normalized request, matched conditions, state diff, response timeline, usage, child events and faults. Separate read-only inspection from privileged controls. Treat all displayed content as untrusted.
- [x] **M21.T** Run D04 dependency and bundle checks, offline startup, reconnect beyond retention, hostile text, denied control, large run scrolling, keyboard, narrow screen, dark mode and reduced motion.
- [x] **M21.E** Demonstrate browsing a long trace without retaining every event. Fall back to the CLI and minimal inspector if the dashboard is unavailable.

<a id="m22"></a>

## M22 · Provider, account and model editors

After [M21](../phases/04-studio.md#m21). Let users create a working profile without hand-editing a document.

- [x] **M22.1** Build guided profile selection, native or compatible base URLs, version fields and model capability forms. Add bulk import with review, duplicate, compare, search, filter, disable and rollback. Show SDK snippets with test placeholders only.
- [x] **M22.2** Edit scopes, quota windows, pricing tables, overrides, account failures and key rotation. Mask generated credentials after initial handoff. Explain which policy wins at request time.
- [x] **M22.3** Preview discovery and a sample request as a selected test identity. Separate unsaved edits from an active revision. Use conditional updates and provide conflict comparison when two editors save.
- [x] **M22.T** Create a custom model, hide it from one account, rotate the other key, simulate quota exhaustion, import invalid pricing, resolve conflicting saves and roll back. Verify no key persists in history or snippets.
- [x] **M22.E** A saved profile must work over the actual local API. Restore the prior revision without moving in-flight turns.

<a id="m23"></a>

## M23 · Human response studio

After [M22](../phases/04-studio.md#m22). Allow a person to act as the provider on selected requests.

- [x] **M23.1** Implement automatic, manual and hybrid queues. Show safe request context, scoped ownership, claim lease, countdown, one-time resolution token and client cancellation. Offer hold, accept suggestion, decline, edit, timeout and release.
- [x] **M23.2** Compose text, JSON, synthetic thinking, usage, calls from offered schemas, arbitrary native fields and faults. Preview exact events, send a chunk, play, pause or end. Show which edits still affect unsent output.
- [x] **M23.3** Convert manual decisions into replay actions or parameterized rules after review and redaction. Make manual timeouts explicit in unattended runs. Keep all human choices attributable without recording personal identifiers.
- [x] **M23.T** Test two operators racing, stale claim, browser reload, client timeout, partial stream editing, bad tool argument, hybrid miss, unanswered CI request and recording followed by offline replay.
- [x] **M23.E** Verify one final disposition and no silent auto-resolve on operator loss. Allow return to automatic rules at the next eligible request.

<a id="m24"></a>

## M24 · Rule builder and generation controls

After [M23](../phases/04-studio.md#m23). Expose the [scenario contract](../docs/scenarios.md) visually.

- [x] **M24.1** Build condition groups, typed field picker, message history browser, safe JSON path preview, captures, reusable templates, default action, weighted alternatives, state guards and distribution preview. Highlight rule order and unreachable cases.
- [x] **M24.2** Provide loop controls with units, predicted sizes, nested expansion warnings, generation speed, context-window profiles and sampled previews at start, middle and end. Prevent accidental full expansion on the UI thread.
- [x] **M24.3** Synchronize form, JSON and YAML using one versioned document. Preserve unknown supported extension fields or request read-only fallback. Show per-field diagnostics, undo, redo, draft diff and non-mutating evaluation against sample calls.
- [x] **M24.T** Round-trip all four [design examples](../docs/scenarios.md#examples), compare document semantics with synthetic tool observers for features awaiting M29, test a zero-weight branch, invalid path, huge preview, undo, reload conflict and deterministic dry-run.
- [x] **M24.E** An author can explain and fix a missed match. Preserve the last valid revision and offer raw editing for unsupported visual nodes.

<a id="m25"></a>

## M25 · Visual scenario and conversation graph

After [M24](../phases/04-studio.md#m24). Construct an agent workflow without code.

- [x] **M25.1** Implement SolidJS node views and framework-independent layout. Include request, condition, choose, reply, wait, manual, loop, tool, parallel branch, join, assert, timeout, jump, subflow and end nodes. Make equivalent editing available through a keyboard-accessible outline.
- [x] **M25.2** Validate input types, links, unreachable states, overlapping choices, recursion, unbounded cycles, missing joins, exhausted budgets and dead ends. Keep layout separate from behavior. Show branch coverage on a replay.
- [x] **M25.3** Support reusable subgraphs, typed ports, parameter binding, breakpoints, single step, undo, run from checkpoint, fork and compare. Detect concurrent editor conflicts. Keep stable IDs on copy and paste by remapping references.
- [x] **M25.T** Build a two-actor join and a bounded file-repair loop with fixture events, export, re-import, rearrange and replay. Use real actor scheduling in M32. Delete a referenced node, omit a timeout and try an infinite cycle. Check D04, focus and keyboard operation.
- [x] **M25.E** Confirm layout-only edits preserve the execution digest. Recover by switching to outline or source view with the original document intact.

<a id="m26"></a>

## M26 · Streaming timeline editor

After [M25](../phases/04-studio.md#m25). Make transport and logical events individually inspectable.

- [x] **M26.1** Render linked lanes for headers, reasoning, text, calls, usage, heartbeat, fault, cancellation and network writes. Show planned versus observed time, units and a bounded window with zoom, keyboard movement and accessible labels.
- [x] **M26.2** Provide drag, numeric delay, group, split, duplicate, drop, jitter, slow playback and disconnect controls. Keep validated mode separate from deliberate protocol violations. Lock sent events and label simulated transport limits.
- [x] **M26.3** Preview provider-native bytes, reconstructed client output and truncation points. Add cursor bookmarks, seek by marker, sample long output and compare two traces with stable IDs.
- [x] **M26.T** Check reordering, zero-delay ties, partial tool data, split Unicode, usage after stop, cancellation, long-sample rendering and edits during playback. Verify timeline export reproduces planned events.
- [x] **M26.E** A user can reproduce a damaged stream and restore a valid schedule. Disable byte editing for unsupported transports.

<a id="m27"></a>

## M27 · Recording, replay and portable packs

After [M26](../phases/04-studio.md#m26). Turn a single safe interaction into a regression.

- [x] **M27.1** Capture local synthetic interactions by explicit policy. Import user-provided recordings offline. Filter headers, query values, bodies, files and derived expressions before persistence. Show a redaction preview and block export of unresolved sensitive data.
- [x] **M27.2** Define a versioned archive with manifest, source attribution, declared capabilities, checksums, rules, artifacts, dependency pins and expected results. Reject absolute paths, symlinks, expansion bombs, invalid hashes, unsupported versions and executable content by default.
- [x] **M27.3** Provide trace-to-rule extraction, replace volatile IDs consistently, compare responses, choose a replay fidelity, branch from a step and minimize a failing sequence. Permit read-only inspection when replay requirements are absent.
- [x] **M27.T** Round-trip a sanitized pack on a second offline host, force a digest mismatch, missing artifact, stale version and secret sentinel. Confirm imported data cannot enable live traffic or local effects.
- [x] **M27.E** Publish a small synthetic sample pack and migration recipe. Quarantine failed imports and leave active state unchanged.
