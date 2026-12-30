# Repair team

[Worked case](agents.md#team) · [Phase M32](../phases/05-agents.md#m32) · [Independent coordinator](../checks/team.py) · [Model fixture](../examples/team.yaml)

## Try the scripted team

Start the [Studio preview](preview.md#start). Open **Agents** as the owner and choose **Start repair** or **Start coder first**. These schedules reverse the first two returns. Use **Step** to inspect each barrier or **Run to write** to reach the simulated lost acknowledgment. Select an actor to see its generation, tool permissions and history. The stale proposal is intentional. The source changes after the first review, so the coder must read it again.

Choose **Verify virtual file**. Expect revision 3, exactly one write, four accepted child results, 27 units spent and zero outstanding reservations. Check the proposal and the final source. Canceling while the effect is unresolved leaves the probe available. Starting a subsequent run replaces the terminal run in this single-team fixture.

The fixture has its own in-memory files and virtual milliseconds. No host tools, model accounts, commands, MCP calls or real files participate. The optional journal is the only team storage on disk. Keep any real coordinator in an [isolated test environment](safety.md). A provider alone cannot constrain an application's tools.

## Authority and scope

The owner drives a closed five-role graph. The actor ID is the role name within the run. All actors use model `demo-a`. A dispatch snapshots the current source revision. A coder read refreshes its snapshot. Allowed operations come from the server's fixed policy. The owner cannot supply a new parent, add tools or delegate publication. The tester is a separate delegation right held by the reviewer. It confers no authority to write the source.

| Actor | Parent | Units | Context and actions |
| --- | --- | ---: | --- |
| coordinator | root | 20 | Task, fixture ID and return receipts. Delegate, join, request publication and probe. |
| researcher | coordinator | 15 | Public notes only. Return constraints after the revised proposal. |
| coder | coordinator | 35 | Read the source and propose a patch against that revision. No private tests. |
| reviewer | coordinator | 20 | Review the proposal and simulated evidence. Decline once, hand off checks and approve only after the required returns. |
| tester | reviewer | 10 | Check a virtual postimage. First failure and second success are scripted. |

At most three children run concurrently, two edges deep. Before dispatch, reserve the actor's unspent allowance and a free slot together. Protect the root's separate ten tester units until used. Dispatch charges one unit each to the manager and child. The root starts with one unit spent. Each model admission, read, proposal including a stale attempt, decision, check start or finish, child return, join, write intent and write costs one unit. Stopping a task releases unused reservations. Retry after failure or expiry uses the remaining allowance and increments the generation. Canceling a branch detaches its active descendants. Recovery, binding, clock control and readback are free. These units measure the team fixture independently of provider billing.

The manager's delegation tool records the child and generation. The tester handoff suspends reviewer model calls until the tester stops. The reviewer receives the check outcome. The coordinator joins on all four successful returns in either independent order. A stale generation, repeated return, failed evidence check or a text claim cannot stand in for a receipt.

## Control contract

Use the [owner listener](server.md) with `GET /control/v1/team` for the current version, run ID, next scripted step, team state and unknown Chat count. Send JSON to the same path with POST. All commands require the current `expected` version. Check the version again after a conflict or lost response.

```json
{"action":"start","expected":0,"capacity":100,"reverse":false}
```

```json
{"action":"step","expected":1,"step":{"actor":"coordinator","generation":1,"command":{"op":"dispatch","child":"researcher","ttl":5000}}}
```

| Action | Additional fields | Outcome |
| --- | --- | --- |
| start | capacity from 30 to 100, reverse boolean | Start a new fixture if no active root or ambiguous effect remains. Smaller capacities exercise budget exhaustion. |
| next | none | Commit the next scripted step. No automatic reconciliation. |
| step | actor, generation and command nested in step | Drive one edge. The owner can also send fail or cancel for any running actor. |
| advance | ms | Advance positive virtual time up to 60,000 ms. Expire tasks at their deadlines. A dispatch TTL must fit its parent deadline. |
| bind | actor, generation, key_id | Bind a live, dedicated identity to one active actor generation. |

Command names are `dispatch` with child and ttl, `read`, `propose` with base, `decline`, `begin_check`, `end_check`, `approve`, `return`, `join`, `begin_write`, `write`, `probe`, `fail` and `cancel`. A stale proposal records a conflict without changing the source. A write deliberately returns HTTP 504 after committing. Never retry it from the timeout alone. A missing next step can indicate an unmet barrier, exhausted budget, terminated actor or unknown effect. Inspect the tasks before proceeding.

## Real coordinator

Run an isolated client against `serve --scenario examples/team.yaml`. The [Python coordinator](../checks/team.py) is an executable example. It controls dispatch and sends six local Chat requests with each actor's projected inputs. It checks the returned decisions before submitting the corresponding actions. Expect 33 units, the same file and one verified write.

1. Issue a different key per actor with provider `openai`, scopes `["generate"]`, models `["demo-a"]` and a short TTL. Bind its numeric ID with the owner. Keep the owner credential out of children.
2. On the data listener use the bound bearer, `x-mock-run` from the control view, `x-mock-actor` and `x-mock-team-generation`. POST `{"action":"context"}` to `/openai/v1/team`. The actor sees only its own task and role input.
3. POST to `/openai/v1/chat/completions` with the same headers. No tools or functions may be supplied. An admitted request records a charge even if downstream generation fails. An unrelated Chat request without team attribution is counted as unknown since startup. A role hint alone can match a scenario rule but grants no team access.
4. A child may POST `{"action":"return"}` or `{"action":"fail"}` to `/openai/v1/team`. The fixture derives results from committed milestones. Late model output has no authority to mutate the team. The owner alone drives fixture operations. Revoke used keys. A bound key remains restricted after its task ends.

## Restart and review

Pass `--team PRIVATE_DB` under a trusted private directory, distinct from other databases. Use a new path initially. On supported Unix systems the file must be private, regular and single-linked. Only one process may own the journal. A SQLite transaction saves a checksummed versioned log of typed commands before the new state becomes visible. It excludes prompts, credentials, generated text and key IDs. The checksum detects damage and does not authenticate an untrusted database.

Use the same path on restart. The server replays the synthetic world, retains accepted joins and detaches in-flight generations. Obtain new credentials and bind fresh actor keys. Any pending write becomes unknown. Probe before further publication. An absent postimage permits a fresh intent while the coordinator is running. A verified postimage ends publication. A canceled task stays canceled.

The journal allows 256 ordinary entries and reserves 16 additional entries for cancellation, recovery and probes. A restart at the ordinary limit cancels remaining work and preserves review. After storage failure, reload the last committed state. If integrity or version checks fail, preserve the file for review and restore a known good private copy with the server stopped. Do not silently reset or repeat an uncertain operation.
