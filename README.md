# AntiGem API Mock

**0.1.0 · offline developer preview** · [Roadmap](ROADMAP.md) · [Current handoff](progress.md) · [Design decisions](DECISIONS.md) · [Evidence](evidence.md)

Test a real AI client against a local, programmable provider. Decide what it says, how it streams, which tool it requests and what happens if the connection breaks halfway through.

The first user is a developer testing a coding agent. The broader audience includes anyone building an SDK, chat interface, gateway, evaluation suite or agent workflow. The Rust server runs independently of AntiGem Agent. The web inspector uses **SolidJS and TypeScript**.

Check the [client matrix](docs/clients.md) for the exact Python and TypeScript versions, operations, failure cases and protocol peers tested on loopback.

The [Linux x86-64 candidate](release/candidate.json) includes a minimal CLI and a Studio build. See [how to build them](docs/packaging.md) and the [operator guide](release/PACKAGE.md). Both are unsigned local review copies. See the [release decision and recovery plan](docs/release.md). The catalog of researched providers is broader than the tested client matrix.

## Open the studio

Follow the [one-time setup](docs/preview.md#start) and launch the preview on Linux.

```sh
pnpm --dir studio start
```

Open the printed control URL and select the local credential file. [Explore live traffic](docs/dashboard.md), create a read-only viewer or choose sample traffic to try the interface immediately. Run `python3 -B examples/client.py` in another terminal to stream a synthetic reply. [Try the SDK, 429 and broken-stream examples](docs/preview.md#using-a-client).

## Start the local server without a browser

```sh
cargo run --offline --locked --release -- serve --scenario examples/preview.yaml
```

Read the printed local addresses and follow the [server guide](docs/server.md) to test a key or issue a restricted one. The controller and data service use separate ports. Use only synthetic test credentials. [OpenAI, Anthropic and Gemini model discovery](docs/catalog.md) is available with scoped pagination and a revisioned catalog.

[Simulate login and expiry](docs/oauth.md) or [share a virtual budget](docs/accounts.md) across several test clients. Inspect cache hits, credit reservations and interrupted charges without spending real money.

[Exercise realtime sessions](docs/realtime.md) with timed PCM markers, tool interruption, reconnect and bounded WebSocket or event-stream delivery.

[Test file uploads and media jobs](docs/media.md), including progress, partial delivery, byte ranges and an isolated webhook inbox.

[Test embeddings and decisions](docs/retrieval.md) with a pinned search index, citation checks, a damaged invoice page and synthetic scores.

[Start a virtual local model host](docs/local-models.md) to test discovery, loading, streaming and eviction without downloading weights.

[Exercise native cloud fixtures](docs/cloud.md) for Bedrock, Azure, Vertex, Workers, Cohere and Mistral without external credentials.

[Try 14 compatible Chat presets](docs/presets.md) with scoped keys, model aliases, offline imports and per-provider quarantine.

[Create a model, preview it as a test key and publish the profile](docs/profiles.md) directly from the studio. Review conflicts and roll back an active revision without interrupting a running stream.

### Try other API formats

[Responses and Open Responses](docs/responses.md) support JSON and typed stream events. The native profile adds optional in-memory storage, expiration, deletion and branches from a prior answer.

[Anthropic Messages](docs/messages.md) supports text, streamed tool-input blocks, token-count fixtures and interrupted streams.

[Gemini](docs/gemini.md) supports GenerateContent, countTokens, multiple candidates, blocked prompts, cache fixtures and typed Interactions.

### Share a failing conversation

[Review a recording, extract rules and minimize a failure](docs/packs.md) in **Replay packs**. Try the [synthetic three-turn pack](examples/conversation.pack.json) without starting a server.

```sh
cargo run --offline --locked --release -- pack run examples/conversation.pack.json
```

### Run a test matrix

[Run an offline suite](docs/runner.md) over a reviewed pack, split it between isolated CI jobs and export JSON or JUnit. Use **Test runner** in Studio for bookmarks, replay, comparison and accessible local reports.

[Measure local load](docs/performance.md) with fixed arrivals, mixed providers, parallel tool streams, slow readers and a connected Studio inspector. [Qualify long runs](docs/qualification.md) and reduce a failing conversation to the turns that trigger it.

### Test a tool loop

[Discover synthetic tools, grant a single request and inspect the receipt](docs/toolbox.md). Try two parallel note lookups, hosted search, an approval prompt or a client that reports success without performing the requested edit. The [example client](examples/tool_client.py) uses only the Python standard library.

### Test an agent or tool peer

[Connect an A2A or ACP peer](docs/agent-protocols.md), resume a task after a partial stream and compare the AG-UI view with the source trace.

[Try the repair team](docs/team.md) in Agents. Inspect each task, reverse two child returns and reconcile a lost write reply.

[Use stdio or the local MCP endpoint](docs/mcp.md) for scoped tools, project resources, prompts and notifications. Start a test process without a URL or key.

```sh
target/release/antigem-mock mcp --stdio --revision 2026-07-28 --sample
```

### Test file edits safely

[Verify a proposed change](docs/assertions.md) with a reviewed plan, a permission decision, a write receipt and independent readback.

[Open an in-memory coding project](docs/projects.md). Race two writers, simulate a failing check, stage a correction, export a verifiable diff and restore a snapshot. The [sample project](examples/project.json) and [steps](examples/project-steps.json) work in the offline CLI too.

For the optional Linux real-file profile, [review a disposable job](docs/workspaces.md) before granting exact operations. The isolated CLI uses a fresh temporary filesystem. Studio can export a job and has no execution endpoint.

### Build a workflow

[Design a custom local API](docs/custom-apis.md) from an inline example or OpenAPI draft. Review a mapping, check framing and restore the previous routes.

[Exercise a support application](docs/journeys.md) with two simulated users. Check a correction after handoff, retry a lost reply and compare the final virtual projects.

[Connect a two-actor join or a bounded repair loop](docs/workflows.md). Use the visual canvas or keyboard outline, supply synthetic tool results, pause at a breakpoint and compare a fork.

### Answer a client yourself

[Review a draft from a separately authorized local peer](docs/inference.md) and freeze an approved result for offline use. The simulator cannot initiate inference.

Open [Manual queue](docs/manual.md) to intercept a request, choose a suggested response or compose your own. Preview exact events, step through the stream and edit unsent text. A reviewed reply can become a rule or an offline reproduction.

### Write a custom response

[Build a rule or nested loop visually](docs/authoring.md) in **Scenarios**. Probe a condition, sample a distribution, inspect three regions of a large output and review the draft before activation.

[Validate and explain a rule](docs/rules.md) or start the server with `--scenario examples/retry.yaml`. That sequence returns a rate limit, then structured data. The diagnostic endpoints can preview a choice or advance it once.

[Compare conditional matches](docs/matching.md) using nested guards, history, model, request parameters and safe client hints.

[Build replies with typed templates](docs/templates.md) using captured fields, synthetic datasets and reusable snippets.

[Weight outcomes and replay faults](docs/probability.md) with independent actor seeds, delays, region-wide failures and retry rules.

[Pause the server clock or replay a race](docs/timeline.md) with named barriers, deadline ties, exact committed bytes and checkpoint forks.

[Inject faults and measure recovery](docs/faults.md) with native rate limits, delayed bodies, broken tool arguments, cooldowns and lost acknowledgments.

### Inspect a request

Send a synthetic Chat Completions body to [the local inspector](docs/inspection.md). It explains field defaults and validation errors and lets an owner compare redacted request metadata. No tool is executed.

[Open the stream timeline](docs/stream-editor.md) to drag events, inspect bytes, test a transfer and replay a damaged prefix. [Configure stream timing and faults](docs/streaming.md) with bursts, heartbeat comments, named pauses, byte slicing, missing events or deliberate interruptions.

[Script synthetic summaries and thinking blocks](docs/reasoning.md) and test whether clients preserve opaque fields through a tool call.

[Simulate two parallel tool calls](docs/tool-calls.md) and return synthetic results in either order.

[Generate structured responses](docs/output.md) or inject a schema violation, refusal or partial object. See the [client matrix](docs/clients.md) for exact SDK coverage.

[Run a stateful conversation](docs/sessions.md) with scoped keys, named states, versioned reservations, forkable checkpoints and optional private recovery.

## Try the offline replay

With the [toolchain and dependency cache](docs/replay.md) prepared, run the synthetic example from this directory.

```sh
cargo run --offline --locked -- replay fixtures/turn.json
```

This prints typed events and a receipt, with no model connection or file effects. Try [the YAML version](fixtures/turn.yaml) or [read the wire contract](docs/replay.md#wire-rules). Provider service and dashboard milestones are tracked separately.

## A bug worth reproducing

A coding assistant asks to patch a file. The editor applies the change. The next model stream stops halfway through the confirmation. On reconnect, does the assistant apply the patch twice?

1. Point the client at a local provider profile with a test key and a disposable workspace.
2. Inspect its real request. Pick the tool the client advertised and stream the arguments in fragments.
3. Wait for a matching tool result. Cut the confirmation stream after the first text event.
4. Observe the next request, the permission decisions and the file diff. Assert one approved write and zero writes outside the project.
5. Save the interaction, repeat with a second provider and replay the shortest failing case in CI.

[Walk through the tested scenario](docs/scenarios.md#lost-confirmation) · [See the editable example](examples/lost-confirmation.yaml) · [Verify the synthetic receipt](docs/sessions.md)

## Three ways to use the same simulation

| Workflow | What you control | First useful checkpoint |
| --- | --- | --- |
| Point an app at a test server | Model list, test keys, prompt rules, response text, usage and streaming | [M06](phases/01-foundation.md#m06) |
| Act as the model | Hold a request, compose text or a tool call, send one event at a time and save the result | [M23](phases/04-studio.md#m23) |
| Test a whole task | Script users and agents, inject faults and verify tool effects and files | [M35](phases/05-agents.md#m35) |

A second use case needs no tools at all. Configure two account keys with different model lists, throttle one account for five virtual seconds and check whether a model picker leaks another user's results. The same run should work from an editor, a browser dashboard or a headless test.

## Stress a client without a huge fixture

- **One enormous reply.** The [1 GiB recipe](examples/one-gib.yaml) uses numbered fixed-width lines. A counting reader can locate missing, repeated or truncated sections.
- **A very long chat.** The [10,000-turn recipe](examples/long-run.yaml) alternates short messages with nested, varied reports. Change the history policy to exercise truncation, summaries and continuation.

[Run the loop examples](docs/generators.md). Use the [conversation driver](docs/conversations.md) to measure history pressure, fork a run and test recovery after a tool call.

```sh
target/release/antigem-mock generate examples/loops.yaml outline
target/release/antigem-mock generate examples/one-gib.yaml ledger --measure
target/release/antigem-mock run examples/long-run.yaml
```

The second command counts and hashes the output without printing the payload. The third drives all 10,000 turns through an ephemeral HTTP listener. [The workload plan](docs/long-runs.md) defines how to test cancellation, restart, resource use and context retention.

## Find the right document

| Question | Start here |
| --- | --- |
| What is in scope and when will it be useful? | [Seven milestones and 53 phases](ROADMAP.md) |
| Which APIs, conventions and existing tools should we study? | [Protocol research](research/providers.md) · [Provider queue](research/providers.tsv) · [Prior art](research/prior-art.md) |
| How do rules, state, tools, probability and replay interact? | [Scenario semantics and examples](docs/scenarios.md) |
| How can a short recipe produce a huge reply or thousands of turns? | [Loops, generators and long-chat tests](docs/long-runs.md) |
| How does the server fit together? | [Runtime and interfaces](docs/architecture.md) · [Isolation and privacy](docs/safety.md) |
| How do I use Studio without a mouse? | [Keyboard shortcuts](docs/dashboard.md#keyboard-and-layout) · [Workspace navigation](docs/studio.md#primary-navigation) |
| Can we test real files, subagents and retries? | [Agent test environments](docs/agents.md) |
| What would count as a pass? | [Verification matrix](docs/verification.md) · [Evidence ledger](evidence.md) |
| How should I pick up the next phase? | [Contributor instructions](AGENTS.md) · [Progress](progress.md) |

## Operating boundaries

- Start on numeric loopback using synthetic credentials. Offline runs have no provider fallback. A miss is visible.
- Simulated model output can still cause **a real client** to execute a real tool. Use fake tools or an isolated client and disposable project for tests involving actions.
- Keep native behavior visible. A provider preset, an SDK passing a local test and a live provider accepting a request are separate claims.
- Preserve user control. Human decisions, probability draws, fault locations and state changes belong in a reproducible run. Private traffic stays out of public examples.

Original material is under the [MIT license](LICENSE). The frontend stack is settled in [D04](DECISIONS.md#owner-direction). The imported metadata has its own [source notice](research/models-dev-LICENSE.txt).
