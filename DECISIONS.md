# Decision register

[Home](README.md) · [Phases](ROADMAP.md) · [Handoff](progress.md)

**29 December 2026.** Record the decision maker, reason, date, consequences and conditions for revisiting a choice. Supersede an entry with a dated successor when evidence changes.

## Owner direction

| ID | Scope | Consequence |
| --- | --- | --- |
| D01 | Independent repository in `antigem_mock` | Develop separately. A user can test an unrelated application without installing AntiGem Agent. |
| D02 | Plan the full simulator before implementing it | Cover native provider formats, deep customization, user-controlled streams, tools, files, agents and testing. This request ends with planning. |
| D03 | Local phase commits after completion and testing | One phase per commit with a documented handoff. Continue to the next phase during an authorized implementation run. The owner manages pushes. |
| D04 | SolidJS and TypeScript throughout the frontend. Never use React. | Includes the first inspector, dashboard, graph and timeline editors, widgets and previews. Use Solid-native or framework-independent libraries. Exclude React runtimes, wrappers, compatibility layers and embedded components. |

## Working design for review

These are recommendations. M00 records which to adopt, which to change and how to validate the rest. The working name is **AntiGem API Mock**. Candidate executable name `antigem-mock`.

| ID | Proposed default | Reason and review trigger |
| --- | --- | --- |
| R01 | Rust library plus independent binary, Tokio, Axum and lower-level HTTP control for fault tests | Keep the small headless build usable without a UI toolchain. Revisit when protocol conformance or resource measurements demand it. |
| R02 | Shared typed scenario plan, adapter-owned wire format, retained native fields | Express a tool loop once and preserve provider-only behavior. A new format may need a new event type. |
| R03 | Versioned JSON data model with a safe YAML subset, JSON Schema and visual editor | One round-trip contract for humans and automation. Evaluate expression support against boundedness and diagnostics. |
| R04 | Vite build with pnpm for the SolidJS and TypeScript studio, assets embedded in an optional build | Evaluate keyboard editing, bundle size and graph library licensing before adoption. Keep a minimal text inspector available. |
| R05 | Ephemeral runs and bounded in-memory state by default, opt-in SQLite for saved projects | Reproduction should not require a database service. Introduce migration, backup and restore tests with the first persisted format. |
| R06 | Local offline execution, separate control authority, no host effects by default | Real clients can act on a response. Treat workspace execution and model integrations as distinct permissions. |
| R07 | Deterministic clocks and actor-local randomness, explicit trace replay | Reproduce concurrent bugs without relying on wall time. Verify schedule replay and version mismatches. |
| R08 | Independent protocol fixtures and pinned SDK consumers | Avoid sharing client parser assumptions with the simulated provider. Refresh evidence when an SDK, route, capability or codec changes. |
| R09 | Single-user desktop first, headless CI at the same time | Start with Linux x86_64 as a candidate reference target, add Windows, macOS, ARM64 and a container according to measured support. |

## Decisions still needed

| When | Question | Evidence to gather |
| --- | --- | --- |
| M00 | Original project license, intended use by third parties and release name | Owner selection, naming conflicts, dependency and data notices, separation of third-party material. No project license selected in this plan. |
| M00 | Which versioned client/provider pairs define the first gate? | Confirm SDK base URL overrides, mock-key behavior, tool streams and the initial offline build matrix. |
| M00 | Build independently, wrap an existing component, or depend on a library? | Compare the same [acceptance cases](research/prior-art.md#evaluation) across candidates. Record cost, maintenance, license review and offline controls. |
| M01 | Minimum toolchain and feature split | Locked offline builds and minimal dependency report. Establish numeric resource budgets on a named host. |
| M14–M15 | Expression and templating engine | Limit CPU, allocations, output size, deep objects and evaluation scope. Reject ambiguous semantics. |
| M21 | Local dashboard origin and control authentication | Browser threat review, browser matrix and offline asset proof. |
| M30 | Which hosts can enforce isolation for real workspace effects? | Per-host denial and cleanup tests. Remain virtual on an unverified host. |
| M42–M43 | Extension runtime and separate inference bridge | Capability isolation, reproducibility boundaries and explicit opt-in. Avoid any automatic routing to remote services. |
| M49 | Release targets, packaging, signing and distribution | Reviewed release record per target. Publication needs separate owner authorization. |
