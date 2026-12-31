# Run a backend that remembers writes

[Database Studio](database-studio.md) · [Shop definition](../examples/service-data.json) · [Portable projects](service-files.md) · [Independent checks](../checks/service_data.py) · [MCP example](../checks/mcp-client/services.mjs)

Use a server-enabled build from this checkout. The simulator supplies an embedded SQLite database. You do not need to install or administer a separate database server. Use synthetic records and a trusted local computer.

## First project

In a new private directory, create a project and start it explicitly.

```sh
umask 077
mkdir projects
antigem-mock services projects init-store shop
antigem-mock serve --services --service-root projects --service-project shop --ready ready.json
```

From a second terminal in the same directory, create a product and fetch it by ID.

```sh
antigem-mock api ready.json POST /services/v1/shop/api/products '{"id":"p5","name":"Green book","sku":"G-5","price":375,"stock":3}'
antigem-mock api ready.json GET /services/v1/shop/api/products/p5
```

Stop the server with Ctrl+C, then run just the same serve command again. Use the new ready file and repeat the GET. The response contains the saved product. An existing named slot must be reopened without running init-store again. The server refuses a second writer to the same private database.

```sh
antigem-mock api ready.json PATCH /services/v1/shop/api/products/p5 '{"stock":5}'
antigem-mock api ready.json GET '/services/v1/shop/api/products?filter[price][lte]=500&sort=price&fields=id,name,price&limit=2'
antigem-mock api ready.json DELETE /services/v1/shop/api/products/p5
```

The generated API also accepts URL-encoded scalar forms. Use a normal HTTP client with the current service test key. Nested arrays, objects and transactional batches use JSON. A service with a database can coexist with ordinary routes outside its mount.

## Storage and sharing

| Mode | Behavior |
| --- | --- |
| persistent | Default for the server. Save checked transactions in a private SQLite file, including counters, retry receipts and the committed event queue. |
| memory | Use `--service-storage memory`. Keep changes only in this process. |
| seeded | Use `--service-storage seeded`. Recreate the in-memory store on each reviewed activation. |

The Linux server uses the private `.antigem_mock` directory under the user's home. It derives a storage name from the canonical parent directory, the explicitly selected slot and project ID. Without a service root the parent is the current working directory. An explicit startup slot and an ad hoc activation without a slot have different store identities. Moving the parent, opening a different slot or using a different home selects independent local state. Keep the old location and a private backup before changing them. The generated store path is never accepted from a service document.

Commit only the reviewed project folder to Git. This shares definitions and declared synthetic seeds. The live SQLite file, credentials and service history remain on the original host. A clone starts with its own store. To share a reproducible test today, add reviewed synthetic seed rows to the portable source before its first run. A changed database definition on an existing populated store requires migration. Do not replace private files to bypass that refusal.

## Model a collection

