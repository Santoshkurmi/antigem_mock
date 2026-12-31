# Model discovery and catalog revisions

[Server setup](server.md) · [Default catalog](../fixtures/catalog.json) · [Contract audit](../research/first-target.md)

Use the data address from the readiness line. The initial test key sees two models per namespace. All entries are local fixtures. The same ID can have different metadata on each route. A discovery response is independent of the availability of a generator.

| GET list and detail | Headers | Page controls |
| --- | --- | --- |
| `/openai/v1/models` and `/openai/v1/models/{id}` | Bearer test token | `order=asc` or `desc`, `limit` 1–10000, `after` visible ID |
| `/anthropic/v1/models` and `/anthropic/v1/models/{id}` | x-api-key or bearer plus anthropic-version 2026-10-21 | `limit` 1–1000, one of `before_id` or `after_id`, optional lifecycle values |
| `/gemini/v1beta/models` and `/gemini/v1beta/models/{id}` | x-goog-api-key | `pageSize`, `pageToken`. Responses use `models/` names and nextPageToken. |

For OpenAI set the SDK base URL to the data address plus `/openai/v1`. For Anthropic use `/anthropic`. For Gemini set the HTTP base URL to the data address plus `/gemini` and API version to `v1beta`. The [SDK example](../checks/sdk.py) lists and retrieves models with each client.

All synthetic release dates are the Unix epoch. ID breaks ties, descending by default for OpenAI and Anthropic, ascending for Gemini. Retired models are absent from normal lists. Use an explicit Anthropic lifecycle filter to select them. Raw detail lookup can return historical metadata. List only canonical IDs. Detail can also use a same-provider alias. Wrong or invisible ID returns 404. Responses include `x-mock-revision`. The key, page size and revision must match for Gemini cursors, which expire after five minutes or eviction from a 1,024-entry store. OpenAI and Anthropic use visible IDs as cursors, so fetch against a pinned catalog for a consistent walk.

## Profiles and permissions

Provide a complete JSON document with `serve --catalog FILE` to replace the built-in catalog on startup. The file is read once. Runtime activation takes precedence over that snapshot. Omitted models disappear from the new revision. Export a reviewed snapshot to retain local edits across restarts.

```json
{
  "schema": "antigem.catalog/v1",
  "models": [{
    "provider": "openai", "id": "demo-a", "aliases": ["small-deployment"],
    "context": 8192, "output": 1024, "modalities": ["text"],
    "stream": true, "tools": false, "thinking": false, "temperature_milli": 200,
    "input_micros_per_million": 250000, "output_micros_per_million": 500000
  }]
}
```

Provider selects a fixed endpoint family. Names use 1–128 ASCII letters, digits, periods, underscores or hyphens and cannot start with a period. Canonical IDs and up to 16 direct deployment aliases share one namespace per provider. An alias is attached directly to a primary model, so chains and loops cannot be authored. Self references, collisions, duplicate modalities and unknown fields fail. The snapshot contains neither credentials nor upstream URLs.

Set context and optionally output (defaults to 1,024 and cannot exceed context). Modalities are text, image, audio and video. Feature flags default false. Temperature is measured in thousandths from 0 to 2,000. Optional integer prices are virtual currency millionths per million tokens. A missing price remains unknown. Metadata does not create a new implementation. Keep provider method claims separate from synthetic configuration.

To see different lists with the same service, issue a key through `POST /control/v1/keys` using only the owner credential.

```json
{"ttl_seconds": 600, "provider": "openai", "models": ["demo-a"], "pin_catalog": true}
```

The optional models field restricts canonical IDs. An empty array grants none. Omitting it allows all models on the granted routes. Recheck the canonical target after alias resolution. A pinned key represents a test run. It retains its original view, even if a later update removes a model, until it expires or is revoked. Limit eight concurrently pinned revisions. A key without a pin uses the active revision on each request.

## Safe edit and recovery

Use the owner address, bearer credential and JSON POST bodies. The catalog controls accept up to 1 MiB and 16,384 decoded nodes including the envelope. The normalized snapshot must also fit these limits. At most 2,048 models are accepted, fewer for richer profiles.

1. GET `/control/v1/catalog`. Save the returned `catalog` field as a standalone snapshot. Note its local revision, initially 1.
2. POST `/control/v1/catalog/preview` with `{"expected":1,"catalog":...}` using the complete edited snapshot. Inspect the added, removed and changed model identities. No active state changes.
3. POST the same body to `/control/v1/catalog/activate`. An incorrect expected revision returns 409. An invalid candidate returns 400. The active pointer changes only after the whole replacement validates.
4. POST `{"expected":2}` to `/control/v1/catalog/rollback`. The prior data becomes revision 3. Only one prior snapshot is kept for rollback, independently of outstanding run pins.

## Verify locally

The [offline gate](replay.md#reproduce-the-linux-gate) uses a raw HTTP picker against a separate process. The supplemental SDK gate uses [pinned test wheels](../checks/sdk-requirements.txt) for CPython 3.14 on Linux x86_64, separate from Rust dependencies. Prepare a private dependency directory outside the checkout using the pinned hashes. For example, download wheels during authorized setup and unpack into a fresh directory. Run `bash checks/sdk.sh MODULE_DIRECTORY` after the full release build. The wrapper creates fresh local state and traces network activity in a private loopback namespace. It never needs an actual model or provider credential.

The same gate now runs two TypeScript client sets. Prepare the [test-only pnpm packages](clients.md#reproduce) before disconnecting. Use the all-features binary to include the realtime SDK cases.
