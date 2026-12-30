# Provider and operation research ledger

[Roadmap](../ROADMAP.md) · [Provider queue](providers.tsv) · [Existing simulators](prior-art.md) · [Evidence rules](../docs/verification.md)

**M00 research baseline · 29 December 2026.** [First target contracts](first-target.md) · [Source pins](references.tsv). The seven endpoints in the first developer preview are scoped separately from future adapter work. The [M03 discovery evidence](../evidence.md#run-m03) supersedes the initial research status for six operations. Track subsequent [generation evidence](compatibility.md) separately.

## Provenance and interpretation

The [TSV](providers.tsv) contains ID, source membership, v2 chat record count, v2 route labels, review disposition, evidence, provider owner phase and outstanding gap. It was projected from the metadata in AntiGem Agent's `providers/catalog/index.tsv` at revision `33de5f3dfe4a1acd7c17d97473b29225c8cf7d4e`. Its December 27 inventory recorded these two inputs. Preserve the [Models.dev notice](models-dev-LICENSE.txt). No provider SDK, plugin code, client secrets or live endpoint grants are included.

| Source | IDs | Model records | Reported source SHA-256 |
| --- | ---: | ---: | --- |
| [Models.dev v1](https://models.dev/api.json) | 330 | 10,871 | `5d31be514fc4864ddee953faf2dee5845f34e0819623b6a43d1dd58db0906f9c` |
| [OpenCode v2 query](https://models.opencode.ai/experimental/v2.0/api.json?type=chat,decision,image,video,realtime,embedding,transcription,speech&include=openai-codex,openai-chatgpt) | 336 | 12,119 | `439d30f1d642cb4c89f348be5477a32c8fb1c77c2353aec26012aeba47c51deb` |

There are 328 common IDs, two v1-only identifiers requiring alias review and eight v2-only IDs. A dash denotes a missing v2 record. The union is 338 identifiers, not a count of companies. The same model can appear under multiple accounts, vendors and operations. A provider's route list is a union across its models. Do not assign every listed route to every model.

The source ledger reported 10,328 of 10,508 v2 chat records named at least one foundation format. Of the remaining 180, 162 listed only Converse. This prioritizes the first four and Bedrock. That model-level overlap cannot be recomputed from the provider-level TSV. Recheck the original model data before refreshing those counts. Preserve old revisions, deduplicate by declared identity, compare licensing and route changes, review the diff and support rollback. Never refresh online during a test.

## Routing the queue

M03 owns initial discovery for openai, anthropic and google. Two v1-only entries require alias review and two subscription identities are excluded from emulation. The remaining 331 are deferred with specific follow-up owners. Each provider/label pair inherits its provider source and disposition from the TSV plus its operation owner, primary source lead and critical case from the matrix below. M06 covers only OpenAI Chat Completions on the openai profile. Every other pair remains deferred until its adapter **and** provider review. The absence of a label is not evidence that a vendor lacks an operation.

For the 29 route entries the pin is named `route-<label>` in the reference ledger. A reachable source does not settle an ambiguous mapping. In particular, native Workers AI, Vertex predict, System One, live transports and decision endpoints require route-specific review. Check SDK method, version, transport and returned fields before promotion. Keep subscription services excluded unless a separately reviewed authorized contract exists.

## Operation matrix

Each row maps a source label to a phase and a question to answer with a versioned fixture. Counts refer to distinct v2 provider IDs mentioning that label. The source label may be an abstraction over several HTTP operations. Resolve the actual version, route and wire format before claiming support.

| Source label | IDs | Phase | Reference and critical case |
| --- | ---: | --- | --- |
| `chat-completions` | 320 | M06 | [Chat](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create) · fragment multiple choices, assemble tool arguments, optional usage and final marker |
| `responses` | 82 | M07 | [Events](https://developers.openai.com/api/docs/guides/streaming-responses) and [state](https://developers.openai.com/api/docs/guides/conversation-state) · distinguish item, call, response and prior response IDs |
| `messages` | 87 | M08 | [Message streaming](https://platform.claude.com/docs/en/build-with-claude/streaming) · block lifecycle, partial input, pings and midstream errors |
| `generate-content` | 10 | M09 | [GenerateContent](https://ai.google.dev/api/generate-content) · model URL, blocked prompt, function parts, candidate finish and usage |
| `interactions` | 4 | M09 | [Interactions](https://ai.google.dev/gemini-api/docs/interactions) · stateful continuation and step identity |
| `converse` | 1 | M37 | [ConverseStream](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_ConverseStream.html) · typed event boundaries and service exceptions |
| `invoke-model` | 1 | M37 | [InvokeModel](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModel.html) · model-specific body, content type and response stream |
| `workers-ai-run` | 2 | M37 | [Workers AI](https://developers.cloudflare.com/workers-ai/configuration/open-ai-compatibility/) · verify native paths separately from compatibility endpoints |
| `cohere-chat` | 1 | M37 | [Chat stream](https://docs.cohere.com/v2/reference/chat-stream) · citations, multiple tools, native events |
| `fim` | 1 | M37 | [Fill-in-the-middle](https://docs.mistral.ai/api/endpoint/fim) · prefix, suffix, stops and streamed completion |
| `embeddings` | 47 | M39 | [Embedding API](https://developers.openai.com/api/docs/guides/embeddings) · dimensions, batch order and encoding |
| `embed-content` | 2 | M39 | [Gemini embeddings](https://ai.google.dev/gemini-api/docs/embeddings) · multimodal input, task and batch behavior |
| `contextualized-embeddings` | 1 | M39 | [Perplexity API overview](https://docs.perplexity.ai/docs/getting-started/overview) · chunk groups, nesting and index alignment |
| `ocr` | 6 | M39 | [Document processing](https://docs.mistral.ai/capabilities/document_ai/basic_ocr) · tables, missing pages, image references |
| `moderations` | 2 | M39 | [Moderation](https://developers.openai.com/api/docs/guides/moderation) · per-input flags and scores |
| `systemone` | 34 | M39 | [System One](https://docs.system-one.dev/en/docs/api) · verify exact mapping for each source, choices and scores |
| `decisions` | 7 | M39 | [Decisions](https://developers.openai.com/api/docs/guides/decisions) · options, constrained result and confidence |
| `gemini-decisions` | 2 | M39 | [OpenCode routing](https://github.com/anomalyco/opencode/blob/dev/packages/ai/README.md) · resolve native Google and Vertex contracts separately before implementation |
| `images` | 39 | M40 | [Images](https://developers.openai.com/api/docs/guides/image-generation) · multipart edits, partial generation and download expiry |
| `videos` | 29 | M40 | [Video jobs](https://ai.google.dev/gemini-api/docs/video) · pending, completion, failure, cancellation and artifact cleanup |
| `speech` | 27 | M40 | [Speech output](https://developers.openai.com/api/docs/guides/text-to-speech) · byte formats, headers and interrupted body |
| `transcriptions` | 38 | M40 | [Transcription](https://developers.openai.com/api/docs/guides/speech-to-text) · upload, segments, timestamps and errors |
| `start-async-invoke` | 1 | M40 | [Async invoke](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_StartAsyncInvoke.html) · job ID, state and synthetic storage references |
| `predict` | 1 | M40 | [Vertex routing](https://docs.cloud.google.com/vertex-ai/generative-ai/docs/model-reference/inference) · identify publisher-specific predict contract before adapting |
| `realtime` | 8 | M41 | [Realtime](https://developers.openai.com/api/docs/guides/realtime) · setup, session updates and interruption |
| `live` | 5 | M41 | [Realtime conversations](https://developers.openai.com/api/docs/guides/realtime-conversations) · verify actual transport and aliases per provider |
| `bidi-generate-content` | 2 | M41 | [Gemini Live](https://ai.google.dev/gemini-api/docs/live) · two-way audio, tool results and turn boundaries |
| `live-interactions` | 1 | M41 | [Live options](https://ai.google.dev/gemini-api/docs/live) · distinguish WebRTC and WebSocket evidence |
| `invoke-model-with-bidirectional-stream` | 1 | M41 | [Bidirectional invocation](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModelWithBidirectionalStream.html) · concurrent directional streams, terminal exceptions |

## Additional contracts beyond the labels

- **Discovery and identity, M02–M03.** Compare [OpenAI](https://developers.openai.com/api/reference/resources/models/methods/list/), [Claude](https://platform.claude.com/docs/en/api/models/list) and [Gemini](https://ai.google.dev/api/models). Test key placement, versions, aliases, pagination, hidden deployments, empty catalogs, local-only models and permission changes. A manually configured model need not appear in a public feed.
- **Execution, M07–M13.** Compare [Open Responses](https://www.openresponses.org/specification), [function events](https://developers.openai.com/api/docs/guides/function-calling), [structured output](https://developers.openai.com/api/docs/guides/structured-outputs), [fine-grained tools](https://platform.claude.com/docs/en/agents-and-tools/tool-use/fine-grained-tool-streaming) and [stop handling](https://platform.claude.com/docs/en/build-with-claude/handling-stop-reasons). Check no text, forced tool, partial JSON, missing terminal, pause and parallel IDs.
- **Reasoning, M11.** [OpenAI summaries](https://developers.openai.com/api/docs/guides/reasoning), [Claude blocks](https://platform.claude.com/docs/en/build-with-claude/extended-thinking) and [Gemini thoughts](https://ai.google.dev/gemini-api/docs/thinking) need separate rules. Include synthetic opaque placeholders, scope, ordering, echo and expected rejection. Never claim authentic provider signatures or hidden reasoning.
- **Limits, M19–M20.** Test [Claude errors](https://platform.claude.com/docs/en/api/errors), [token counts](https://platform.claude.com/docs/en/build-with-claude/token-counting), [prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) and [Gemini caching](https://ai.google.dev/gemini-api/docs/caching). Include cooldowns, simultaneous quota use, changing prefixes, tenant separation and partial charges.
- **Hosted operations, M28–M35.** Distinguish [MCP tools](https://developers.openai.com/api/docs/guides/tools-connectors-mcp), [patches](https://developers.openai.com/api/docs/guides/tools-apply-patch), [AG-UI events](https://docs.ag-ui.com/concepts/events) and [agent protocols](../docs/agents.md#protocol-scope) from application-run tools.
- **Cloud, M37.** Record [Azure version differences](https://learn.microsoft.com/en-us/azure/ai-foundry/openai/api-version-lifecycle), region, deployment, project, provider-hosted tools, cloud auth fixtures and [Bedrock response streams](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModelWithResponseStream.html).
- **Local, M38.** Cover [Ollama NDJSON](https://docs.ollama.com/api/streaming), [LM Studio lifecycle](https://lmstudio.ai/docs/developer/rest), [vLLM compatibility](https://docs.vllm.ai/en/stable/serving/online_serving/openai_compatible_server/) and [llama.cpp server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md). Include unloaded, warming, canceled and evicted states.
- **Extended operations, M39–M40.** Add [rerank](https://docs.cohere.com/v2/docs/rerank-overview), [batch](https://developers.openai.com/api/docs/guides/batch), [background](https://developers.openai.com/api/docs/guides/background), [webhooks](https://developers.openai.com/api/docs/guides/webhooks), upload, delete, expiry and vector storage. Deliver callback fixtures only to a dedicated test sink.

## M36 preset research

The frozen TSV and operation owners above preserve the initial research decisions. For the 30 December update, use [the local preset ledger](preset-coverage.tsv) and [enablement contract](../docs/presets.md). Run `python3 -B checks/provider_queue.py` to print all 762 provider-operation dispositions and the two unresolved aliases. It joins the original IDs with primary protocol evidence and 14 compatible subsets. Other operations stay deferred, and the two subscription identities remain excluded. Keep this mapping independent of model availability and the original attribution.

Check each provider's actual model and route, authentication syntax, URL handling, unsupported parameters, error body, usage accounting and stream terminal. A vendor with a standard client library can still need native extensions. Start with these documentation entry points.

| Group | Initial sources | Compatibility question |
| --- | --- | --- |
| Gateways and inference | [OpenRouter](https://openrouter.ai/docs/api/reference/streaming), [Groq](https://console.groq.com/docs/openai), [Together](https://docs.together.ai/docs/inference/sdk-integrations), [Fireworks](https://docs.fireworks.ai/tools-sdks/openai-compatibility), [Cerebras](https://inference-docs.cerebras.ai/) | Which optional parameters, comments, provider fallbacks and midstream errors must a client handle? |
| Specialized model behavior | [DeepSeek](https://api-docs.deepseek.com/guides/thinking_mode/), [xAI](https://docs.x.ai/developers/rest-api-reference/inference/responses), [Mistral](https://docs.mistral.ai/api/endpoint/fim), [Perplexity](https://docs.perplexity.ai/docs/getting-started/overview) | Which reasoning fields, search results, native operations and citations differ by route? |
| Alternate hosts | [NVIDIA](https://docs.nvidia.com/nim/large-language-models/reference/api-reference), [Qwen](https://www.alibabacloud.com/help/en/model-studio/qwen-api-reference), [MiniMax](https://platform.minimax.io/docs/api-reference/text-openai-api), [Z.ai](https://docs.z.ai/api-reference/introduction), [Kimi](https://platform.moonshot.ai/docs/overview) | Which region, service prefix, model mapping, compatibility family and version should be used? |

## Native cloud subsets

The [M37 operation ledger](../docs/cloud.md) covers nine additional inventory pairs, including both Bedrock text operations and the separate async lifecycle. Use the Workers gateway Chat path only for the gateway subset. SDK certification, credentials and cloud provisioning remain excluded. The [queue join](../checks/provider_queue.py) marks only the reviewed pairs.

## Local profiles

See the [M38 simulated version matrix](../docs/local-models.md#tested-route-subsets) for Ollama, LM Studio, vLLM and llama.cpp. The local Ollama fixture is separate from the ollama-cloud inventory entry. The LM Studio Chat subset has a matching inventory pair.

## Retrieval and decision subsets

The [M39 reference ledger](../docs/retrieval.md) covers the enabled operation shapes, including the separate Gemini developer and project-scoped Decisions routes. System One is a standalone contract fixture. A System One label in the inventory does not establish support for that provider's mapping.

## File and media subsets

The [M40 fixture ledger](../docs/media.md#media-profiles) distinguishes the OpenAI-shaped image and audio subsets from local file, video, prediction and caching jobs. Do not use a local polling result to promote an external video or prediction route.

## Realtime subsets

The [M41 transport matrix](../docs/realtime.md#revision-and-transport-matrix) covers five inventory pairs. WebSocket and HTTP event-stream tests are independent of the isolated in-browser WebRTC check. No provider WebRTC endpoint or cloud SDK transport is claimed.

## Audit record for each operation

Write one row per provider × route × operation × transport × profile version. Include source URL and observed date, pinned revision, method, path, auth placement, discovery, request and result schema, optional fields, capability-dependent defaults, state retention, event grammar, error and retry hints, limits, cancellation, cost semantics, success and negative fixtures, client version, evidence reference, owner and next review. Enumerate account-only features and unsupported shapes. Use the actual official contract or record the specific unknown.

Separate catalog status (unreviewed, alias review, mapped, partial, deferred, retired) from evidence (none, fixture, loopback, independent SDK, authorized external). Do not upgrade an entire provider because one client parsed text. A regression downgrades only the affected cells and links the invalidated evidence. No external account is required for local compatibility testing.
