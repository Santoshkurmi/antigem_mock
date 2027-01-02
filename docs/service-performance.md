# Measure service performance and recovery

[Profile qualification](client-qualification.md) · [API suites](service-suites.md) · [Example profile](../examples/service-performance.json) · [Frozen host manifest](../checks/service-load.json) · [Independent generator](../checks/service_load.py) · [Browser exercise](../studio/bench.mjs)

## Repeat a suite

Activate **Shop with flows** in API Studio. Open **API Client → Suites**, load the shop example and check **Measure performance**. Keep the default two lanes, one warmup wave and four measured waves. Check the plan before starting. Each lane runs each selected case in its own fresh state. The example has four cases and five requests per lane. Expect eight warmup cases, 32 measured cases and 40 measured requests.

The equivalent CLI command uses an existing private readiness file and a matching service revision.

```sh
antigem-mock suite READY examples/service-suite.json --expected 1 --profile examples/service-performance.json --format json
```

Change maximum p95 to one microsecond. Check and run again. The request assertions can still pass, while the budget fails. The CLI returns failure and JUnit has a failing performance test. Choose **Compare rates** using the earlier job number. The ratio divides the later rate by the earlier rate. A canceled or incomplete schedule cannot establish a rate comparison.

Choose **Restore defaults** and recheck before starting another run. Select a failing row to rerun its original case once without a performance profile. This is useful for isolating an incorrect response. To reproduce a concurrency problem, keep the complete profile as well. A single row has no competing requests.

| Setting | Meaning |
| --- | --- |
| lanes | 1–4 independent clients for each selected case. The next group starts after the current group settles. |
| warmup | 1–3 whole waves excluded from measured throughput and latency. A failed warmup stops the run. |
| waves | 1–16 measured repetitions. Warmup plus measured work must fit 160 case executions and 512 declared steps. |
| deadline_ms | 50–60,000 real milliseconds including warmup. Virtual time remains independent. |
| min_rps | Integer minimum number of completed responses per second, including client overhead and case lifecycle between requests. |
| p95_us | Maximum client p95 in microseconds. The report shows nearest-rank p50, p95, p99 and maximum. |

Use only local, disposable service state. Profiles reject host action configurations, explicit action and scheduler paths, loops, branches, automatic retries and eventual polling. These would introduce side effects or change the declared request count. Interactive development targets cannot be selected through suite steps. Cancel a running job with **Cancel suite**. Reconcile uncertain writes using the preserved run and operation in the private report before doing any further work with that case.

For MCP, add profile to the batch sent to `service_client_suite_validate`. Submit that exact batch and the returned review digest to `service_client_suite_run`. Use `service_client_suite_status` for progress, `service_client_suite_cancel` to stop, `service_client_suite_restore` for the definition and settings, and `service_client_suite_compare` with first and second job IDs. Report formats and operator scopes follow the [suite API](service-suites.md#execution-and-recovery).

## Read the timings

The client times a transfer using a monotonic clock through the final response bytes. The opt-in request header `X-Mock-Measure: 1` adds `X-Service-Dispatch-Us` on ordinary service endpoints. The server starts after admission and body parsing, before registry access. It stops when the final response is ready for headers, including simulated checkout waits. Streaming after headers is outside dispatch time.

Neither time is CPU utilization. Client time includes connection, body reading and local scheduling. The host generator samples server CPU, driver CPU, editor CPU, process handles, RSS and disk use separately. A missing dispatch observation or a request-count discrepancy fails the budget. The client retains up to eight job reports. Export the screened report, profile and definition to preserve a failure.

## Independent Linux exercise

Run `bash checks/service_load.sh target/release/antigem-mock` on the [named target](../checks/service-load.json) after building the full executable. The script creates a private project and disk-backed home in an ignored directory under target. Only the assigned loopback peer is reachable. There is no URL parameter. Both passes use the same manifest, seed, executable and functional expectations. The network pass first proves that its observer detects a blocked outside destination.

| Work per measured wave | Independent observations |
| --- | --- |
| Two tenants, 12 CRUD cycles each | 120 wire requests. Both tenants reuse row IDs. Verify names, updates, deletion, terminal misses, latency distributions and completion-time ratio. |
| Four 256 KiB files | Fill 1 MiB, reject one more byte, verify every downloaded byte including a slow reader and purge all handles. |
| Two 48-step collection iterations | Check all 96 outcomes and the final count. |
| Eight WebSocket clients | Confirm 32 fan-out deliveries. Withhold acknowledgments from one client, fill a two-message queue, reject overflow, cancel one message, resume and drain. |
| Twelve mixed jobs | Start from paused time, cancel three, verify nine completions after exact clock advances, drain and reset. |
| Two [MCP clients](../checks/mcp-client/service-load.mjs) | Race reviewed edits on a separate project during CRUD. Require exactly three conflicting saves over three rounds. Undo every winner and verify the original project. Exercise reviewed suite profiles and a failing budget on both passes. |

The host check warms up with 12 reads and a complete wave, measures three more waves per pass and samples resources every 20 ms. After each 250 ms cooldown it records live dataset count, SQLite page use and file size through an independent read-only connection. Kernel write accounting covers the whole server process and file operations. It does not isolate SQLite writes from metadata work.

To test recovery, omit request index 4 from an eight-request schedule, kill the server and restart against the same private database. Compare expected IDs to independently visible records. Minimize the failure to the missing stimulus, send only that request, then repeat a committed key. Require eight receipts and eight effects, reset, check empty queues and remove both private roots. Missing requests and intentionally insufficient throughput also fail the report verifier.

## Scope

Results are specific to the tested CPU, kernel, filesystem, build and schedule. The observed-to-baseline wall-time ratio includes scheduling noise. A short run can produce a ratio below one. The tests bound transient resources and check settled pages and handles across the declared waves. They do not establish capacity for a production deployment or predict indefinite resource use. Keep the original long-run qualification target separate. [Recorded results](../evidence.md#run-m56b) include measurements and uncertainty.