Attach a `database` object to a v2 HTTP service. Its mount, for example api, reserves one literal prefix. Define collections by stable ID. Inspect the starter with `antigem-mock example service-data.json`. Use the [project tools](service-files.md#edit-through-mcp) to replace a service in a draft. Service preview shows the generated route list.

| Setting | Meaning |
| --- | --- |
| schema | Object schema with named properties and additionalProperties false. Use the [validation subset](service-contracts.md#supported-schema-subset). The server manages the id outside this schema. |
| prefix, path | Generated ID prefix and alternate single-segment collection URL. An explicit valid ID is accepted on creation. |
| disabled | Remove selected operations among list, get, create, replace, patch and delete. |
| unique, foreign | Require distinct non-null values in an owner's visible rows and reference another collection by ID. A referenced row cannot be deleted while a reference remains. A TTL collection cannot be a foreign-key target. |
| hidden | Omit selected fields from reads, searches, sorting, filters and aggregates. |
| visibility | tenant shares rows inside the tenant. subject requires a declared application identity. actor further separates simulation actor labels. Use authenticated subjects for access boundaries. Actor and run labels are test controls. |
| read_scopes, write_scopes | Require application scopes for reads or mutations. A service with an identity policy requires authentication for generated routes. Use a subject's declared tenant. Otherwise use the host key's account label. |
| conditional | Require the latest row ETag in If-Match for updates and deletion. Missing preconditions return 428, mismatches return 412. An optional precondition is still checked. |
| ttl_ms, max_rows | Reset the expiration deadline on writes. Allow 1–1,024 rows per collection, default 256. |
| seeds | Define synthetic starting rows under database.seeds, first by tenant and then collection. Include an id and a synthetic _owner for owned records. |

Use the collection URL for GET list and POST create. Append /{id} for GET detail, PUT replacement, PATCH top-level merge or DELETE. A PUT drops unmentioned optional fields. A PATCH preserves them. The default run is main. Use X-Mock-Run and X-Mock-Actor to select another synthetic branch and participant. Use separate test-key labels or application tenants for isolation.

## Query results

Use `filter[field][operator]` with eq, ne, lt, lte, gt, gte, contains or in. Supply a comma-separated list for in. Strings, integer, number and boolean operands follow the field's declared type. Use q for a case-insensitive substring search over visible top-level strings, sort with an optional leading minus, fields for comma-separated projection and aggregate for sum, min, max or avg followed by a colon and a numeric field name. Sort ties use ascending ID.

The result includes data, total, aggregate and next. Counts and aggregates cover matching visible rows before pagination. Limit is 1–100, default 25. Pass offset or reuse next as cursor with the same nonpagination options and limit. Cursor scope includes the actor, tenant, run, collection, filters and version. A changed dataset or mismatched query yields 409. Start again from page one. Cursors are navigation hints and never grant access.

## Transactions and recovery

Send a synthetic Idempotency-Key on a write. Within the same tenant, run, subject and actor, repeating the normalized operation returns the original answer. Changed inputs under the same key return 409. JSON whitespace and property order do not change the operation. Receipts last up to 24 hours of application time. Inspect state after expiry before repeating a write with uncertain delivery.

POST an array of 1–32 changes to the mount's `_batch` endpoint. Each change has collection, op, optional id, optional value and optional expected ETag. Use create, patch, replace or delete. The service applies them in order and checks constraints before committing once. A failed step rolls the entire batch back.

The optional checkout profile demonstrates a coordinated write. On the starter's orders endpoint POST the following once against a fresh run.

```json
{"items":[{"id":"p1","quantity":1},{"id":"p3","quantity":1}],"coupon":"SAVE20"}
```

The server reads prices from inventory. A 500-cent item and a 900-cent item with 20% off total 1,120 cents. It reserves both quantities, creates one order and appends one event in the same transaction. There is no payment processor. Conflicting stock returns 409. A normal checkout is append-only. Test a refund as a separate explicit workflow.

## Operate from an assistant

Start the [operator](services.md#mcp-operator) with `--projects`. Use `--write` for mutations. The same actions are available through the owner API at `/control/v1/services` without the service_ prefix.

- `service_project_create` accepts slot and starter set to store. A saved edit never switches a live service by itself. Select the slot explicitly at startup or preview and activate the service project.
- `service_data_status` takes service, tenant and run. It returns counts, the data version, generated routes and storage mode. It does not return rows.
- `service_data_call` takes expected service revision and request. Provide service, tenant, run, actor, method and a path such as `/api/products`. Optionally supply body, subject, idempotency_key or if_match. Set preview true to roll back after validation. This is a privileged local simulator operation. It accepts only a generated data path.
- `service_data_manage` takes expected service revision and request. Include service, tenant, run, expected data version and command. Use snapshot with a snapshot name, fork with a fresh target and optional snapshot, reset for the selected run or drop_snapshot with its name. A fork clears receipts and events and invalidates earlier write tags. A reset leaves other tenants and saved snapshots alone.

Per dataset, cap compact stored data at 2 MiB, individual mutable records at 16 KiB and collections at 32 with up to 2,048 total rows. Each run retains up to 256 retry receipts and the latest 256 event groups. The store allows 128 run or snapshot entries. Status, rollback and retry do not guarantee a remote client received a response. A storage error never switches the server to temporary mode.
