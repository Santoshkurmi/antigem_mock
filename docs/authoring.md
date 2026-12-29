# Build and test a scenario in the studio

[Connect](dashboard.md) · [Rule contract](rules.md) · [Templates](templates.md) · [Generators](generators.md) · [Control API tests](../checks/editor.py)

Open **Scenarios** as the owner. The studio starts from the active revision or a small Hello example. Editing, probing, sampling and dry testing leave the running configuration unchanged. A separate review and activation step replaces the entire scenario.

## Fix a miss

1. Choose **Hello → Load example**. Select the greet rule and **Test match**. Inspect the result in the banner.
2. Open **Test input** and change Hello to hello in the message content. Run the dry test. Expand the candidate in **Explanation** to see which field failed.
3. Return to **Rules**. Change the expected last-user text to hello and leave the field. Test the match again. The criterion is case sensitive by default.
4. Type a different response. Undo and redo work on the document, including changes made in source view. Choose **Review draft** to compare the changed paths with the active document.
5. Check the proposed revision before selecting **Activate scenario**. Use the data listener with the same test message to verify delivery.

Dry tests use the same matching engine with a new cursor. The synthetic request uses a portable Chat-shaped projection. The provider, actor, state, seed and input are test values. The default editor profile permits tools, images and reasoning to make adapter-independent rule checks possible. Use the [profile editor](profiles.md) and a real local request to check a particular catalog, grant, provider-native body or session.

### Conditions and reusable actions

The list is ordered by priority. Equal winning priorities are ambiguous. Identical guards can be shadowed by a higher rule. The server lints those cases. General satisfiability of arbitrary nested predicates is outside this check.

Use **Single condition** to select a field and typed comparison. The path input includes common selectors and accepts the [bounded selector syntax](matching.md). A condition group can require all, any or the negation of its children. **Probe this field** returns the match count and up to 16 short scalar values from the synthetic sample. Containers report their size. A path outside the allowlist fails. Select a message from the sample history to probe its normalized text.

Capture a scalar under a simple name such as topic. Select **Use template** and insert `${capture.topic}` into the reply. Store repeated template text as a named snippet. Unsupported expressions and native actions remain in the original document with an **Edit source** link. A state guard is available for stateful examples. A fallback applies only to misses.

Choose **Add weighted alternative** to create a distribution. A zero-weight row is ineligible. Integer weights must have a nonzero checked sum. **Sample distribution** evaluates 256 indexed visits for the winning rule from a fresh cursor. A session-scoped draw can intentionally return the same label every time. Inspect the [selection scopes](probability.md) before interpreting the count.

## Preview long output safely

The **Loops** tab edits nested repeat counts, index names, text, byte and step limits, chunk size, delay and the history strategy where a driver is present. Add a loop, choose **Use in** on the selected rule and review the replacement action. More advanced loop types stay in source view.

The editor estimates byte bounds for fixed lines, literal text, decimal loop indices, rotation, weighted text and nested repeat bodies when their sizes can be bounded. Variable lengths show a range. The pacing estimate uses target chunk size and delay. A context profile compares the output's approximate token ceiling with a selected window. It does not count the input history or reserve a particular model.

**Sample three regions** asks a bounded Rust worker for the start, middle and end.

- The [1 GiB ledger](../examples/one-gib.yaml) uses independent fixed-width lines. Indexed access renders rows 1, 524,289 and 1,048,576. The worker reads 3,072 bytes in this case. Long rows display the ends with an omission indicator.
- A stateful generator uses an incremental cursor. Unknown output sizes require a counting pass and a second scan. UTF-8 boundaries are preserved. The response contains three small windows and the full digest where a complete scan was necessary.
- At most two editor jobs run at once. A cursor scan checks a 15-second wall limit between bounded chunks. A timeout is a failed preview. Use the [headless measurement](generators.md) for larger workloads or actual delivery performance. A sample alone cannot prove the rest of the output.

## Source, recovery and API

JSON, safe YAML and forms share the same typed document. **Apply source** validates before replacing the editable draft. Malformed source remains available for repair. The writer checks that generated YAML decodes to the same value. Formatting and comments are outside the semantic contract. Root extensions use `extensions` with up to 32 inert names beginning with `x-`. The visual editor preserves these values. Unsupported fields cannot be published as executable actions. Use the CLI for integers beyond JavaScript's safe range.

Navigation within a tab keeps drafts in memory. Locking or reloading the browser clears them. Export source before leaving the workspace. A concurrent publish returns a revision conflict and shows the paths that differ. Choose the saved revision or explicitly retain the entire local draft for another review. Keeping a draft does not merge unrelated scenario fields. A rejected save leaves the prior server revision intact.

| Owner operation | Behavior |
| --- | --- |
| GET /control/v1/scenario/source | Read the current document, fingerprint and revision. A server without an active document returns revision zero. |
| POST /control/v1/editor | Use action example with name, parse with format and an array of source chunks, or check with a document. Errors include safe paths where available. |
| POST /control/v1/editor | Use evaluate with document and request. Optional fields include path, state, vars, provider, seed, actor, account, turn, attempt and forced. |
| POST /control/v1/editor | Use sample with document and generator name. Returned offsets refer to decoded UTF-8 bytes. |
| POST /control/v1/scenario | Use expected and the full scenario with a strictly larger revision. This is the only activation step. |

The [editor regression](../studio/author.mjs) exercises real browser changes, an invalid source, undo, conflict recovery and a large preview. The [independent caller](../checks/editor.py) round-trips the [four design examples](scenarios.md#examples) and two additional fixtures, then runs the reviewed lost-confirmation example against a synthetic observer.
