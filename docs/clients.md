# Client compatibility on Linux

**31 December 2026 · x86_64 · local fixtures** · [Run and limitations](../evidence.md#run-m47) · [First Python baseline](../research/compatibility.md) · [Independent contract](../checks/sdk-client/contract.json)

Use this matrix to select a client for an offline test. Each row applies to these exact package versions, routes and operations. The service uses synthetic models, fixed usage and disposable local keys. There is no inference, account access or live provider certification.

## Primary clients

| Client set | Chat and Responses | Messages | GenerateContent |
| --- | --- | --- | --- |
| CPython 3.14.10 | openai 3.76.1 | anthropic 2.25.0 | google-genai 3.12.0 |
| TypeScript 7.1.2 on Node 24.24.0 | openai 7.82.1 | @anthropic-ai/sdk 1.25.0 | @google/genai 3.12.0 |
| Prior TypeScript pins, same runtime | openai 7.81.0 | @anthropic-ai/sdk 1.24.0 | @google/genai 3.11.1 |

The [Python supervisor](../checks/clients.py) launches fresh servers for each set. The [TypeScript consumer](../checks/sdk-client/client.ts) receives only synthetic test keys and loopback targets over stdin. The [extended Python run](../checks/sdk.py) exercises more operations than the common comparison. Both use the actual SDK transport.

| Operation and version | Verified with all three sets | Additional Python evidence and limits |
| --- | --- | --- |
| [Chat Completions](preview.md), OpenAI v1 | Create, text SSE with final usage, two interleaved calls, 404, one 429 retry, interrupted body, consumer cancellation and a fresh success | Return reversed tool results, structured output, manual delivery, retry budgets and nonretryable refusal. [Raw frames](../checks/chat.py) |
| [Responses](responses.md), OpenAI v1 | Create, typed text deltas and completed usage, parallel calls with distinct item and call identifiers, unsupported background mode rejected | Store, get, continue, delete and verify 404. The pinned Python delete method returns no wire object. [Raw events](../checks/responses.py) |
| Open Responses v1 | Stateless create at `/openresponses/v1/responses` | No SDK streaming or storage claim for this path. Stored requests are refused locally. |
| [Messages](messages.md), 2026-10-21 | Create, text stream, tool assembly, usage, zero output limit rejected | Count tokens, cache fields, mixed blocks, thinking, partial arguments, overload and gateway checks. [Raw events](../checks/messages.py) |
| Messages, 2023-06-01 | Explicit header and create | Common text subset only. Gateway text also tested in Python. |
| [GenerateContent](gemini.md), v1beta | Generate, text SSE, usage, two function proposals, excessive candidate count rejected | Reversed tool receipts, count, candidates, safety and typed Interactions create, get, continue and stream. Automatic invocation disabled in the tool case. [Raw events](../checks/gemini.py) |
| GenerateContent, v1 | Explicit version and generate | Python count, candidates, safety and SSE. No local v1 Interactions claim. |
| [Discovery](catalog.md), three providers | Outside the shared comparison | Python list, detail, pagination and visible aliases as applicable. [Raw cases](../checks/discovery.py) |
| [Retrieval and decisions](retrieval.md) | Outside the shared comparison | Python OpenAI embeddings and decisions, Gemini decisions. Other services use [wire tests](../checks/retrieval.py). |

## What is compared

For seven plain POST operations per set, record the path, selected Messages version header and UTF-8 body at the SDK send boundary. Compare exact bytes first, then parsed objects. Both TypeScript versions must agree byte for byte. Python's Messages body orders max_tokens first. Its Google serializer includes spaces after separators. These two differences have explicit expectations. Keys, generated IDs, dates and transport headers are outside this body comparison. A byte added at the end must still fail.

Each family returns the two-piece greeting and reports seven synthetic tokens. A second scenario sends 96 indexed Unicode chunks totaling 35,616 UTF-8 bytes. The observer compares digests of the fully assembled text and checks that the server completed each delivery. These client cases complement the separate [1 GiB counting consumer](qualification.md).

| Stream | Python short / long events | TypeScript short / long events |
| --- | ---: | ---: |
| Chat | 5 / 99 | 5 / 99 |
| Responses | 10 / 104 | 10 / 104 |
| Messages | 9 / 197 | 7 / 101 |
| GenerateContent | 3 / 97 | 3 / 97 |

Counts describe SDK iterators. In particular, the Python Messages helper also yields synthesized text events. Count each language separately and compare final content across both. For all four families, require two ordered proposals with IDs 12 and 13 in the argument objects. No tool is executed. Error checks require the expected HTTP status and SDK class. Google uses ClientError in Python and ApiError in TypeScript. The server ledger must show the Chat 429 followed by one success, the interrupted delivery followed by recovery, and cancellation on the separately paced server.

Four deliberately changed expectations exercise the comparator. They alter usage, a single body byte, a tool argument and a long stream count. Each must fail independently.

## Reference clients and scope

The [offline gate](../checks/offline.sh) pins the independent wire consumers to the [reviewed source revision](../evidence.md#run-m47). These tests use standard-library readers unless a package is named.

| Profile | Evidence and boundary |
| --- | --- |
| [MCP](mcp.md#method-ledger) 2026-07-28 and 2025-11-25 | [Raw HTTP and stdio](../checks/mcp.py) plus [@modelcontextprotocol/client 2.6.0](../checks/mcp-client/test.mjs) for its declared exchanges. Sampling and elicitation require separate enablement. |
| [A2A 0.3.0, ACP v1, AG-UI core 1.0.9, mock-managed/v1](agent-protocols.md#method-and-event-coverage) | [Peer checks](../checks/agents.py) cover discovery, task progress, cancellation, approval and resume for the documented subset. No vendor-hosted execution. |
| [Cloud adapters](cloud.md), December 2026 revision 1 | [HTTP, event stream and SSE](../checks/cloud.py) for Bedrock, Azure, Vertex, Workers, Cohere and Mistral. Synthetic signing scope only. |
| [Local models](local-models.md) | [Lifecycle and wire clients](../checks/local.py) for Ollama 0.40.26, LM Studio 0.4.0, vLLM 0.36.0 and llama.cpp 1.2.0 fixtures. No engine installed. |
| [Media](media.md) and [duplex](realtime.md#revision-and-transport-matrix) | [Media reader](../checks/media.py), [duplex peer](../checks/duplex.py), websockets 17.4 for the OpenAI PCM exchange and [Chromium WebRTC](../studio/rtc.mjs) for the named fixture. Realtime is opt-in. |

**Unverified external clients.** No separately runnable AntiGem Agent build with a pinned version and test profile was identified in the available repositories. No external Agent test was executed. The local peer and scripted repair client cannot establish that result. For a future opt-in run use a fresh isolated project, disable ambient plugins, restrict egress to the one disposable server and compare the proposed change, approval, receipt and independently observed postimage. Refuse execution if client isolation cannot be verified. Rust, Go, JVM and .NET vendor SDKs are outside this request. The Rust simulator library has its own tests.

## Upstream review and retirement

- [OpenAI retired Assistants on 26 August 2026](https://developers.openai.com/api/docs/assistants/migration). It is excluded. Track [Responses migration](https://developers.openai.com/api/docs/guides/migrate-to-responses) separately from Chat, including item IDs and terminal events.
- [Claude's migration guide](https://platform.claude.com/docs/en/api/migration-2026-10-21) describes the new version. Keep both date headers explicit when comparing requests. The older common-subset fixture has no assigned local retirement date.
- [Google's version guide](https://ai.google.dev/gemini-api/docs/api-versions) documents the November 2026 switch to v1 by default. Always pass the version. Use the current Gen AI clients. [Legacy libraries](https://ai.google.dev/gemini-api/docs/libraries) were deprecated on 30 November 2025. The TypeScript test lock also contains deprecated node-domexception 1.0.0 as an indirect test dependency. Recheck on upgrades.

OpenAI 7.83.0 was excluded on 31 December 2026 after a clean install rejected its release age. Keep the normal pnpm release-age policy in place. Reconsider it in the next client review.

Freeze the last passing row and its client lock on drift. Quarantine any new failing combination with package version, profile, operation and date. Withdraw an existing row if its exact pins fail to reproduce. A replacement needs independent expectations and the paired client and protocol checks. No active client pin has a scheduled retirement in this review.

## Reproduce

Prepare [the offline toolchain](replay.md#reproduce-the-linux-gate), including the Studio and MCP test dependencies. Use the listed Node and Python versions in the isolated PATH. In an authorized dependency preparation step, install into clean, dedicated directories. The Python module destination must be an absolute private path outside the checkout.

```sh
pnpm --dir checks/sdk-client install --frozen-lockfile --ignore-scripts
uv pip install --python 3.14.10 --target "$MODULE_DIRECTORY" --require-hashes --only-binary :all: --no-deps -r checks/sdk-requirements.txt
bash checks/offline.sh
bash checks/sdk.sh "$MODULE_DIRECTORY"
```

The [wrapper](../checks/sdk.sh) starts an empty home and private namespace, runs the original Python suite, audits 75 integrity entries and the 55 installed Linux test packages, type-checks the client, and traces the differential suite separately. A missing dependency, unexpected version, fixture mismatch or off-target attempt fails the gate. If an old package remains in the pnpm directory after a pin change, repeat in a clean checkout. No provider key, proxy or real tool is required.
