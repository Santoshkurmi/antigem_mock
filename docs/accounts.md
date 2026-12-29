# Quotas, cache behavior and virtual credits

[Sample policy](../examples/account.json) · [Local issuer](oauth.md) · [Clock](timeline.md) · [Independent account tests](../checks/accounts.py)

Use a local account when you want to test an exhausted quota, a shared budget or an application that displays an incorrect token count. Credits are synthetic integers. There is no payment integration. New keys have no metering policy until an owner attaches one.

## Try a cache hit

Start `antigem-mock serve --scenario examples/preview.yaml`. Keep the temporary test and owner keys separate. In the same repository directory, run the following standard-library example. The data and control ports come from startup.

```python
import http.client, json, pathlib
ports = [int(input("Control port? ")), int(input("Data port? "))]
keys = json.loads(pathlib.Path(input("Credential file? ")).read_text())

def request(port, path, kind, payload=None):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        conn.request("POST" if payload else "GET", path,
                     json.dumps(payload) if payload else None,
                     {"Authorization": "Bearer " + keys[kind],
                      "Content-Type": "application/json"})
        response = conn.getresponse()
        assert response.status == 200, response.status
        return json.loads(response.read())
    finally:
        conn.close()

ledger = "/control/v1/ledger"
policy = json.loads(pathlib.Path("examples/account.json").read_text())
request(ports[0], ledger, "owner", policy)
for _ in range(2):
    body = {"model":"demo-a","messages":[{"role":"user","content":"Hello"}]}
    request(ports[1], "/openai/v1/chat/completions", "test", body)
for tx in request(ports[0], ledger, "owner")["ledger"]["transactions"]:
    print(tx["id"], tx["reserved"], tx["cost"], tx["released"], tx["fixture_usage"])
```

On a fresh instance both calls complete within the five-second cache lifetime. The first reserves 71 credits for twelve cache-write units at three each plus seven possible output units at five each. It settles 51 and releases 20. The second reads the same twelve units at one credit each. It reserves 47, settles 27 and releases 20. The client receives the scenario's own three input and four output units. The billing fixture uses twelve input and three output units instead. Neither count is an actual invoice.

## Control the test

Use the owner bearer credential on the control listener. GET `/control/v1/keys` lists active key IDs, labels, scopes, time remaining and model restrictions without exposing the tokens. GET `/control/v1/ledger` returns a virtual flag, binding table, cache size, storage status and the ledger. The latter contains accounts, groups, policies, pending reservations, transactions, revision and simulation time.

POST to the ledger route with `expected` equal to the current ledger revision and exactly one action. Re-read after a conflict. The revision advances for accepted controls. Traffic has its own reservation and transaction IDs.

| Action | Additional fields | Effect |
| --- | --- | --- |
| group | name, limits | Create a shared wallet before adding members |
| account | name, policy, optional key_id | Create a wallet and optionally bind an existing grant |
| update | account, policy | Apply a complete replacement to a settled account. Preserve existing counters and consumed balance. Invalidate the account cache. |
| attach | account, key_id | Attach an unbound live key. Several keys can share a wallet. |
| invalidate | account | Erase this account's prefixes and fence writes still in flight |
| reset | account | Restore initial limits, erase its history and invalidate its cache. Refuse while any reservation is open. Shared and neighboring balances remain unchanged. |
| reserve | account, model, work, estimate | Hold credits for an owner-driven child or background job. Use a qualified model such as openai/demo-a. |
| settle | id, outcome, body_bytes | Finish an owner reservation once with success, failure or canceled |
| reconcile | id, commit | Resolve an unknown pre-restart reservation with an explicit charge or release |

For example, create a shared wallet and include `"group":"team"` inside each account's policy. Use different names and key IDs. With four remaining credits, two simultaneous four-credit holds cannot both win.

```json
{"expected":0,"action":"group","name":"team","limits":{"window_ms":1000,"budget":4,"refill":{"every_ms":50,"credits":2}}}
```

### Limits

