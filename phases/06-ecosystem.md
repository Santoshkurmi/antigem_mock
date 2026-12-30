# 6 · Extended ecosystem

[Roadmap](../ROADMAP.md) · [Design](../research/providers.md) · [Common checks](../docs/verification.md) · [Progress](../progress.md)

**Milestone outcome** — Add compatible presets, native APIs, media and custom services with per-operation evidence.

<a id="m36"></a>

## M36 · Compatible presets and catalog maintenance

After [M35](../phases/05-agents.md#m35). Cover the [provider queue](../research/providers.tsv) by reusable profiles and exceptions.

- [x] **M36.1** Maintain a disposition per provider and operation. Start with OpenRouter, DeepSeek, Groq, xAI, Mistral, Together, Fireworks, Cerebras, NVIDIA, Qwen, MiniMax, Z.ai, Kimi and Perplexity. Distinguish chat compatibility, native extensions and unsupported login-only services.
- [x] **M36.2** Version URI templates, key placement, request fields, allowed parameters, model aliases, citations, reasoning fields, response IDs, cache fields, streaming errors, usage, tool behavior and discovery. Lint inherited presets for ambiguous precedence.
- [x] **M36.3** Add an offline source-update workflow with provenance, attribution, explicit import, drift reports, model additions and withdrawals, reviewed exceptions and reversible catalog activation. Preserve custom local models.
- [x] **M36.T** Validate every known ID has a disposition, compare all enabled presets against independent samples and test unsupported field, wrong key, hidden model, changed stream and rollback.
- [x] **M36.E** Publish claims by route and feature with evidence dates. Quarantine stale or failing presets without breaking the underlying family.

<a id="m37"></a>

## M37 · Native cloud and specialized protocols

After [M36](../phases/06-ecosystem.md#m36). Add adapters whose routing, framing or lifecycle differs from the primary four.

- [x] **M37.1** Implement Bedrock Converse, ConverseStream, InvokeModel and response stream with model-family mapping, regional paths, synthetic signing identities, event framing, tool results and guardrail errors. Include async invoke lifecycle. Refer bidirectional media to M41.
- [x] **M37.2** Add Azure deployment and version variants, Vertex project and location routing, Workers AI account profiles and gateway behavior. Simulate local identity errors, expiry and cross-project isolation without consulting metadata, cloud credential stores or real token services.
- [x] **M37.3** Add Cohere chat events and citations, Mistral fill-in-the-middle and provider-specific request extensions. Track each operation, SDK version and scope separately. Let users customize region, deployment, tenant and service tier.
- [x] **M37.T** Exercise each enabled native path with a pinned SDK or independent reference peer as declared. Test wrong deployment, invalid region, corrupted event frame, unauthorized tenant, incomplete tool and missing citation source.
- [x] **M37.E** Keep unsupported operations explicit. Disable an adapter whose SDK cannot be isolated, preserve local protocol fixture coverage and record the gap.

<a id="m38"></a>

## M38 · Local inference server profiles

After [M37](../phases/06-ecosystem.md#m37). Let clients test startup, model administration and streaming without loading weights.

- [x] **M38.1** Simulate Ollama discovery, show, chat, generate, embed, model lifecycle and newline-delimited streaming. Add LM Studio native REST, model status, stateful sessions and compatibility routes.
- [x] **M38.2** Model vLLM, llama.cpp and compatible server extensions, legacy completions, generation parameters, queue depth, warmup, capacity and optional metrics. Distinguish a virtual model install from an actual download.
- [x] **M38.3** Define unloaded, loading, available, busy, evicted, failed and stopped transitions. Simulate progress, memory pressure, load failure, concurrent pulls and restart using the shared clock.
- [x] **M38.T** Test a client listing and loading models, fragmented JSON lines, interrupted load, canceled generation, busy server, unsupported option and eviction. Confirm no weights, daemon settings or user model files are read or changed.
- [x] **M38.E** Record exact simulated versions and endpoints. Reset the virtual inventory and release only simulator resources.

<a id="m39"></a>

## M39 · Retrieval, document and decision services

After [M38](../phases/06-ecosystem.md#m38). Support deterministic applications beyond chat.

- [x] **M39.1** Implement ordinary, batched, contextualized and multimodal embedding fixtures, selectable dimensions, encoding, stable vectors and similarity-controlled examples. Add virtual collections, upsert, metadata filters, pagination, nearest-neighbor search and reranking.
- [x] **M39.2** Add file-search and citation fixtures, OCR pages, tables, bounding boxes and partial document failures. Use synthetic documents and report missing or outdated sources.
- [x] **M39.3** Implement moderation, classification, scoring, structured choices, OpenAI Decisions, Gemini decision profiles and System One after version review. Separate confidence returned to an app from a probability used to select a response.
- [x] **M39.T** Check fixed vectors, dimension mismatch, tied scores, empty search, mixed tenants, removed document, corrupted page, rejected input and inconsistent citation. Compare returned rankings with independently calculated examples.
- [x] **M39.E** Label synthetic ranking and classification quality explicitly. Rebuild the test index from the pinned data on failure.

<a id="m40"></a>

## M40 · Files, asynchronous jobs and media

After [M39](../phases/06-ecosystem.md#m39). Test apps that wait for results or move binary data.

- [x] **M40.1** Implement bounded uploads, references, download, expiry, deletion, ranges, multipart errors, fixture URLs confined to the test origin and safe artifact cleanup. Add file batches and background job status, polling, cancel, retry and local webhook inboxes.
- [x] **M40.2** Serve synthetic or user-supplied test images, image edits, progressive previews, inline or referenced media, cached content and video jobs. Model predict, long-running operations and asynchronous failures. Avoid fetching arbitrary URLs.
- [x] **M40.3** Add speech synthesis and transcription response fixtures, timecodes, subtitles, segments and binary streaming. Permit format-specific headers, content types and intentional corruption. Track byte and disk budgets across requests.
- [x] **M40.T** Check upload → processing → download, cancel during processing, expiry, wrong MIME, invalid range, oversized encoded input, duplicate webhook, failed delivery, job restart and cleanup. No third-party callback.
- [x] **M40.E** Verify the asset inventory and independent decoder checks. Expire pending links and delete unreferenced disposable artifacts.

<a id="m41"></a>

## M41 · Realtime sessions and bidirectional streams

After [M40](../phases/06-ecosystem.md#m40). Keep two-way media contracts separate from HTTP response streaming.

- [x] **M41.1** Implement versioned OpenAI Realtime and live session profiles, Gemini bidirectional content and Live Interactions, and Bedrock bidirectional invocation. Model negotiation, expiry, buffer append, turn boundaries, input acknowledgment and session updates.
- [x] **M41.2** Schedule concurrent audio, text, transcription and tool events. Simulate voice-activity boundaries, interruption, truncation, out-of-order arrival, packet loss, jitter, reconnect and slow consumers with generated timing markers.
- [x] **M41.3** Test native WebSocket and event stream framing. Keep WebRTC and other transports as distinct deliverables with local signaling, controlled peer fixtures and no public discovery. Track unsupported media features per client.
- [x] **M41.T** Run a pinned peer per claimed transport, interrupt speech with a tool, expire a session during playback, reorder frames, reconnect and verify bounded buffers and no duplicate turn.
- [x] **M41.E** Report negotiated media formats, timing tolerances and exclusions. Shut down peers and disable a failing transport without inventing equivalence.

<a id="m42"></a>

## M42 · Custom APIs and extension capabilities

After [M41](../phases/06-ecosystem.md#m41). Let users model an undocumented local service without changing the core.

- [x] **M42.1** Build a declarative route designer for method, path parameters, query, auth, request extraction, mapping, custom status, headers, body, event names, binary fixtures and response framing. Import a reviewed OpenAPI subset without remote references.
- [x] **M42.2** Map custom payloads to shared rules or allow exact native fixtures. Support JSON, SSE, NDJSON, arrays, length-delimited records and custom event templates. Protect management routes, header framing and resource limits.
- [x] **M42.3** Provide a versioned extension interface. Evaluate optional WebAssembly with no ambient access, explicit inputs and outputs, memory and instruction quotas, timeout, deterministic imports and operator approval per module digest. No automatic plugin loading from packs.
- [x] **M42.T** Model a custom route end to end. Deny route collisions, remote references, forbidden headers, runaway generation, oversized memory, undeclared capability and incompatible ABI. Verify the browser designer survives round-trip.
- [x] **M42.E** Keep declarative behavior available without extensions. Quarantine a failing module and restore the prior revision.

<a id="m43"></a>

## M43 · Optional local inference bridge

After [M42](../phases/06-ecosystem.md#m42). Use a separately authorized local model when a human wants less scripted behavior.

- [x] **M43.1** Place inference in an optional companion process with explicit local destination allowlist, separate startup, plain-language disclosure preview, timeout, workload and cancellation limits. No inherited credentials, public routing or automatic fallback.
- [x] **M43.2** Allow a selected local model to generate drafts, play a user or return a structured action proposal. Validate its output against the same scenario and tool policy. Treat generated instructions as untrusted.
- [x] **M43.3** Mark generated runs as non-deterministic, record model and configuration identity with consent, offer redacted review and freeze approved results as portable offline fixtures. Keep the core CI suite model-free.
- [x] **M43.T** Test with an isolated fake inference peer, unavailable endpoint, refusal, malformed reply, attempted policy change, timeout, cancel and frozen replay. Record actual local model evidence separately if authorized.
- [x] **M43.E** Demonstrate that removing the companion makes live inference unreachable and leaves all deterministic scenarios usable.
