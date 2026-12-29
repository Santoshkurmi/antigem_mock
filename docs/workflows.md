# Build a typed workflow

[Two-actor join](../examples/join.graph.json) · [Bounded repair](../examples/repair.graph.json) · [Studio](dashboard.md) · [Graph checks](../checks/graph.py)

Open **Workflows** on the owner listener. Try the join, repair loop or a new workflow. Every run in this editor is a pure fixture replay. It never opens a file, dispatches a model or invokes a tool. A fixture event describes what a test double reported. A separately observed client or workspace is needed to prove an actual effect.

## First walkthrough

1. Load **Two-actor join**. Select **Validate**, then **Replay**. The research fixture returns at 37 ms and review returns at 15 ms. The join waits for both and the render subflow returns Status verified.
2. Set a baseline. Drag a node or move it with Shift and an arrow key. Compare. Behavior and execution events stay equal. Layout and breakpoints are excluded from the behavior fingerprint.
3. Choose the read node and set a breakpoint. Replay pauses before the tool fixture. **Step** advances one node. **Resume** reconstructs the verified prefix and continues to the next breakpoint or the end.
4. At the breakpoint, select **Checkpoint**. Change the fixture arrival from 37 to 29 ms. **Fork** accepts the changed future and reconstructs the same earlier steps. **Compare** shows the first difference. Changing a decision before that checkpoint invalidates the fork.
5. Select **Repair loop**. The manual fixture grants approval. Two reported repair results move from pending to ready. Inspect **Branch coverage** and the execution log. Change the second result to pending to reach the bounded failure exit.

```mermaid
flowchart LR
    A[Request] --> B{Approval}
    B -->|Granted| C{Attempts left}
    B -->|Declined| D[Declined]
    C -->|Yes| E[Fixture repair]
    E --> F{Ready}
    F -->|No| C
    F -->|Yes| G[Assert and reply]
    C -->|No| H[Unconfirmed]
    B -->|Timeout| H
    E -->|Timeout| H
```

## Edit by mouse or keyboard

The canvas and outline operate on the same document. Use Tab and Enter to select a node. Arrow keys move among nodes. Shift and arrows move the selected position in 16-pixel increments. The outline displays every destination. Numeric position fields and the same inspector are available in either mode. Delete removes a node and leaves incoming references visible for repair. Undo recovers it. **Auto layout** clears manual positions. **Source** opens the complete JSON document.

Add a node from the kind menu, set its fields and choose each outgoing destination. Select an existing predecessor and link it to the new node. The default layout assigns dependency levels and places independent peers side by side. Dragging does not change a link.

For a group copy, select each node and toggle **Include selected node in copy**, then choose **Paste copy**. Fresh IDs are allocated within the current flow. Internal links, join references, fixture events, offsets and breakpoints are remapped. References outside the selection stay explicit. Connect the new entry before validation. Renaming an existing node also updates incoming references.

Use **Flow values** to declare inputs and writable variables before connecting typed nodes. Add a reusable flow from **Flow and clipboard**. Select its parameters, output type and entry. A subflow binds one literal or variable per declared parameter. Every call receives a new local scope and returns one typed result. Recursive dependencies fail validation.

## Graph contract

An `antigem.graph/v1` document consists of an ID, a budget in steps and milliseconds, named flows including main, and optional inputs, fixtures, breakpoints and layout. Each flow declares an entry, params, vars, output type and a node map. Values are text, integer, boolean or json. A literal is a JSON value. A single-member object such as `{"ref":"status"}` reads a typed variable or parameter. An uninitialized read is an explicit error.

| Node | Required links | Behavior |
| --- | --- | --- |
| request | next | Bind a synthetic request value to a writable slot |
| condition | yes, no | Compare a named value with a typed expression |
| choose | Each case name and otherwise | Select one exact value. Overlapping cases fail. |
| reply | next | Record resolved text in the event log |
| wait | next | Advance the current lane's clock |
| manual | next, timeout | Consume one scripted operator decision |
| loop | body, done | Enter the body at most limit times per invocation |
| tool | next, timeout | Resolve argument bindings and consume a typed synthetic result |
| parallel | Two to eight named branches | Start independent copies of the parent environment at the same virtual time |
| join | next, timeout | Merge only the variables named in take, each from its declared branch |
| assert | next | Stop with assertion_failed on a mismatch |
| timeout | next | Handle a declared deadline exit |
| jump | next | Route to a named destination, often the loop guard |
| subflow | next | Invoke a named flow with typed bindings |
| end | None | Return a value of the declared output type |

Fixtures are arrays keyed by flow and node, for example `main/repair`. A tool or manual node consumes one entry per visit. A missing result or an arrival exactly at the deadline takes the timeout port. Timeout links must point to timeout nodes. Every parallel path must converge at the matching join. A missed join deadline suppresses all branch writes. Event order follows deterministic traversal and records each lane's own timestamps. It is not a prediction of real thread scheduling.

A graph admits up to 16 flows, 128 nodes per flow, 256 total nodes, 64 variables and parameters per flow, 1,000 loop visits, 2,048 execution steps and 86,400,000 virtual milliseconds. Values and traces are bounded separately. A cycle must cross a bounded loop body. The runner rejects missing links, foreign variable types, missing joins, unreachable nodes, dead ends, duplicate choices, recursion, invalid checkpoints and exhausted budgets.

## Export and recover

Save uses an optimistic instance-local revision. A stale editor sees the changed paths and can load the server graph or explicitly retain its local replacement draft. Export a JSON file before restarting the service. Import accepts JSON or the supported YAML subset. A failed import never erases the active document. A graph is separate from the active provider rule file.

```sh
target/release/antigem-mock validate examples/join.graph.json
target/release/antigem-mock graph examples/join.graph.json --all
target/release/antigem-mock graph examples/repair.graph.json --step
```

The CLI defaults to honoring breakpoints. Use --all to ignore them. The result includes the behavior fingerprint, event-chain digest, visited ports, disposition, output and virtual duration. The checkpoint stores both hashes and its step count. Reconstructing the prefix is safe because graph actions only evaluate fixture values.

GET `/control/v1/graph` returns revision and document. POST a JSON object with action check, run, compare, duplicate or save and the candidate document. Run accepts controls with checkpoint, fork, single_step and ignore_breakpoints. Compare accepts a second graph under compare. Duplicate takes flow and ids. Save requires expected. The [browser tests](../studio/workflow.mjs) cover both editing modes, import and export, graph comparisons, recovery and competing tabs.
