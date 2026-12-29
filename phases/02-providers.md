# 2 · Provider fidelity

[Roadmap](../ROADMAP.md) · [Design](../research/providers.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — Run one complete tool conversation through the four primary formats and test stateful interactions separately.

<a id="m07"></a>

## M07 · Responses, Open Responses and continuation

After [M06](../phases/01-foundation.md#m06). Preserve ordered output items and response identity across turns.

- [x] **M07.1** Implement string and typed input, instructions, output items, created and in-progress events, item and part deltas, completed, incomplete and failed responses. Maintain sequence numbers and separate item IDs from call IDs.
- [x] **M07.2** Add optional run-local storage, get, delete and prior-response chaining. Enforce ownership, expiry, explicit no-store behavior, cancellation, missing references and branching from one parent. Document context assembly under each profile.
- [x] **M07.3** Track the Open Responses specification separately. Build a capability diff for common and vendor-only fields, with native extension preservation and a distinct unsupported-operation error. Reserve background jobs for M40.
- [x] **M07.T** Pair raw fixtures with a pinned SDK. Exercise chained and stateless turns, two branches, deleted, expired, cross-account and malformed IDs, incomplete item and missing final event.
- [x] **M07.E** Check item-to-event parity including response identity. Disable stored continuation on failure and retain explicit-input operation with a declared limitation.

<a id="m08"></a>

## M08 · Anthropic Messages

After [M07](../phases/02-providers.md#m07). Make a real Messages client read content blocks and detect their boundaries.

- [ ] **M08.1** Model version and beta headers, system content, roles, max tokens, supported blocks, usage and errors. Distinguish native, gateway and disabled beta variants.
- [ ] **M08.2** Generate message start, indexed block start, deltas, stop, message delta and stop, interspersed pings and in-stream errors. Preserve partial input and provider stop reasons including pause or refusal where supported.
- [ ] **M08.3** Provide token-count fixtures and synthetic cache fields. Map tool use, result content and server tool blocks distinctly. Record version-specific continuation rules and beta resumability constraints.
- [ ] **M08.T** Use an SDK stream consumer with mixed blocks, ping, future event, missing header, wrong order, duplicate index, overload after HTTP success and premature close. Compare assembled text and reported usage.
- [ ] **M08.E** Publish supported block types and versions. Reject unsupported beta paths explicitly and keep the last conforming profile selectable.

<a id="m09"></a>

## M09 · Gemini content and interactions

After [M08](../phases/02-providers.md#m08). Model two different conversation contracts.

- [ ] **M09.1** Support model-qualified generateContent and streamGenerateContent paths, content parts, roles, system instruction, generation config, multiple candidates, function parts, safety feedback, finish reasons and usage. Gate JSON array and SSE framing by version.
- [ ] **M09.2** Implement a separate Interactions adapter with typed steps, interaction identity, previous interaction, stored versus explicit state, deadlines and version-specific errors. Handle part metadata and thought steps according to the chosen contract.
- [ ] **M09.3** Add native count, model and cache references, selectable API versions and strict safety-block fixtures. Allow a blocked prompt with no candidates and an incomplete candidate without fabricating text.
- [ ] **M09.T** Check both routes with native examples and supported SDK versions. Test anonymous role, blocked prompt, multiple candidates, escaped model name, old reference, account isolation, interrupted array and truncated SSE.
- [ ] **M09.E** List each operation and transport independently. Turn off the failing version or storage mode and retain direct content calls.

<a id="m10"></a>

## M10 · Streaming scheduler and transport faults

After [M09](../phases/02-providers.md#m09). Give authors precise control over what is sent and when.

- [ ] **M10.1** Separate logical events, rendered protocol records and byte slices. Schedule first byte, first visible token, cadence, burst, jitter, silence, keepalives, usage and close. Define timing units and a fixed test clock.
- [ ] **M10.2** Stream incrementally with bounded buffers and backpressure. Route cancellation to producers, handle client disconnect and partial writes and free delayed tasks. Track bytes offered, bytes accepted by the transport and client observations separately.
- [ ] **M10.3** Add deliberate faults at named points including duplicate, missing, reordered, unknown or malformed events, split UTF-8, invalid JSON, partial arguments, pre-header close and mid-response abort. Provide a raw HTTP test peer for behavior unavailable through framework APIs.
- [ ] **M10.T** Split reference messages at each byte, compare normal assembly, exercise slow readers, parallel streams, cancel at every boundary and prove deterministic event order. Measure real timing separately from virtual time.
- [ ] **M10.E** Record which faults the selected transport truly produces. Fall back to validated protocol events when raw socket behavior cannot be guaranteed.

<a id="m11"></a>

## M11 · Reasoning, summaries and opaque continuity

After [M10](../phases/02-providers.md#m10). Let authors script the reasoning surface each client can actually observe.

- [ ] **M11.1** Specify typed visible summaries, thinking blocks, redactions, reasoning usage, durations, effort levels, thinking budgets and answer-only variants. Generate only synthetic author-provided or fixture-derived content.
- [ ] **M11.2** Render provider-specific representation including absent or empty summaries, permitted interleaving, masked content and opaque continuation handles. Bind simulated handles to their run, model, response position and expected echo policy.
- [ ] **M11.3** Support deliberate missing, mismatched, stale and replayed test handles and budget exhaustion. Show client-visible fields separately from simulator notes. Do not claim genuine signatures or access to hidden model internals.
- [ ] **M11.T** Check empty summary, thinking-only stop, interrupted block, interleaved call, altered signature, expiry and provider switch. Verify protected placeholders never migrate between runs.
- [ ] **M11.E** Pin a capability table per route. Disable unsupported reasoning modes with an explicit error and keep plain answers available.

<a id="m12"></a>

## M12 · Tool requests, results and parallel calls

After [M11](../phases/02-providers.md#m11). Exercise the client's real tool loop without executing an author-supplied command.

- [ ] **M12.1** Normalize tool declarations, schema, choice, required, forbidden, named and parallel settings. Validate names and arguments only after complete assembly. Keep provider-hosted and client-executed tools distinct.
- [ ] **M12.2** Stream single and interleaved calls with stable IDs or provider-specific positions. Preserve raw JSON fragments, multiple content blocks, error results, binary references and cancellation. Map return messages back to exactly one pending request.
- [ ] **M12.3** Handle out-of-order results where permitted, duplicated, late, missing or unknown results and invalid argument injection. Provide strict detail on call name, expected result location and missing reference without dumping values.
- [ ] **M12.T** Exercise text → tool → result → text on every primary adapter with pinned clients. Test two concurrent calls, malformed partial arguments, hidden tool, refusal, duplicate result, truncation and reconnect without duplicate effects.
- [ ] **M12.E** Save independent event fixtures and request sequences. Quarantine invalid pending calls. A fake model response alone grants no execution.

<a id="m13"></a>

## M13 · Structured output, limits and usage

After [M12](../phases/02-providers.md#m12). Make both valid results and deliberate application failures easy to request.

- [ ] **M13.1** Model plain text, JSON object, tool-constrained output and schema-constrained responses. Declare each supported schema subset, resolve only bundled references, cap recursion and report unsupported constraints before a run.
- [ ] **M13.2** Generate deterministic examples, exact user objects, schema violations, incomplete JSON, refusals, length stops, filters, log probability fixtures, citations and multi-choice responses where applicable. Distinguish valid refusals from invalid data.
- [ ] **M13.3** Provide fixed and estimated token counts, input, output, reasoning, cached and modality breakdowns. Define units and inclusion rules per provider. Reconcile final and streamed usage while allowing deliberate mismatches in fault mode.
- [ ] **M13.T** Run schema-valid and invalid outputs, escaped data, Unicode, refusal before content, context overflow, partial object, unsupported recursive schema and absent usage. Test parity in at least one independent parser per family.
- [ ] **M13.E** Publish the first provider feature matrix and typed unsupported list. Keep user-authored output available if a generator cannot satisfy a constraint.
