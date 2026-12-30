# Virtual local model hosts

[Service setup](server.md) · [Provider matrix](../research/providers.md) · [Independent client](../checks/local.py)

These profiles share an in-memory inventory per test identity. They serve fixed text and two-dimensional test vectors. No weights, user model files, plugins, daemon configurations, GPU settings or real inference servers are involved. Model names never resolve to filenames or URLs.

## Start a node

1. Start `antigem-mock serve`. Use the owner key on the control listener to POST `{"scopes":["local"],"ttl_seconds":600}` to `/control/v1/keys`. Omit provider and models.
2. GET `/control/v1/local` for its revision. POST the following JSON there, substituting the new numeric key ID and current revision.

```json
{"action":"start","expected":0,"key_id":2,"memory":6,"metrics":true}
```

3. Use the issued test bearer on the data listener. GET `/local/ollama/api/tags`. The tiny model starts installed but unloaded. POST `{"model":"tiny"}` to `/local/ollama/api/generate` to warm it up. POST `{"model":"tiny","prompt":"hello"}` to the same path and consume the two newline-delimited JSON records through the final done flag.

The three model identifiers are tiny, medium and broken. The first and last reserve two virtual units each. Medium reserves four. The broken model always fails loading. A pull is a virtual install and warmup, with no actual download. Up to 32 nodes can be active. Each has a 2–8 unit budget, default 6. Metrics default off.

## States and controls

Each warmup reserves its full size before returning progress. After 100 provider milliseconds it becomes available or failed. The inventory exposes unloaded, loading, available, busy, failed, evicted and stopped states. A generation holds the model busy for 30 provider milliseconds. Concurrent pulls of different models are allowed if they fit. Memory pressure evicts least recently admitted idle models in stable order. Busy and loading reservations cannot be evicted. Eviction retains installation but invalidates the instance and its session IDs.

Use the [provider clock](timeline.md) for deterministic deadlines. When a model is busy, another request normally receives 429. A caller may opt into one waiting position per node with `x-mock-queue: wait`. An unsatisfiable memory request fails with 507. The owner view reports queue depth, current reservation, completion and cancellation counts and model states. Closing a stream drops unfinished work and releases its reservation. If a response is lost after a successful load, a repeat sees the existing instance without a second allocation.

For stop, restart, reset or drop, POST the action, expected revision and key_id to the same control route. Stop fences outstanding work and rejects new data requests. Restart restores the list of installed models in the unloaded state. Reset returns to the original tiny-only inventory. Drop removes the node. Old callbacks cannot change a replacement node. No model or session data survives a process restart.

## Tested route subsets

These are simulated version targets reviewed 30 December 2026. Every client uses the simulator's numeric loopback address and bearer convention. The [raw reference tests](../checks/local.py) check each advertised shape. No vendor binary, SDK or model has been qualified.

| Base after `/local/` | Routes | Contract |
| --- | --- | --- |
| [Ollama 0.40.26](https://github.com/ollama/ollama/releases/tag/v0.40.26) `ollama/api/` | GET version, tags, ps. POST show, pull, chat, generate, embed. DELETE delete. | [NDJSON](https://docs.ollama.com/api/streaming) by default for pull and text generation. JSON with stream false. Use a JSON model object for show and delete. A prompt-free generate loads, keep_alive 0 unloads. |
| [LM Studio 0.4.0](https://lmstudio.ai/docs/developer/rest) `lmstudio/api/v1/` | GET models. POST models/load, models/unload and chat. | Native v1 JSON, fixed context length 4096, instance_id for unload and previous_response_id for continuations. No plugins, integrations or native streaming. |
| LM Studio `lmstudio/v1/` | GET models, POST chat/completions | Local Chat-shaped compatibility subset with JSON and SSE |
| [vLLM 0.36.0](https://github.com/vllm-project/vllm/releases/tag/v0.36.0) `vllm/` | GET health, metrics, v1/models. POST v1/chat/completions and v1/completions. | JSON and SSE with [top_k](https://docs.vllm.ai/en/stable/serving/online_serving/openai_compatible_server/) validation and legacy text choices |
| [llama.cpp 1.2.0](https://github.com/ggml-org/llama.cpp/releases/tag/v1.2.0) `llama/` | Same compatibility subset, GET slots and POST completion. | Native JSON completion takes model, prompt and optional n_predict. Slots expose simulated activity. |

Ollama chat accepts a final user message. Generate uses a prompt. Options support temperature from 0 to 2, top_k and num_predict from 1 to 4096. Embed accepts one text or up to 32 inputs and returns deterministic unit vectors by byte-length parity. Use these vectors for parsing tests only.

For a native LM Studio session send input `remember red` with model tiny. After receiving the response_id, send input `recall` with that ID as previous_response_id. Expect red. Store false disables creation of a new ID. A session retains only an instance-bound flag, with at most 32 entries per node. Cross-key, stale and cross-model references fail.

Compatibility routes accept model, messages or prompt, max_tokens, top_k, temperature and stream. The synthetic output is fixed. Parameter checks exercise client behavior and do not perform sampling. Unknown options are rejected. Optional plain text metrics expose mock_running, mock_waiting and mock_resident_units. These are simulator counters only.