- `window_ms` is required, between 1 and 86,400,000. Optional `requests` and `tokens` cap a fixed period. `streams` caps concurrent streams. A zero cap denies that kind of work.
- `budget` is the starting balance and maximum refill balance. Optional `refill` adds whole credits at each complete interval. Reserved funds remain unavailable. The next window resets request and token counts independently of the credit balance.
- Admission checks the account and optional group together. Failure reserves neither. A simulated request consumes its request slot even if it later fails. Unused tokens are returned only to the window where the hold started.
- A 429 can mean request_limit, token_limit, stream_limit, budget_limit or reservation_limit. The retry hint is a one-second fixture. A spent budget without refill requires owner action. Use the [provider clock](timeline.md#pause-a-real-local-client) for deterministic tests. Client timing headers cannot move accounting time.
- A ledger supports 128 accounts, 64 groups, 256 pending reservations, 512 cache entries and 256 recent transactions. The status includes a count of older evicted transactions.

### Pricing and usage

Set `prices` explicitly per provider and resolved model. Each price object needs `input` and `output` rates. A used cache class requires its own `cache_read` or `cache_write`. An explicit zero is free. Missing pricing yields `unpriced_model`. The ledger never guesses a default from the public model list.

| Usage policy | Units |
| --- | --- |
| `{"kind":"fixed","input":12,"output":3,"reserve_output":7}` | Fixed input and output counts. The optional upper bound cannot be smaller than the output. |
| `{"kind":"wire_v1","reserve_output":512}` | Round each byte count up in groups of four. Input uses the canonical prompt representation. Output measures HTTP body bytes offered by the simulator, including JSON or SSE framing. A frame crossing the reserved cap aborts delivery. |

`fixture_usage` records the selected scenario's configured pair when present. Wire adapters and generators can emit additional or computed usage. For an exact client observation inspect the actual returned body. Wire units are a versioned pressure test, independent of any proprietary tokenizer.

Charge successful and lost-acknowledgment production at the configured output count or measured wire count. Set `on_failure` for HTTP or body errors, and `on_cancel` for cancellation, expiry and hard output limits. Options are none, input, partial and full. Partial uses the input plus offered output units capped at the configured bound. Full charges the configured fixed amount or the reserved estimate on failure. Each outcome releases unused reservations. Complete production is different from client receipt.

Use `x-mock-attempt` above 1 to classify a retry. Supply `x-mock-work: child` or `x-mock-work: background` to label a generation. Those headers never choose a wallet. Use the owner's reserve and settle actions for independent work without HTTP generation. A repeated retry has its own accounting entry. The [fault register](faults.md#retry-versus-a-second-action) independently fences already committed mock actions.

### Cache behavior

Set `cache.prefix_messages` between 1 and 256 and `cache.ttl_ms` between 1 and 86,400,000. A hit requires an exact match of the selected canonical prefix plus route, instructions, system fields, tools and continuation IDs. The cache partitions by account, key ID, qualified model and catalog revision. A change after the selected message boundary can hit. One different prefix content byte misses. Formatting whitespace outside JSON strings does not change the canonical representation.

Only successful production populates the cache. Hits never extend the expiry. Reusable input units are capped at the total configured or estimated input. The simulator holds a digest and expiry in memory. No prompt or previous response is retrieved from this cache. Use the separate [provider continuation](responses.md) feature for that behavior.

Real providers have distinct cache rules. See [OpenAI prompt prefixes](https://developers.openai.com/api/docs/guides/prompt-caching/), [Claude cache accounting](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) and [Gemini caching](https://ai.google.dev/gemini-api/docs/caching). This fixture deliberately exposes independent controls.

## Recover after a crash

Add `--ledger .private/credits.db` after creating a mode-0700 directory. Use a separate path from session or conversation data. The optional SQLite file uses a private, single-writer, versioned snapshot with an integrity checksum. Keep a trusted backup. An unreadable, incompatible or locked ledger prevents startup.

The ledger records a hold before producing the reply. A restart retains balances and starts the ledger clock from its last recorded time. Downtime does not earn credits. Volatile credentials, bindings and prefix entries do not return. Reattach test keys explicitly. Unfinished holds are marked unknown and continue to consume capacity. Compare independent receipts before deciding whether to commit or release. A recovered commit uses the fixed output count or the full reserved estimate. Only the first reconciliation succeeds. If storage fails during settlement, stop the instance and examine the last durable reservation before resuming.
