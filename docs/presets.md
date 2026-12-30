# Compatible Chat presets

[Inventory](../research/providers.md) · [Route ledger](../research/preset-coverage.tsv) · [Example manifest](../examples/presets.json) · [Local catalog](catalog.md)

The presets let an isolated client keep its provider's Chat path while using synthetic model names, a dedicated test key and the local Chat engine. No remote base URL is stored in the runtime. The entries below are simulator contracts. Vendor SDK interoperability, real model availability, pricing and live authentication are outside this evidence.

## Activate a reviewed manifest

Start the [local service](server.md) with `--scenario examples/preview.yaml`. Only the owner can configure presets. The server starts with none active. Use `GET /control/v1/presets` on the control listener to read the revision, active manifest, blocked IDs and rollback availability. POST to the same route with a JSON action.

1. Send `{"action":"example"}` or read the checked-in manifest. Review its 14 paths, parameter exceptions, model mappings, source digest and attribution.
2. Send `{"action":"preview","expected":0,"manifest":...}` with the manifest object. Review added, withdrawn and remapped names, changed profiles, stale reviews and source changes. This does not activate anything.
3. Submit the same manifest with action `activate`, expected revision and `reviewed` set to the preview's review digest. A stale version, unreviewed edit, conflicting alias, missing canonical model or invalid override prevents replacement. A successful activation advances the revision.
4. Issue a test key on `/control/v1/keys` with `{"ttl_seconds":600,"provider":"openai","label":"deepseek","scopes":["presets"],"models":["demo-a"]}`. The label selects one provider. Grant canonical IDs. A presets-only key cannot use ordinary Chat, and an ordinary model key cannot use this overlay.
5. On the data listener use the test bearer with `GET /compatible/deepseek/v1/models`. Expect `deepseek-small`. POST `{"model":"deepseek-small","messages":[{"role":"user","content":"Hello"}]}` to `/compatible/deepseek/v1/chat/completions`. The reply uses the canonical model `demo-a`.

No request accepts a remote URL or a query key. The model and key must be visible in both the overlay and the key's base catalog. Existing catalog pins apply to the base catalog. Each request uses the overlay at admission. Rollback does not change already admitted streams.

## Version 1 coverage

Each data base starts with `/compatible/{id}/`. Append the prefix in the table and then `models`, `models/{alias}` or `chat/completions`. The reviewed paths are listed in [machine-readable form](../research/preset-coverage.tsv). The sources below are contract leads reviewed on 30 December 2026. Model aliases in the pack are synthetic, including those for legacy surfaces.

| ID and source | Prefix | JSON exception | Tool proposals and returns |
| --- | --- | --- | --- |
| [openrouter](https://openrouter.ai/docs/guides/features/compatibility) | api/v1/ | None | Yes |
| [deepseek](https://api-docs.deepseek.com/api/create-chat-completion/) | v1/ | Synthetic reasoning_content summary and prompt cache hit/miss counts when usage is present | Yes |
| [groq](https://console.groq.com/docs/text-chat) | openai/v1/ | None | Yes |
| [xai](https://docs.x.ai/developers/rest-api-reference/inference/chat) | v1/ | Legacy Chat fixture only | Yes |
| [mistral](https://docs.mistral.ai/api/endpoint/chat) | v1/ | None | Yes |
| [togetherai](https://docs.together.ai/docs/inference/chat/overview) | v1/ | None | Yes |
| [fireworks-ai](https://docs.fireworks.ai/tools-sdks/openai-compatibility) | inference/v1/ | None | Yes |
| [cerebras](https://inference-docs.cerebras.ai/) | v1/ | None | Yes |
| [nvidia](https://docs.api.nvidia.com/nim/reference/llm-apis) | v1/ | None | Yes |
| [alibaba · Qwen](https://www.alibabacloud.com/help/en/model-studio/compatibility-of-openai-with-dashscope) | compatible-mode/v1/ | None | Yes |
| [minimax](https://platform.minimax.io/docs/api-reference/text-openai-api) | v1/ | None | No |
| [zai](https://docs.z.ai/api-reference/introduction) | api/paas/v4/ | None | Yes |
| [moonshotai · Kimi](https://www.kimi.com/en/help/kimi-api/api-overview) | v1/ | None | Yes |
| [perplexity](https://docs.perplexity.ai/docs/agent-api/migrate-from-sonar/overview) | empty | Single mock citation on legacy Chat | No |

Each profile inherits exactly one parent, `chat-v1`. That parent owns model, messages and stream. Allowed additions are temperature, max_tokens, stream_options and the table's tool fields tools and tool_choice. A reviewed profile may remove optional fields. It cannot shadow a parent field, add the same field twice, leave tool_choice without tools, add an unreviewed field, change a path or select a different encoder. Unsupported top-level fields fail before a scenario decision. No subscription or login-only identity is emulated.

Discovery is a local unpaginated projection, sorted by alias. Model visibility, context and output limits still apply. Standard responses carry `chatcmpl-mock-` IDs and scenario-supplied usage. JSON exceptions are restricted to ordinary non-streamed replies. The reasoning value is a fixed summary. The citation is an inert fixture identifier. Streaming uses the local [Chat SSE grammar](preview.md), one ID, optional final usage and a DONE marker on success. A scripted interruption can terminate after a prefix without DONE. There is no provider routing, live search, private reasoning, cache service or client tool execution. The [independent matrix](../checks/presets.py) exercises JSON, SSE, denial, a 429, interrupted delivery and the indicated parallel tool loops.

## Offline update and recovery

The baseline identifies the [frozen projection](../research/providers.tsv) by SHA-256 and retains the [Models.dev MIT attribution](../research/models-dev-LICENSE.txt). Check the source revision and license before importing new data. A reviewed local projection has schema `antigem.offline-models/v1`, attribution `models.dev MIT` and a providers map from ID to complete alias-to-canonical mappings for each replaced profile. It is data only. No URL, endpoint, credential or executable can be imported. Provider exceptions remain in the reviewed manifest. Unmentioned providers use that baseline. Compare to the active revision before applying, including any earlier custom overlay changes.

Inspect the [example projection](../examples/preset-update.json), independently verify its digest and pass the reviewed digest to the [offline importer](../examples/import_presets.py).

```sh
python3 -B examples/import_presets.py examples/preset-update.json --reviewed REVIEWED_SHA256
```

The importer prints a candidate. The new source hash covers the exact projection bytes. The control API's separate review digest covers the normalized candidate and expected revision. Neither digest authenticates a publisher. Preview the changes before explicit activation. Imported aliases never add or delete underlying models. Add new local targets through normal catalog review first. Withdrawing an alias removes only that mapping.

With the actual revision, POST `{"action":"quarantine","expected":1,"id":"deepseek","blocked":true}` to disable one failing preset. Manual quarantine survives replacement and rollback. Use false after rechecking that provider. Profiles outside the pinned review date are stale or invalid, regardless of the manual switch. This is a fixed review baseline, not a network freshness check. POST `{"action":"rollback","expected":2}` to return to the prior valid overlay. A rollback cannot resurrect withdrawn base models. Restart clears overlays and keys. Repeat the matrix before advancing the profile version or review date.
