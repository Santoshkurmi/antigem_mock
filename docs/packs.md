# Replay packs

[Studio](dashboard.md) · [Server](server.md) · [Sample source](../examples/conversation.recording.json) · [Sample pack](../examples/conversation.pack.json) · [Privacy](safety.md#trace-privacy)

Turn a short synthetic conversation into an offline regression. The pack carries responses and separate expectations, so a failing example stays reproducible after review. Choose **Replay packs → Load example** as the owner to try three turns about a fictional order. Check the retained content, seal it and choose **Run offline**.

## Record a test

1. Start [the local preview](preview.md#start). Use a new instance for each trust boundary. Keep other traffic out of the test.
2. In **Replay packs**, choose **Capture for 5 minutes**. Mark only the requests to record with exactly one `x-mock-synthetic: true` header. The regular [inspection sample switch](dashboard.md) is independent.
3. Use a unique `x-mock-run` and `x-mock-actor` per conversation. Finished replies link to the previous recorded reply for that key, run and actor, in completion order. Untagged runs share a chain for the key. Use the links in the preview to resolve parallel branches.
4. Choose **Review captured turns** before expiry. Inspect all retained text, names, expectations and artifacts. Replace each `[REVIEW]` with invented content, then **Check draft**. Any edit resets the approval. **Seal reviewed pack** constructs a verified document in memory. Choose **Download pack** to save it deliberately.
5. **Stop and clear** discards the staging window including late completions and clears that tab's desk. Expiry removes staged samples. Each owner who copied a preview must clear their own desk or navigate away. Previously saved downloads remain under their owner's control.

Capture starts disabled. A window accepts 64 turns, at most 65,536 reply bytes each. Interrupted bodies, unsupported content, quota overflow and suspected credentials are skipped. Owner capture has access to opted-in requests from all keys on that instance. Use only synthetic participants. The simulator sees its own response body, which cannot prove a remote application consumed it.

The `logical-text/v1` profile keeps the last user text, provider, model, response text pieces, HTTP status and observed milliseconds. It handles common Chat, Responses, Messages and Gemini content forms. It discards headers, queries, opaque IDs, request files, derived expressions, metadata, native error details and non-text content. Do not use it to preserve tools, hidden reasoning, native event boundaries or timing on the wire. Use [the stream editor](stream-editor.md) for wire-level tests. A recording import never activates a scenario.

## CLI and CI

Use the [locked local build](replay.md#run-a-turn) and a private working directory. Every output filename must be new.

```sh
mock=target/release/antigem-mock
source=examples/conversation.recording.json
pack=examples/conversation.pack.json
"$mock" pack review "$source"
"$mock" pack inspect "$pack"
"$mock" pack run "$pack"
"$mock" pack rules "$pack"
"$mock" pack branch "$pack" 2
```

Only after reviewing the source, seal and compare a new copy.

```sh
mkdir -m 700 -p .private
"$mock" pack seal "$source" --reviewed --out .private/example.pack.json
"$mock" pack compare "$pack" .private/example.pack.json --strict
```

- `review` prints `recording`, filtered field paths, unresolved paths and an export gate. A nonzero exit indicates a problem, including unresolved markers. Detection covers common keys, secrets, URLs, local paths and long opaque values. It is heuristic. A human still needs to review free text. Never use production credentials or private transcripts.
- `run` compiles the enclosed rules locally, matches every input and checks each observed text and status. A failed expectation returns a nonzero exit and the affected turn IDs. No target server is contacted. Equal provider, model and prompt triples form a sequence in recording order. Rule extraction fails on a miss. The resulting `antigem.rules/v1` is separately reviewable in [Scenarios](authoring.md).
- `compare` detects the first differing input, output, expectation, file or length. Indices start at zero. `--strict` also checks segment boundaries and elapsed milliseconds. IDs are normalized at import, with references resolved against earlier request or response IDs. Volatile native values outside those links are dropped.
- `branch` prints a new editable recording through a one-based step. Change its `expected.text` to a deliberately different value, review again, seal and run. Use `pack minimize .private/failing.pack.json turn_2 --out .private/small.pack.json` to keep the failure and its predecessor chain, removing unreferenced artifacts. The reduced pack retains original turn IDs and must still fail at that ID. This is dependency-based reduction, with no claim of global minimality.

## File format and migration

`antigem.recording/v1` contains an ID, attribution, `turns` and optional text `artifacts`. The [example](../examples/conversation.recording.json) mixes native objects and explicitly authored text. Each turn accepts `prompt` or a native `request` and `parts` or a native `response`. Provide `expected: {"status":200,"text":"expected answer"}` to keep the answer and the oracle independent. Missing expectations use the observed text and status. An error record retains only its status.

For `antigem.recording/v0` documents with a `requests` array, run `pack review legacy.json`. Inspect the canonical `recording.turns` output, removed paths and normalized links. Use Studio's file selector to fix the draft or save just the reviewed `recording` object to a fresh file. Review the resulting v1 source again and seal it. Keep the original unchanged. A future or damaged sealed archive requires its original recording or a known good copy. Editing the version string or hashes cannot migrate it.

The `antigem.pack/v1` archive is one uncompressed JSON object. Input is limited to 1 MiB. A sealed pack is at most 750,000 compact bytes, with 128 turns, 24 response pieces per turn, 8 KiB per retained text field and 192 KiB combined turn text. The rule compiler also enforces its own limits. Each artifact is one uniquely named `.txt` or `.md` text value. Allow at most 16, each up to 8 KiB. Archive paths, symlinks, compression, scripts and native executables are unsupported. No entry is extracted or executed.

The manifest names the attribution, logical profile, exact dependencies, three allowed capabilities and SHA-256 checksums of normalized JSON for turns, expectations, rules and each artifact. Another checksum covers the manifest. This detects accidental changes. It does not authenticate the author. A loader re-derives the rules and compares them before use. Missing declared files or incompatible adapter pins permit inspection only. Unknown formats, unauthorized capabilities, malformed dependencies and checksum mismatches fail closed. Restore the reviewed source and the named files, reseal locally and compare with the original. No dependency is fetched.

## Local control and isolation

Only an owner may read or post to `/control/v1/packs`. GET shows the window, skipped and retained counts, and up to 16 recent rejections. POST uses an `action` with these additional fields.

| Action | Input |
| --- | --- |
| `start` | `seconds` from 1 to 900, fails if a window is open |
| `captured`, `clear`, `dismiss`, `example` | Preview staged turns, stop and purge, clear quarantine metadata, or read the sample |
| `review`, `seal` | `source` as an object, with `reviewed: true` for sealing |
| `inspect`, `run`, `rules` | `pack` as an object |
| `compare` | `pack`, `other` and boolean `strict`, combined request under 1 MiB |
| `branch`, `minimize` | `pack` plus `through` as a count or `target` as a failure ID |

Rejected control operations retain only a fixed reason and byte count. The active scenario stays intact. Offline CLI failures report only diagnostics. No quarantine copy of the original is written. If a file write is interrupted, inspect the partial destination and retry into a different new file.

The Linux [second-host check](../checks/guest.py) takes a trusted simulator binary and a local bootable x86-64 Linux kernel. Run `python3 -B checks/guest.py target/release/antigem-mock /path/to/local/kernel` in the isolated test environment with QEMU installed. It builds a temporary RAM filesystem from reviewed fixtures and the required runtime, boots an independent guest without network, disks or host shares, then compares inspection, extraction, re-sealing and replay with the host. It terminates the guest and removes the temporary filesystem.
