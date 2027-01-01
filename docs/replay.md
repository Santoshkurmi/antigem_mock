# Offline replay v1

For multiple actors, decision archives and live time controls, see [virtual time and decision replay](timeline.md).

[Home](../README.md) · [Reference script](../fixtures/turn.json) · [Expected JSON Lines](../fixtures/expected.jsonl) · [JSON Schema](../schemas/v1.json)

## Run a turn

Prepare the [reference Rust toolchain](../checks/rustc.version) including Cargo, rustfmt and Clippy. For a server build provide the SQLite development library and pkg-config. Use an existing approved package cache or run `cargo fetch --locked` during an authorized dependency preparation step. The commands below resolve offline from the workspace root. No model account or local daemon is required.

```sh
cargo build --locked --offline --release
target/release/antigem-mock validate fixtures/turn.json
target/release/antigem-mock replay fixtures/turn.yaml
target/release/antigem-mock replay fixtures/turn.json | diff - fixtures/expected.jsonl
```

The sample advances 20 virtual milliseconds and emits one text action and one finish action. It does not sleep. The final line is the receipt. The standalone command processes one supplied script in memory. It never looks up a provider or runs a tool. `--metrics` after the file prints Linux process high-water RSS in KiB to stderr. Use a JSON file and `--no-default-features` to remove YAML.

## Wire rules

The top-level schema discriminator is exactly `antigem.mock/v1`. Require an ASCII run, actor and request ID of 1–64 letters, digits, underscores or hyphens. The input and model are synthetic. Model length is 1–256 UTF-8 bytes. The request's stream flag records caller intent. The replay output is always newline-delimited JSON. Unknown fields, extra documents, unsupported versions and duplicate keys are rejected. All discriminators are exact.

The script declares required capabilities once. The engine accepts text, delay and fault. Reserved tools and reasoning names fail capability negotiation until implemented. An action must declare the relevant capability. Require exactly one final finish or fail action. Events retain the action, identity, zero-based sequence and virtual time after any delay. Faults distinguish throttled, unavailable and interrupted. An interrupted stream cannot claim completion. Receipts count accepted events only. Refusal by a sink cancels before the next event. An I/O error gives no successful receipt.

A new plan is validated before replacing an old one. A failed edit leaves the previous plan intact. This API has no persistent state and makes no claim about recovery across process termination. Later scenario drafts in `examples/` have a different input shape. Use `fixtures/` for this contract.

| Resource | Initial ceiling |
| --- | --- |
| Script, total text emitted | 1 MiB each. JSON framing and diagnostic bytes are separate. |
| Decoded string or key | 64 KiB, including multibyte characters |
| Value nodes, nesting, actions | 16,384 nodes including containers, depth 24 with root at 0, 512 actions |
| Time | 60,000 virtual ms. CLI test timeout 5 seconds wall time. |
| Active replay and artifact writes | One per CLI process, zero automatic artifact bytes |
| Reference test process | 64 MiB address-space ceiling for the untraced Linux sample, including a 64 MiB RSS rejection threshold. The library bounds inputs and emits incrementally. Its caller owns process limits. |

Validate the schema for structure, then apply byte limits, capability checks and terminal ordering. The schema's character count cannot measure arbitrary UTF-8 byte length. The YAML path accepts a single document, scalar keys and a JSON-like scalar subset. Quote numeric-looking strings. Tags, merge keys, anchors, aliases and version directives are unavailable. A minimal build rejects YAML. Unknown user input never appears in parse diagnostics.

Exit 0 for a valid check or successful replay, 1 for a scripted unsuccessful outcome, 2 for invocation, contract or I/O errors. Stable diagnostics include `invalid_contract`, `unsupported_capability`, `duplicate_key`, `invalid_terminal`, `duration_limit` and `input_limit`. Keep scripts synthetic. Text in a valid script intentionally appears on stdout.

## Reproduce the Linux gate

Install the [reference readers](service-reference.md) with `pnpm --dir checks/reference-client install --frozen-lockfile --ignore-scripts` and the independent Socket.IO reader with `pnpm --dir checks/io-client install --frozen-lockfile --ignore-scripts`. Prepare the test-only MCP client with `pnpm --dir checks/mcp-client install --frozen-lockfile --ignore-scripts` before entering the isolated gate. See [MCP verification](mcp.md#verify-locally).

Use the pinned rustup toolchain, an offline Cargo registry, Bash, Python 3.11 or newer, util-linux with unprivileged user and network namespaces, iproute2, and strace on PATH. From M30 the full target gate also runs the [Linux workspace checks](workspaces.md#target-and-limits) with the tested Bubblewrap profile, outside the nested Cargo namespace. M40 adds [FFmpeg as a test-only decoder](media.md#asset-provenance-and-checks). M46 also uses a separate mount namespace and util-linux mount and umount for the [full-disk check](boundary-review.md#failure-and-resource-checks). Use Node 24 with native TypeScript support for the Studio export audit. The optional independent schema check used Python jsonschema 4.26.0. It is outside the product dependency graph.

```sh
bash checks/offline.sh --clean
bash checks/offline.sh
python3 -B checks/schema.py
git diff --cached --check
```

The full gate also requires the [prepared studio dependencies](preview.md#start) for the embedded inspector. The clean gate uses a new temporary target directory. The second gate uses the normal build cache. Both run two locked release builds per selection, static checks, Rust and CLI tests, an empty-registry failure, a blocked connection control and separate resource checks. The child inherits only named settings and the compiler path. Only the package registry is shared with the developer. Incremental builds keep a dedicated Cargo cache under the target directory and reject local Cargo credentials and configuration there. The runtime home, vault and configuration directories are fresh. The namespace contains only loopback. This isolates network traffic and test state, not arbitrary host files. Tests use synthetic inputs only.

After a dependency change inspect `cargo metadata --format-version=1 --locked --offline --all-features` and third-party obligations before regenerating the [dependency ledger](../release/dependencies.tsv) with `python3 -B checks/dependencies.py --write`. The [release manifest](../release/manifest.json) reserves a versioned identity for later qualification and has no release claims.
