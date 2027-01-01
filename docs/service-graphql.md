# Query the synthetic shop with GraphQL

[Project](../examples/service-graphql.json) · [Shop data](service-data.md) · [Independent checks](../checks/service_graphql.py) · [Studio walkthrough](../studio/graphql.mjs)

## Explore a product page

Run `antigem-mock ui --services` with a realtime build. In **API Studio** select **GraphQL shop** and **Use template**. The catalog service and the regular HTTP shop use the same product and order records.

Choose **Compare schema** to see added and removed signatures. Import a local UTF-8 SDL file or edit the schema text. **Review changes** checks both the types and the link to the data service. Choose **Activate**, then **Open GraphQL client**. The client reads the active design. Unreviewed schema edits stay in the draft.

1. Select **Product page** and run the operation. The first page contains the blue mug.
2. Select **Generate test from response** and run it again. Change the expected name and run a third time to check that Studio detects the difference.
3. Use the schema explorer to search for `lineTotal`. Change the selected fields or variables to explore the result.
4. **Purchase example** writes to the local shop only when run. Reuse its key after a lost response. A new key requests another purchase. Inspect the order through the HTTP shop or query its ID.

## Query and purchase over HTTP

Send a UTF-8 JSON object to `POST /services/v1/catalog/graphql` on the data listener with `Content-Type: application/json` and the test service bearer key. Supply the document as `query`, an optional object as `variables` and `operationName` when choosing among named operations.

```graphql
query Page($next: String, $show: Boolean! = true) {
  mugs: products(first: 1, maxPrice: 500, after: $next) {
    total
    nodes { id name @include(if: $show) price lineTotal(quantity: 2) }
    hasNextPage
    endCursor
  }
}
```

Use the first result’s `endCursor` as `next` with the same actor, filters and dataset. The default tenant sees p1 then p2. Tenant B sees only p4. A changed filter or mismatched tenant invalidates the cursor. Cost is hidden.

```graphql
mutation Buy($receipt: String!) {
  purchase(id: "p1", quantity: 1, key: $receipt, coupon: "SAVE20") {
    id
    totalCents
    items { quantity product { id stock } }
  }
}
```

With a fresh shop, set `receipt` to `sale_one`. A successful order costs 400 cents. The checkout workflow checks stock, applies the coupon and saves a receipt in one transaction. The idempotency key belongs to the actor and run. A retry can resolve the nested product’s current stock. Top-level purchases execute in order with separate transactions. A later error leaves earlier commits intact.

Invalid syntax, undeclared fields, type errors and budget refusals reject the request before execution. Runtime field failures include the response path. A failed non-null field nulls its nearest nullable parent. Unrelated results can still be present. Check both `data` and `errors`.

## Watch a stock change

Use the same POST endpoint with `Accept: text/event-stream` and the following document.

```graphql
subscription Stock { productChanged(id: "p1") { id stock } }
```

This is a distinct SSE connection per operation. An initial `next` event carries the current projection. Purchase p1 through either API to see an update. The projection is sampled every 150 ms while the reader is ready, so intermediate changes can coalesce. Close the connection to cancel. Revoking the key or changing the active project also ends the stream. A service accepts eight simultaneous subscriptions. Natural completion follows 31 results or 15 seconds. Studio, CLI and MCP return only an initial subscription preview.

## Operator commands and limits

Use `POST /control/v1/service-graphql` through a private ready file. Replace the expected revision with the active revision.

```sh
antigem-mock api ready.json POST /control/v1/service-graphql '{"action":"graphql_status"}'
antigem-mock api ready.json POST /control/v1/service-graphql '{"action":"graphql_run","service":"catalog","expected":1,"key_id":1,"request":{"query":"{ products(first:1,maxPrice:500) { total nodes { id name } } }"}}'
```

The management MCP project tools expose `service_graphql_status` and `service_graphql_inspect` to readers. Inspection takes the draft service config, service ID and revision. It compares field signatures and generates a query. An owner with write access can use `service_graphql_run` with a live scoped service key. An imported project grants no access.

| Area | Tested profile |
| --- | --- |
| Schema | The [shop SDL](../crates/cli/src/server/custom/services/graphql/shop.graphql) defines the allowed object fields. A local subset may omit fields. Keep the remaining types and arguments intact. No remote schema resolution, custom code or arbitrary resolvers. |
| Data | Generated shop collections support checkout. A [journey receipt](service-mixed.md) can expose a workflow order through the fixed read-only schema with `journey_read`. Other custom workflows and identity-protected sources are excluded. Service-key tenant and actor filters still apply. |
| Operations | String IDs, strings, 32-bit integers, booleans, aliases, scalar variables and defaults, same-object fragments, inline fragments, include and skip. Use unique response names. Only the selected operation is bound to variables and resolvers. |
| Discovery | `__typename` is available. The limited `__schema` field exposes query type and object type names only to accounts listed in `introspection_tenants`. The default list is empty. |
| Limits | 16 KiB SDL, 8 KiB operation, eight selection or fragment levels, 160 weighted selections, pages of 1–20, 48 store calls, 384 resolved fields and 128 KiB result. No batching, uploads or subscriptions over WebSocket. |

Drain the project to stop streams, then restore the prior reviewed schema. Restoring a design does not undo purchases. Use the shop’s separate data checkpoint or a disposable run to restore inventory.
