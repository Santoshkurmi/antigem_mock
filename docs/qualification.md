# Qualifying long runs

[Workload definitions](long-runs.md#workloads) · [Fixed manifest](../checks/qualification.json) · [Service load](performance.md) · [Driver](conversations.md)

## Resume on another PC

Use a clean checkout of the revision under review. Prepare the [Linux toolchain and offline dependencies](replay.md#reproduce-the-linux-gate) before isolation. The [checkpoint](../evidence.md#run-m45a-checkpoint) records results on the original three-vCPU guest. A second machine needs its own complete set of results.

Record the CPU model and count in [the qualification manifest](../checks/qualification.json) and the [load manifest](../checks/load.json) before measuring on different hardware. Keep the workload sizes, durations, repetitions and resource thresholds fixed. The scripts check the machine, CPU, memory and free space. Keep one executable, one plan and one host for the entire comparison. A failed workspace probe, unavailable syscall observer or blocked namespace setup prevents that host from supplying the complete evidence.

Build with `bash checks/offline.sh` on the target. Recheck the SDK, Studio with `OBSERVE=1` and [load profiles](performance.md#reproduce-the-linux-profile). For a single investigation, `bash checks/qualification.sh wall > target/wall.log` runs the two 7,200-second windows consecutively. For the complete qualification use the sequence below.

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

## Verified Linux run

The [30 December 2026 qualification](../evidence.md#run-m45a) used an Ubuntu 22.04 x86_64 runner with four Xeon Platinum 8573C vCPUs, 15,987 MiB of visible RAM and tmpfs journals. The [load profile](performance.md#reference-results) still describes the earlier three-vCPU machine. Set its original CPU and count before reproducing that historical measurement.

Each row represents one service in a two-service run. Durations exclude warmup and the second wave. RSS and descriptor maxima include those periods.

| Pass | Viewer | Seconds | Peak RSS KiB | Peak descriptors | Settled descriptors | Worst lane p99 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Timing | No | 7,200.001 | 14,644 | 20 | 12 | 14.950 |
| Timing | Slow | 7,200.004 | 14,372 | 16 | 12 | 11.108 |
| Network audit | No | 7,200.001 | 14,704 | 20 | 12 | 21.002 |
| Network audit | Slow | 7,200.006 | 14,524 | 21 | 12 | 22.201 |

All four services completed 38,400 timed conversation turns each, with 120 planned cancellations apiece. The two virtual schedules matched their interrupted replays. These figures apply only to the declared synthetic workloads.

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

## 0.1.0 packaged Studio

The [31 December 2026 long-run job](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713/job/163737929998) used the [frozen candidate](../release/candidate.json), four AMD EPYC 9V74 vCPUs, 15,988 MiB of visible RAM and a private tmpfs for the journal. The [long-run report](../release/reviews/m49.json) identifies the executable, the host-specific plan, the four logs and the paired outcomes. Their SHA-256 values were checked against the job output.

Each pass ran a headless service and a service with a slow metadata observer concurrently. Each service ran 16 conversations. Durations in this table cover the main measurement window. The last column is the highest p99 across the 16 conversations.

| Pass | Mode | Seconds | Peak RSS KiB | Peak handles | Settled handles | Worst p99 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Timing | Headless | 7,200.0020 | 14,440 | 20 | 12 | 12.040 |
| Timing | Observer | 7,200.0082 | 14,632 | 20 | 12 | 11.405 |
| Audit | Headless | 7,200.0009 | 14,448 | 22 | 12 | 13.972 |
| Audit | Observer | 7,200.0004 | 14,552 | 23 | 12 | 14.763 |

Each service completed 38,400 turns in 2,400 sampled rounds with 120 planned cancellations, 24 large replies, 24 delayed tool results and 24 clock jumps. No samples were dropped and no work remained pending. All four services returned to their idle count of 12 handles. The independent wall audit recorded 88,947 scoped connections with zero outside attempts.

The virtual schedules covered four and eight simulated days at 100,000 turns each, then repeated under trace. Their post-recovery digests matched. The large-output pass delivered 4,294,967,296 logical bytes and 4,323,933,439 wire bytes across four 1 GiB streams in each pass. The 10,000-turn replay agreed on 32,324,853 logical bytes, 40,083,173 wire bytes and 6,286,635 retained bytes. See [the separate load measurements](performance.md#010-package-measurement) and [review scope](release.md).
