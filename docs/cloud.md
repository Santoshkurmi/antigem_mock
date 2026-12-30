# Native cloud fixtures

[Local server](server.md) · [Profile example](../examples/cloud.json) · [Independent reference clients](../checks/cloud.py) · [Operation ledger](../research/providers.md)

Use these opt-in data routes to test regional routing, binary or text event decoding, identity failures and asynchronous work. The server generates fixed synthetic replies. No cloud SDK, external account, credential store, metadata service, token endpoint, DNS lookup or storage bucket participates.

## Bind an identity

1. Start `antigem-mock serve`. On the owner listener POST `{"ttl_seconds":600,"scopes":["cloud"],"label":"123456789012"}` to `/control/v1/keys`. Omit provider and models. Keep the bearer in the isolated caller only.
2. GET `/control/v1/cloud` with the owner bearer. Read the current revision. Use the [example profile](../examples/cloud.json), substituting the issued key ID. The tenant must match the key's label.
3. POST `{"action":"bind","expected":0,"profile":...}` there with the actual revision and profile object. Configure a region from us-east-1, eu-west-1 or ap-south-1, a project location, a deployment, an account gateway and a tier from default, priority or flex. Limit services to the ones under test. The profile's TTL is 1–86,400,000 provider milliseconds. Normal key expiry and revocation still apply.
4. Send JSON requests to the numeric loopback data listener using `Authorization: Bearer` and the synthetic test key. Every path below includes a local namespace. Omit real provider secrets and ambient credential discovery.

A fresh server has zero tenants. Each of at most 32 profiles belongs to exactly one key. An unbound, expired or unauthorized profile is refused. A hidden project, account or deployment returns a missing route. Bodies are limited to 64 KiB for these fixtures. Error bodies use local diagnostic codes except for the modeled Bedrock guardrail validation error. No automatic retry or silent vendor fallback occurs.

## Bedrock Runtime

Use `/cloud/bedrock/{region}` as the base. Include exactly one `x-mock-signing-scope` header such as `123456789012/us-east-1/bedrock/aws4_request`. The server checks the synthetic signing identity against the bound tenant and region. It does not accept AWS credentials, create signatures or authenticate SigV4. A reference peer uses this test-only convention. Automatic cloud SDK discovery is unsupported.

| Method and suffix | Fixture input | Observable result |
| --- | --- | --- |
| POST `/model/{model}/converse` | amazon.nova-lite-v1:0 or anthropic.fixture-v1. Final user block with text, optional inferenceConfig.maxTokens, serviceTier.type, toolConfig and guardrailConfig. | Assistant message, stop reason, usage, metrics and selected tier. |
| POST `/model/{model}/converse-stream` | Same models and input | messageStart, optional contentBlockStart for a tool, contentBlockDelta, contentBlockStop, messageStop and metadata |
| POST `/model/{model}/invoke` | amazon.titan-text-lite-v1 with inputText, or anthropic.fixture-v1 with anthropic_version bedrock-2023-05-31, user message and max_tokens | Titan results or an Anthropic message |
| POST `/model/{model}/invoke-with-response-stream` | Same invocation bodies | Binary chunk events with base64-encoded native JSON payloads |
| POST `/async-invoke` | clientRequestToken, modelId amazon.mock-video, modelInput.prompt and the fixed synthetic output location below | One invocationArn per token and request. A changed retry conflicts. |
| GET `/async-invoke/{invocationArn}` | Same identity and region, raw ARN or fully escaped separators | InProgress, then Completed after 100 virtual ms, or Failed for prompt fail |

For a tool exchange, request `use tool` with a read_note toolSpec and an object input schema. Assemble both input fragments before returning a user toolResult with the issued toolUseId, status success and exactly one text block. The reference accepts at most 32 outstanding calls. A malformed or foreign result cannot consume the call. Unknown guardrails return ValidationException. The fixture guardrailIdentifier `fixture`, guardrailVersion `1` and text `blocked` produce guardrail_intervened.

