# Qualifying long runs

[Workload definitions](long-runs.md#workloads) · [Fixed manifest](../checks/qualification.json) · [Service load](performance.md) · [Driver](conversations.md)

## Resume on another PC

**M45A remains open.** The [checkpoint](../evidence.md#run-m45a-checkpoint) has passed the virtual schedules and short rehearsals. The remaining wall-clock job needs two uninterrupted two-hour windows. The command runs both in order.

After pushing the checkpoint, clone the repository on the other PC and open the project root. Use `git log -1 --oneline` to confirm you have the M45A checkpoint. Prepare the [Linux toolchain and offline dependencies](replay.md#reproduce-the-linux-gate) separately. The reference guest has three virtual CPUs, an i5-7360U CPU identifier and 4 GiB assigned memory. The scripts check CPU, machine type, memory and free space. For different hardware, review and record the new reference target in [the qualification manifest](../checks/qualification.json) **before** running. Keep the declared workload sizes and times. A different build or manifest needs its own set of results.

Build with `bash checks/offline.sh` on the target. To run the outstanding test by itself, use `bash checks/qualification.sh wall > target/wall.log`. For phase acceptance follow the complete sequence below instead, so the four logs are available from one build. Recheck the SDK, Studio and load gates on the chosen target before the exit review.

## Run all eight workloads

Use the [reference environment](performance.md#reproduce-the-linux-profile), finish `bash checks/offline.sh` and run the following commands in the project root. Use a fresh private destination. The four log names are part of the report format.

```sh
set -eu
umask 077
out=$(mktemp -d "$PWD/target/long.XXXXXXXX")
bash checks/large.sh > "$out/large.log"
bash checks/conversations.sh > "$out/conversations.log"
bash checks/qualification.sh days rehearsal > "$out/short-days.log"
bash checks/qualification.sh wall rehearsal > "$out/short-wall.log"
bash checks/qualification.sh days > "$out/days.log"
bash checks/qualification.sh wall > "$out/wall.log"
python3 -B checks/long_report.py "$out" > "$out/report.json"
printf '%s\n' "$out"
```

The wall job takes just over **four real hours**. It runs two concurrent servers for two hours, then repeats both under system call observation. Run on uninterrupted power. Keep at least 1 GiB free on the temporary volume and 4 GiB on the target volume. The default reference temporary volume is a memory-backed filesystem. SQLite files survive a child process crash there. These checks do not simulate a power cut.

Each test starts with an empty home, a private network namespace and numeric loopback peers. The longer runs use a streaming syscall judge so memory use does not scale with the size of the network trace. A separate blocked connection control must trip that judge before the audit. No remote endpoints, real tool effects, external accounts, arbitrary scripts or model downloads are involved.

Use Ctrl+C to abort. Preserve the failed log with the exact input and binary fingerprints. A short, interrupted or incomplete run cannot be combined with another to reach the target. Check free space and the last committed turn, then rerun the affected job from the start in a fresh directory. Reconcile all four logs against the same build before making a claim. A changed implementation or budget requires review and a fresh qualification.

## Counters and limits

- **L01–L04** cover exact fit, independent incremental decoding, nested sections, variations in content and chunking, 1 GiB output, inspector loss and cancellation. The large network jobs read the service's data-channel HTTP write counter around each measured transfer. The caller counts decoded bytes, parses markers and checks the final digest independently. Retained bytes here mean compact metadata in the inspector's last 64 rows. The browser checks of the observed 1 GiB case use a real Studio inspector.
- **L05–L07** check every receipt for 10,000 turns, ten generated reports, two identities at the context boundary, restoration, interruption and incomplete delivery of a simulated effect. The conversation logs separate serialized response body bytes, logical answer bytes, cumulative source and forwarded units, SQLite receipt bytes and total file length. The [driver guide](conversations.md) describes the approximation for context units.
- **L08 virtual** uses [four actors](../examples/days.json) in a single seeded driver, rotating after every turn. One schedule advances 3,456 ms per turn, another 6,912 ms. Both run 100,000 turns. The rolling window keeps the last three complete pairs. With two units per message, visit $i$ requests $2+4(i-1)$ units and sends $2+4\\min(i-1,3)$. Totals deliberately exceed a 32-bit counter. Each read-only journal inspection checks all retained receipts, IDs, hash values, actors, units, timestamps and the explicitly evicted prefix.
- **L08 restart** kills the writer after reserving turn 50,001. The journal must report unknown delivery. Continuing without its reconciliation token must fail. Both the clean run and restart fork the last 1,000 turns from checkpoint 99,000. Semantic digests and logical counts must match. A new local server starts numbering requests at one. The independent envelope calculation counts the decimal digits of each process's IDs separately and checks the exact body size for every branch.
- **L08 wall** starts two equal services and two sets of 16 independently keyed callers in the same guest. One service has no viewer. The other has a slow metadata consumer delaying reads by 650 ms, reconnecting with a stale cursor and verifying explicit gaps. Each lane checks a unique reply and its own rolling history. After six warmup rounds and ring eviction, 2,400 measured rounds start every three seconds on monotonic deadlines. The final interval must also elapse. A producer cannot silently skip a missed slot.
- **Concurrent work** includes 120 interrupted streams and partial requests per service, 24 stalls on exact 1 MiB ledgers, 24 delayed synthetic tool results and 24 one-hour provider-clock jumps with duplicate command checks. [The scenario](../examples/soak.json) runs large and normal replies together. Virtual time changes do not advance the physical deadline. A 32-round second wave reuses the same service and histories after observation stops. This checks retention, fairness, handle counts and renewed work after cleanup.

The wall report separates the timed workload (`measured`) from the entire run including warmup and the second wave (`verified`). The conversation counter covers ordinary completed exchanges. Auxiliary requests, canceled prefixes, delayed proposals and results have separate counts. Logical bytes include received text from those operations. Wire bytes here include data-channel headers and framing. Context counters count original and forwarded **messages** on the wall test and estimated **units** on the virtual driver.

Linux RSS includes mapped pages. Capture process high-water RSS, ticks of CPU time, descriptors, compact trace size and active storage independently of the caller. The virtual sampler polls every 500 ms and reports any missed polls or locked reads. The wall sampler checks a sample per round and additional resource highs every 100 ms. Descriptor and disk samples can miss short peaks. The process high-water counter is the peak memory check. No allocator-specific measurement is available. The two services share CPU and memory, so their comparison applies to this combined workload. See the manifest for all rejection thresholds, including fixed run size, monotonic lag, no progress and teardown.

## Reduce an assertion failure

The [original case](../examples/history-failure.json) describes a synthetic historical correction. The last visit by actor `amber` sees two earlier markers, yet rule `stale` returns `old` instead of `current`. Run this from the built workspace.

```sh
bash checks/reduce.sh examples/history-failure.json > target/comparison.json
python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["replay"]))' < target/comparison.json > target/replay.json
target/release/antigem-mock run target/replay.json
```

The last command intentionally exits **2** with `reply_assertion`. The successful reducer exports both sizes, the preserved trigger and assertion, replay evidence, the reduced input and executable scenario. Compare against the [independently written three-turn fixture](../examples/history-minimal.json).

| Property | Original | Reduced |
| --- | ---: | ---: |
| Rounds | 8 | 3 |
| Actors | 4 | 1 |
| Scheduled turns | 32 | 3 |
| Prior segments | 6 | 2 |
| Scheduled faults | 3 | 1 |
| Failing turn | 31 | 3 |

The [reducer](../checks/reduce.py) accepts only a bounded `antigem.failure/v1` document with synthetic identifier fields. Use 1–8 actors, 1–16 rounds, up to 24 history entries and 12 faults. Each event occupies a distinct actor visit. `before` counts back from that actor's last visit. Every dependency names an earlier listed history entry by the same actor at a strictly earlier visit. A fault matches its exact global event, probe text and all required markers. The remaining routine turns use the declared expected answer.

Each proposed deletion or shorter loop must keep a valid dependency graph and reproduce the same assertion at its recalculated turn. The reducer then changes only the expected reply and verifies all scheduled rule winners, the complete prefix and the correct actor. The two input-chain hashes depend on the changed recipe and are excluded from that prefix comparison. Unrelated errors never qualify. The search reaches a fixed point for individual removals and shorter loop counts. It makes no claim of a global minimum across arbitrary scenario languages.
