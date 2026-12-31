# Measuring local service cost

[Workload contract](../checks/load.json) · [Schedule and sampler](../checks/load.py) · [Independent reader](../checks/load_client.py) · [Long workloads](long-runs.md#workloads)

## Reproduce the Linux profile

Use the [offline build](replay.md#reproduce-the-linux-gate), the locked Studio tools, Python 3.11 or newer, a local Chromium headless shell, a C11 compiler and libseccomp development files. The reference job requires the declared CPU, memory, free space and loopback-only Linux network namespace. Start in the repository root. Keep the measurements in a private directory.

```sh
bash checks/offline.sh
CHROMIUM=/path/to/chrome-headless-shell bash checks/load.sh > target/load.log
python3 -B checks/load_report.py target/load.log
```

The shell accepts no target or extra options. It runs the minimal and full binaries produced together by the build, with a fresh home, empty environment, synthetic credentials and no proxies. Each HTTP test owns both ephemeral listeners. The reader checks the entire numeric loopback authority and has no redirect handling. Nothing contacts a vendor. The disk reader counts the private working directory, including the ephemeral handoff file and excluding the observer's logs.

On this target, an unmodified browser process tried an IPv6 [reachability check](https://raw.githubusercontent.com/chromium/chromium/main/net/dns/host_resolver_manager.cc) even when loading a numeric loopback page. The namespace prevented delivery. The test-only [browser launcher](../checks/browser.c) uses a [seccomp rule](https://man7.org/linux/man-pages/man3/seccomp_rule_add.3.html) to make IPv6 socket creation unavailable to that child tree and checks the refusal before exec. Every destination check stays enabled. The build and the standalone browser on a developer's system are unchanged.

Use **Ctrl+C** to stop. The Python controller also accepts SIGTERM, cancels producers and readers and closes its child processes. Interruptions stop the gate. Discard partial measurements, check free space and rerun the entire job. The script exercises that path, refuses a wrong count and invalid targets, checks owner denial, loses a client and stops a server with an unfinished request. A call has an eight-second deadline, drain has four seconds and shutdown must finish within three seconds. The outer watchdog terminates any remaining process group. A failed or incomplete log cannot generate the reference table.

## What runs

The manifest fixes queue sizes, counts, thresholds and observation order. No random traffic goes to user-selected addresses. The seeded driver uses 137. The open schedules are arithmetic and the provider mix repeats in a fixed order. Each untraced case runs twice per mode with the order reversed on the second repetition. A separate pass runs each case once per mode under a network syscall observer. A blocked documentation-address probe must trip the judge first. Only the untraced pairs supply performance numbers.

- **Steady** schedules 25 arrivals/s. **Ramp** starts at 20/s and adds 20/s every 20 arrivals. **Burst** offers 32 together to 16 readers with 16 waiting places. Fixed and ramp deadlines are absolute. A late producer keeps each original deadline.
- **Mixed** sends two Chat Completions requests and one each to Responses, Messages and Generate Content per group of five. **Scripts** exercises typed fixture expansion. **Tools** reconstructs both interleaved call IDs and exact arguments without executing any tool. The last two use closed loops.
- **Threads** runs eight independently keyed callers, each submitting ten turns with its own prior replies. **Slow** delays event consumption by 80 ms. The [L04](long-runs.md#workloads) stall tests independently exercise socket backpressure on large transfers.
- **Noisy** offers 96 simultaneous requests in a 3:1 key mix, with 40 workers and eight waiting places. The server accepts at most 32 simultaneous data handlers. The producer must report the 48 missed ordinals. All 36 noisy and 12 quiet admissions must finish. **Recovery** reuses that process at 16/s. **Abort** disconnects eight clients after first text and verifies the server's cancellation records.
- **Studio** compares the same workload with and without a connected Chromium inspector. Measure the initial page, last update, mounted rows, renderer task time, script, style and layout duration and JS heap. Other HTTP comparisons use a metadata feed. The viewer on the 1,000-turn driver includes its 900 ms final viewing period. The minimal replay compares startup plus replay with and without process metrics.

Each service phase warms up with two calls, measures a fixed count, drains the listeners, then allows 300 ms to settle. Its measured interval spans the first due arrival through the last client disposition. Startup, delayed observer completion, cooldown and shutdown are separate. Standalone replay warms up twice. The driver starts cold with a new journal. It requests a 1,000-turn prefix of the [field report](../examples/long-run.yaml) and checks one complete report. See [L05](conversations.md) for the full recipe.

## Interpret the samples

`accepted` counts admitted jobs cross-checked against the inspector's total, including evictions. `completed` requires verified content and termination. Report cancellations, timeouts and dropped arrivals separately. Each data request uses a single connection. Control calls and the post-shutdown probes also appear in the independent trace. The server's request counter includes administrative calls. The judge allows only previously registered numeric listener ports and reports off-target attempts even if the OS blocked them.

The client timestamps use monotonic time. Lag runs from the scheduled arrival to enqueue, queue wait ends at worker start, and connection, first byte, first nonempty text and duration start at the worker's request. JSON content is recorded once the complete body arrives. The event gap includes successive SSE records as seen by the reader. End-to-end time includes the queue. An empty metric has zero samples. Each distribution reports the nearest-rank median, p95, p99 and maximum. Count and latency samples for canceled streams describe their received prefix only.

The service records normalization and delivery time separately for the latest 64 rows. Service CPU comes from Linux process ticks and the core ceiling allows one tick of quantization. Python CPU includes client parsing and sampling. The browser supplies its own task and heap counters. RSS includes mapped pages. Peak RSS uses the kernel high-water mark. Handle counts and active disk size are sampled every 25 ms and can miss shorter spikes. The client report retains aggregate timings, fixture digests and dropped indices, with no request bodies or keys.

## Reference results

The [later qualification](../evidence.md#run-m45a) moved the active manifests to four Xeon Platinum 8573C vCPUs. To reproduce the table below, use `"cpu":"i5-7360U","cpus":3` on the original host. The [30 December 2026 run](../evidence.md#run-m45) used the Linux x86_64 preview, three i5-7360U virtual CPUs, 4 GiB assigned RAM, Python 3.14.10 and Chromium headless shell 161.0.8219.4. Each duration column for a mode shows the median wall time for the whole workload over two samples. Ratio divides observed by headless before rounding. The last three columns give the worst p99 in milliseconds over the four untraced runs. A dash means that metric does not apply. The abort row measures the prefix of eight canceled streams.

| Workload | Completed per run | Headless ms | Observed ms | Ratio | First byte | Content | Duration |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| minimal | 12 | 16.2 | 21.8 | 1.3439 | — | — | 2.1 |
| driver | 1000 | 1398.6 | 2461.0 | 1.7597 | — | — | — |
| steady | 100 | 4045.5 | 4044.6 | 0.9998 | 5.2 | 25.2 | 86.2 |
| ramp | 100 | 2357.4 | 2358.3 | 1.0004 | 4.4 | 25.2 | 86.2 |
| burst | 32 | 178.3 | 174.0 | 0.9757 | 8.1 | 27.9 | 91.7 |
| mixed | 80 | 1977.7 | 1977.7 | 1.0 | 4.4 | 4.5 | 4.6 |
| studio | 60 | 3034.1 | 3035.1 | 1.0003 | 4.4 | 26.0 | 91.6 |
| scripts | 120 | 59.8 | 87.3 | 1.4593 | 4.7 | 5.0 | 5.1 |
| tools | 24 | 1105.7 | 1104.6 | 0.999 | 2.8 | 24.7 | 185.4 |
| threads | 80 | 846.0 | 843.4 | 0.9969 | 9.1 | 30.1 | 90.1 |
| slow | 12 | 980.1 | 983.5 | 1.0036 | 5.3 | 86.7 | 329.3 |
| noisy | 48 | 180.3 | 178.2 | 0.9883 | 90.4 | 109.8 | 170.3 |
| recovery | 32 | 2021.6 | 2021.9 | 1.0001 | 5.8 | 26.3 | 86.9 |
| abort | 0 | 26.2 | 26.2 | 0.9982 | 3.5 | 25.7 | 25.8 |

Steady throughput averaged 24.72 verified completions/s with 25 scheduled arrivals/s. In the overload case the worst quiet-client p99 from due time to completion was 183.8 ms. All 32 recovery requests completed in each repetition. The largest per-profile p99 values were 7.9 ms of arrival lag, 97.3 ms of queue wait and 82.9 ms between events. The maximum service startup was 8.4 ms rounded up. The slowest measured drain was 6.3 ms rounded up. The intentionally stalled shutdown is a separate control.

The service peaked at 15,372 KiB RSS and 45 sampled handles. Every measured service settled to 12 handles. Its working directory contained only a 217-byte handoff before shutdown and was empty afterward. Maximum CPU time in a service window was 0.10 s for the server and 0.276 s for the Python client. The 1,000-turn driver peaked at 14,960 KiB, 17 handles and 856,172 working bytes. Observed minimal replay peaked at 4,180 KiB. The browser kept 12 visible request rows, used at most 4,267,940 bytes of JS heap at the final samples and spent at most 754 ms on renderer tasks during the measured work and final update.

These results cover the tested synthetic profiles. Fixed-rate durations include intentional idle time. Short loads are sensitive to scheduling and cache noise, so ratios below one do not establish a speedup. Requalify a different host, client or workload with a separately reviewed manifest.

## 0.1.0 package measurement

[Linux x86-64 job](https://github.com/Santoshkurmi/antigem_mock/actions/runs/52889543713/job/163737930550) · [Frozen inputs](../release/candidate.json) · [Decision](release.md)

On 31 December 2026 the four-vCPU AMD EPYC 9V74 runner verified both package hashes before and after measuring. Each mode ran twice, alternating order, followed by a separate network audit. The table reports median elapsed time per workload and the largest measured p99 in milliseconds for each timing column. A dash marks an inapplicable metric. The noisy case intentionally drops 48 of 96 arrivals. The abort case cancels all eight requests. Both are required outcomes.

| Workload | Completed per run | Headless ms | Observed ms | Ratio | First byte | Content | Duration |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| minimal | 12 | 11.2 | 11.4 | 1.021 | — | — | 1.1 |
| driver | 1000 | 3062.4 | 3482.7 | 1.1372 | — | — | — |
| steady | 100 | 4042.4 | 4043.3 | 1.0002 | 0.8 | 22.3 | 82.7 |
| ramp | 100 | 2354.8 | 2355.3 | 1.0002 | 0.6 | 22.2 | 82.8 |
| burst | 32 | 168.7 | 168.7 | 0.9999 | 2.7 | 24.5 | 84.6 |
| mixed | 80 | 1977.0 | 1975.9 | 0.9994 | 1.0 | 1.0 | 1.0 |
| studio | 60 | 3032.2 | 3033.1 | 1.0003 | 1.4 | 22.6 | 83.2 |
| scripts | 120 | 21.8 | 21.7 | 0.9962 | 1.1 | 1.2 | 1.2 |
| tools | 24 | 1092.6 | 1093.8 | 1.0011 | 1.1 | 22.8 | 182.9 |
| threads | 80 | 827.4 | 827.3 | 0.9999 | 1.9 | 23.2 | 83.7 |
| slow | 12 | 971.5 | 972.9 | 1.0015 | 0.9 | 82.3 | 324.9 |
| noisy | 48 | 168.9 | 169.1 | 1.0014 | 84.8 | 106.1 | 166.1 |
| recovery | 32 | 2019.0 | 2020.9 | 1.001 | 0.9 | 22.3 | 83.3 |
| abort | 0 | 23.8 | 23.6 | 0.9929 | 1.5 | 23.3 | 23.3 |

The load audit counted 3,762 scoped connections and zero outside attempts. Its raw log SHA-256 was `eda39987f885c85cc7a25d54d025f4406fd6108333fd3ccfc4d05b325a227c12`. This profile measures a local scripted server and its observers. It does not predict a remote provider's latency or generation rate.
