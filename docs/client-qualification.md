# Qualify the offline clients and project profiles

[Verification](verification.md) · [Service cases](service-scenarios.md#cases) · [Service measurements](service-performance.md) · [Long workloads](qualification.md) · [Policy](service-boundaries.md)

## Frozen scope

Run the [Linux workflow](../.github/workflows/phase.yml) on a fresh Ubuntu 22.04 x86-64 guest with four virtual CPUs. It records the kernel and exact AMD EPYC or Intel Xeon model before building and checks that model during measurement. The service gate requires at least 6,800 MiB of RAM and 768 MiB of free working space. Reserve at least 4,096 MiB on disk for long traces and 1,024 MiB free for long-run private data. Use the same runner for measurement and observation. Record host changes across candidates. They can affect timing.

The [pinned manifest](../checks/project-load.json) covers the seed, input files, lockfiles, test clients, stages, resource budgets and previous workload definitions. A changed digest fails before the project driver starts work. Pin an updated plan before rerunning any affected result. This profile uses Rust 1.97.0, Node 24.24.0, pnpm 11.3.0 and Python 3.14.10. The Studio lock pins the Playwright client and its Chromium build. Log the browser version and executable digests for each run.

| Evidence | Pinned clients and workloads | Scope |
| --- | --- | --- |
| Direct HTTP and sockets | [Service driver](../checks/service_load.py), [project driver](../checks/project_load.py), [raw WebSocket](../checks/service_sockets.py), [TCP and UDP](../checks/service_peers.py) | Synthetic data, fresh HTTP connections, two tenants, two projects and isolated local listeners |
| Independent protocols | [Python clients](../checks/protocol-requirements.txt), [Socket.IO client](../checks/io-client/package.json) | Paho 2.1.0, GraphQL Core 3.2.6, grpcio 1.76.0, grpclib 0.4.9, h2 4.3.0, Zeep 4.3.1 and Socket.IO 4.8.4 within the named fixture profiles |
| AI SDKs | [Python](../checks/sdk-requirements.txt) and [TypeScript](../checks/sdk-client/package.json) | OpenAI 3.76.1 and 7.82.1, Anthropic 2.25.0 and 1.25.0, Google GenAI 3.12.0 for both. The [contract](../checks/sdk-client/contract.json) defines the precise calls. |
| Studio | [Browser checks](../checks/studio.sh) and [load budgets](../checks/load.json) | Keyboard, layout, cancellation, memory and rendering on the pinned desktop Chromium build |
| Management | [MCP 2.6.0](../checks/mcp-client/package.json), [two editors](../checks/mcp-client/service-load.mjs), [scripted assistant](../checks/mcp-client/iteration.mjs) | Trusted launcher, restricted tool lists, expiry, replay and recovery. Operator latency is measured separately from CRUD. |
| Live | No upstream transport enabled | No provider accounts, model spend, customer files, physical device, public hosting or live GitHub synchronization in these workloads |

## Repeat the project comparison

Build the full, server-only and minimal executables with [the offline gate](../checks/offline.sh) after preparing the pinned tools. Run `bash checks/project_load.sh` on the declared machine. The hosted job sets the processor identity once. The standalone host default follows [the service manifest](../checks/service-load.json). Do not set a replacement identity after measurement.

Two simultaneous servers use separate project IDs, slots and local stores. Each records a different marker price for the same product. Each lane makes 12 sequential create, read, patch, delete and missing-read cycles. The lane barrier starts both drivers together. Each stage must return exactly 120 measured responses. Setup requests, migrations, warmup, teardown and marker checks are outside this count.

1. Start two clean persistent projects. Save a reviewed private backup of each.
2. Restart both and verify their independent markers.
3. Rename a field under a reviewed v1 to v2 migration. Verify v1 remains visible before acceptance.
4. Reopen v2 and reject an attempted in-place downgrade. Confirm state is unchanged.
5. Rehearse rollback by restoring each v1 backup into a separate run in a new copy of the original project.
6. Open a fresh design clone. Confirm it contains the original seed price.
7. Use disposable seeded storage. Confirm the durable schema and markers do not enter that run. Read the six original and cloned SQLite stores independently and check integrity and schema generations.

Repeat the seven stages on the full and server-only binaries, first without tracing and again under independent network tracing. Expect 840 responses per combination and 3,360 total. The minimal replay build has no HTTP server. Run its CLI and replay controls separately. Server-only lacks realtime, Studio, development adapters, command and script runtimes. The full service pressure workload also checks socket fan-out, uploads, background jobs, cancellation, two writers, fairness and stable resources.

Per project lane require at least eight requests per second and at most 1,500 ms client p99. Two lanes must finish within a 12-fold ratio. Each four-profile comparison uses a 120-second limit per combination, 144 MiB server high-water RSS per process, at most two additional settled handles, 16 MiB stored bytes per combination and an observed-to-baseline duration ratio at most 15. Compare client time, dispatch time, process CPU and file bytes independently. The application dispatch header excludes transport and client work. A sampled file total can miss temporary peaks.

Apply [load](performance.md), [service](service-performance.md) and [endurance](qualification.md) limits independently. L08 requires both full 100,000-turn virtual schedules and two physical 7,200-second passes on the same executable. Rehearsals alone do not qualify.

## Diagnose a divergence

Hash each ordered result including project identity, cycle, method, status and decoded body after normalizing the reviewed field rename. Compare the complete sequence across stages, builds and passes. A missing final response and a substituted final digest must fail. The first mismatch identifies profile, stage, slot, zero-based response index, expected hash and actual hash. Reproduce it from the exact Git commit, frozen inputs and seed 137. Retain synthetic failure information and keep private logs local.

Invalidate the affected profile on an incomplete run, unexpected result, leak, unfairness or exceeded budget. Keep the prior executable, profile and private backup. Open a copy with the compatible reader. Never apply an older definition to a migrated live file. Repeat both passes after correction. These measurements do not establish production capacity, other operating systems, uncontrolled networks, arbitrary feature combinations or compatibility with future SDKs.