Both streaming operations return `application/vnd.amazon.eventstream`. The separate Python decoder checks lengths, big-endian prelude and message CRCs, typed string headers, JSON bodies and ordering after seven-byte reads. Send `x-mock-frame: corrupt` to damage the final checksum. The corrupt branch does not register or consume a tool. Frames are finite fixtures, without live generation pacing.

Async outputDataConfig must be `{"s3OutputDataConfig":{"s3Uri":"s3://mock-only/result"}}`. This is an inert field. Neither video generation nor bucket access is performed. A tenant retains at most 32 jobs. The test disconnects before reading the receipt, retries and checks the independent owner job count.

Reference surface reviewed 30 December 2026 against [Converse](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_Converse.html), [ConverseStream](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_ConverseStream.html), [InvokeModel](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModel.html), [response streaming](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModelWithResponseStream.html), [start](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_StartAsyncInvoke.html), [get](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_GetAsyncInvoke.html) and [event-stream framing](https://smithy.io/2.0/aws/amazon-eventstream.html). Bidirectional invocation has separate transport requirements.

## Other reference paths

All rows are POST. The December 2026 fixture revision is 1. Azure, Workers gateway and Mistral streams use data-only SSE with DONE. Cohere sends named SSE events. Vertex emits a finite SSE candidate with a finishReason. Do not infer equivalence to an SDK, live service or actual model from these checks.

| Reference | Path after `/cloud/` | Tested subset and exception |
| --- | --- | --- |
| [Azure](https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference) | `azure/{tenant}/openai/deployments/{deployment}/chat/completions?api-version=2024-06-01` or 2024-10-21 | Single text user message, JSON and stream. Wrong deployment and unknown API version refused. |
| Azure v1 | `azure/{tenant}/openai/v1/chat/completions` | Supply deployment as model, no query. Bearer only. |
| [Vertex](https://cloud.google.com/vertex-ai/generative-ai/docs/reference/rest/v1/projects.locations.publishers.models/generateContent) | `vertex/v1/projects/{tenant}/locations/{location}/publishers/google/models/fixture:generateContent` | User contents, text parts, optional generationConfig.maxOutputTokens, candidate and usage. Use `streamGenerateContent?alt=sse` for SSE. |
| [Workers AI](https://developers.cloudflare.com/workers-ai/get-started/rest-api/) | `workers/client/v4/accounts/{tenant}/ai/run/@cf/mock/fixture` | Prompt to native result.response, JSON only |
| [Workers gateway](https://developers.cloudflare.com/ai-gateway/usage/providers/workersai/) | `workers/client/v4/accounts/{tenant}/ai/v1/chat/completions` | Require cf-aig-gateway-id and model @cf/mock/fixture. JSON or stream. The synthetic cache marks exact repeats with HIT and resets after 64 distinct request fingerprints. |
| [Cohere](https://docs.cohere.com/v2/reference/chat-stream) | `cohere/v2/chat` | Model command-fixture. For text cite supply document ID note and data.text `Local fixture`. Optional accurate citation mode. Check citation offsets, document association and message, content and citation events. Missing source fails. |
| [Mistral](https://docs.mistral.ai/api/endpoint/fim) | `mistral/v1/fim/completions` | Model codestral-fixture. Prompt `return a ` and suffix ` b;` yield the missing plus sign. Optional unsigned random_seed, JSON or stream. Other prompts fail locally. |

## Disable and restore

POST `{"action":"switch","expected":1,"service":"cohere","disabled":true}` on the owner cloud route, substituting the current revision. Other adapters continue. Switching a service back on preserves unexpired state. Disable any path whose intended client cannot be isolated. The reference checks require no SDK installation.

Inspect pending tools, job counts, deadlines and cache sizes before using `{"action":"drop","expected":2,"key_id":2}`. Dropping or rebinding a profile clears its in-memory state, even if the new settings match. Restart clears all bindings. There is no durable acknowledgment store. Start from a fresh fixture if a previous session cannot be reconciled.
