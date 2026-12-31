# Studio design

[Interactive phases](../phases/04-studio.md) · [Owner decision D04](../DECISIONS.md#owner-direction) · [Runtime](architecture.md) · [Scenario semantics](scenarios.md)

For the hands-on tour, start `antigem-mock ui` and follow [the illustrated guide](user_guide.md#make-your-first-model). The personal session opens **Requests** with a ready-to-send chat. **Providers** can prepare a base URL for a [phone](user_guide.md#use-a-phone-on-the-same-wi-fi). Use `--require-key` for a shared workstation.

## Reports

[Run a suite](runner.md#studio-and-local-management), bookmark a case, compare reports, reduce failures and export a local report in Test runner.

## Custom endpoints

[Design a data route](custom-apis.md) with path, query and body mappings, review its response records and activate the revision explicitly.

## Frontend contract

**SolidJS, strict TypeScript and pnpm throughout. Never use React.** Follow the [SolidJS TypeScript guide](https://docs.solidjs.com/guides/typescript/) for the pinned version. This includes the small inspector in M06, node views, forms, reports, examples and embedded widgets. Retain native HTML controls for familiar interactions. Bundle styles, fonts and scripts locally. The Rust binary can serve the compiled assets with no frontend runtime installation on the user's machine.

| Need | Proposed approach | Acceptance check |
| --- | --- | --- |
| Build | Vite and the [Solid plugin](https://github.com/solidjs/solid-vite-plugin) with a locked dependency graph | Offline production build, no external asset requests and no runtime compiler |
| State | Solid signals and stores keyed by run, request and visible window. Batch event updates and clean up subscriptions on disposal | One token arriving updates only interested views. Switching projects releases old listeners |
| History | Cursor-paged traces with bounded DOM. Evaluate [TanStack Solid Virtual](https://tanstack.com/virtual/latest/docs/framework/solid/solid-virtual) | Seek directly to the final turn, keep selected rows stable and recover from eviction |
| Graph | Solid HTML nodes with SVG edges, keyboard-accessible outline and optional [ELK layout](https://github.com/kieler/elkjs) in a worker | Moving a node leaves the scenario digest unchanged. Undo and paste preserve references |
| Timeline | Solid controls, SVG markers and windowed canvas for dense byte ranges. Provide an equivalent event table | Operate without dragging and zoom without reloading the run |
| Source | Framework-independent editor with a plain-text fallback. Use typed schema paths and background validation | Unknown fields survive a safe round-trip or the editor switches to read-only |
| Quality | Unit tests, browser automation and manual accessibility checks against the production bundle | Keyboard only, screen reader labels, reduced motion, zoom, dark and light layouts, narrow widths and slow hosts |

Only the framework and language are owner-selected. Validate libraries, licenses, sizes and dependencies before adoption. At every UI gate inspect the manifest, pnpm resolution graph and emitted chunks. Reject packages that require the excluded UI stack, compatibility shims or embedded applications relying on it. Verify independent CLI startup without dashboard assets.

[Current dashboard and keyboard guide](dashboard.md) · [Connect a read-only observer](dashboard.md#watch-a-long-client-run)

## Primary navigation

Use the [Studio build](preview.md#start) and the control URL for this instance. The owner sees three groups in the [navigation list](../studio/src/sections.tsx).

| Group | Views |
| --- | --- |
| Monitor | Overview, Requests, Manual queue, Sessions, Stream timeline, Runs, Test runner |
| Configure | Providers, Models, Test keys, Scenarios, Workflows, Tool registry, MCP peer, Custom APIs, Agents |
| Workspace | Virtual files, Replay packs, Projects, Settings |

A viewer or sample session has Overview and Requests only. The header shows the project and revision, access level and compact inspector. Live sessions also show the clock. **Pause** in Requests stops display refresh. **Pause clock** in Settings changes simulated provider time. **Lock** clears this tab's credentials and view. Use the [owner shutdown endpoint or terminal](server.md#start-and-stop-on-linux) to stop the server.

For a task walkthrough use [profile editing](profiles.md), the [manual queue](manual.md), [scenario authoring](authoring.md) or [long conversations](conversations.md). See the [keyboard guide](dashboard.md#keyboard-and-layout) for list navigation.

## Design goals for future iterations

The following sketches describe interaction goals. Use the linked task guides above for currently available controls.

### Create a model in under a minute

Choose a provider format. Enter a model ID, context window, speed, capabilities and price fixture. A preview shows exactly which list response that key receives. Generate a scoped test key, display it once, copy the base URL and send a local sample. If the list is empty, explain whether discovery, scope, model status or revision hid an entry. Show the route a client will actually call.

### Act as the model

The left column contains pending requests grouped by conversation and child. The center shows role-separated parts, offered tools, generation settings, selected condition and safe native fields. The right side is the response composer. Narrow layouts switch panes while retaining draft and selection.

1. Claim a request. Inspect the deadline, pending calls and profile capabilities. Show who owns another claim using a local label.
2. Compose blocks for text, JSON, synthetic thinking, citations, tool requests, usage, wait or failure. Offer schema-based argument fields. Preview events without sending them.
3. Send one event, play to a breakpoint, wait for a result or close. Lock sent output. A changed request or lost claim disables send and preserves the unsent draft for review.
4. Select **Save as rule**. Suggest parameter captures and replace volatile IDs with references. Preview positive and negative matches. Save only reviewed synthetic content.

### Build and debug a scenario

Provide a guided sentence builder, graph, outline and source view over one document. Offer autocomplete for observed fields, comparisons, captures and examples. Show nested groups and exact priority. Highlight ties, unsupported operations and unconditional loops before activation. Every graph edge has a labeled transition and a readable fallback. A live cursor marks the last committed step. A separate ghost preview shows a dry-run branch.

Allow forcing a probability branch, comparing candidate requests side by side, seeing which guard failed, pinning the selected stream event and forking the next turn. Include visible errors for malformed YAML, unknown schema, failed save, stale revision, unavailable extension and incomplete replay.

### Generate a long conversation

Choose a preset or a custom recipe. Set roles, fact changes, response-length distribution, loops, limits, timing and marker cadence. Show predicted output per turn, cumulative history resend cost, required disk, worst-case expansion and which stop condition can win. Offer a small sampled dry run before the full workload.

Display current turn, inner iteration, first and last markers, generation rate, pending bytes, memory, virtual elapsed time, wall time and observed context. Page the visible window. Offer jump to marker, turn, failure or checkpoint. Do not render the complete 1 GiB case into the browser. If a preview is sampled, identify its omitted span.

## Editing and accessibility invariants

Separate local drafts from active revisions. Show a diff before activation, preserve undo and redo, and prevent an accidental key rotation, world reset or destructive local operation from an ordinary save. Restrict imported packs to inspection until validated. Render Markdown, code, attachment names and tool responses as untrusted text. No remote image fetching or active embedded HTML from a fixture.

Always pair color with a label. Support copyable diagnostics and deterministic focus after a claim expires. Keep live announcements aggregated, avoid stealing focus on arrivals and allow following the latest entry to be disabled. Reconnect by cursor, surface gaps and keep authoring possible when the observer disconnects.
