# Reviewing and recovering a portable build

[Install](quick_start.md#install) · [Update options](updates.md) · [Package guide](../release/PACKAGE.md) · [Project data](database-studio.md) · [Client limits](client-qualification.md)

The normal download is one executable. The Linux review archives keep that executable and a smaller JSON replay build with their file lists, licenses, fixtures and recovery instructions. Each executable embeds the handbook and examples from its build. Later acceptance records and release notes live in Git.

Run `antigem-mock --version` and compare the version and target with the download. Use `antigem-mock ui` for AI chat and `antigem-mock ui --services` for API Studio and local network examples. The minimal build only supports offline commands. Try `antigem-mock docs list` or `antigem-mock example` on either build.

## Upgrade and recovery

1. Stop writers. Save the existing executable, project folder, configuration, private service backup, session database and associated journals together. Check that the backup opens in a separate private location. A design clone contains no private rows.
2. Set `ANTIGEM_NO_UPDATE=1` during recovery. Use separate directories for the old build and the candidate. Verify the exact download name and SHA-256. Treat a partial download or a mismatched digest as a failed installation.
3. Start the new program against a copy. Check both health endpoints, open the saved project, run a collection and verify a saved value. Review schema changes before accepting them. Keep migrated data separate from the original.
4. On interruption, stop the new process and preserve the failed copy. Restore the old executable and its matching backup into another directory. Recheck the known replay, service data and permissions before switching clients. Do not open a migrated file with an older reader or repeat a write of uncertain outcome.
5. When a release is withdrawn, disable updates, quarantine its files and return to a verified local pair. The repository maintainer owns the release decision and withdrawal. The operator owns private backups, credentials and recovery.

## What the checks prove

[Verification groups](verification.md#common-groups) · [Service cases](service-scenarios.md#acceptance-cases) · [Long workloads](long-runs.md#workloads) · [Linux workflow](../.github/workflows/phase.yml) · [Build matrix](../.github/workflows/release.yml)

| Requirement | Independent evidence |
| --- | --- |
| V01, V12 and M67.1 | The offline job checks locks, compiler, Clippy, tests and missing dependencies. [Package verification](../checks/packages.py) checks both archive inventories, notices, help, examples, handbook, exact binaries and deterministic reassembly. |
| V02, V03, V10 and M67.2 | The network observer rejects a deliberate outside attempt. [Installed checks](../checks/distribution.py) cover private startup, denial, MCP, chat and shutdown. [Recovery checks](../checks/service_audit.py) examine retained bytes, grants, backup, restart and a clean clone. |
| V04–V06 | Raw peers, independent Python and TypeScript SDKs, streams, faults, matching and retries run against loopback. The [client matrix](client-qualification.md) specifies the tested calls and versions. |
| V07 | The SolidJS asset audit, Chromium tests and packaged browser login check the embedded interface, keyboard paths and isolation. |
| V08, V09, V11 | Scripted tools, workers, independent receipts, checkpoint comparisons and first-divergence controls cover cancellation, restart and recovery. The separate workspace test uses an effects-enabled control that stays outside the download. |
| S01–S05 | [Data](../checks/service_data.py), [HTTP](../checks/service_http.py), [identity](../checks/service_identities.py) and [uploads](../checks/service_uploads.py) check private rows, cursors, validation and files. |
| S06–S09 | [Checkout](../checks/service_flows.py), [journeys](../checks/service_journeys.py), [sockets](../checks/service_sockets.py) and [operators](../checks/service_operators.py) check concurrent commits, replay, revocation and lost replies. |
| S10–S11 | [Fixture actions](../checks/service_actions.py), [isolated command checks](../checks/service_commands.py) and [suites](../checks/service_suites.py) check cancellation, incorrect totals and repair. |
| S12–S14 | [Git](../checks/service_git.py), [broker](../checks/service_sync.py), [MCP](../checks/mcp-client/iteration.mjs), [storage recovery](../checks/service_recovery.py) and [full disk](../checks/service_full_disk.py) check copies, conflict, approval, restoration and failure. |
| L01–L08 | The [report](../checks/long_report.py) checks the executable digest, counts, network observations, large transfers, conversations, two virtual schedules and both two-hour passes. [Project comparison](../checks/project_load.py) checks seven stages across server profiles. |
| M67.3, M67.T and M67.E | Review SHA-256 values and test outcomes per target before publication. The package test interrupts a copy, breaks an archive, refuses an incompatible schema and restores a separate backup. [The evidence ledger](../evidence.md) records accepted runs. |

## Limits and maintenance

Linux x86-64 is the reference host for offline isolation, service workloads and endurance. The standalone executable checks on Linux ARM64, macOS and Windows have a narrower scope. Android ARM64 is experimental and receives ELF and interpreter checks only. Script and command workers require a compatible Linux x86-64 host. Windows has [storage restrictions](updates.md#verify-a-download). A build check conveys no evidence for a live provider, production account, phone or remote GitHub project.

Review each stable version until it is superseded or withdrawn. This is a maintenance policy for the project, with no guaranteed service period. Recheck compatibility before changing an OS, client or storage schema. Future work includes an Android device run, broader endurance coverage, signing and independent distribution verification.
