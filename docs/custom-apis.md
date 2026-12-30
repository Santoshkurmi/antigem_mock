# Custom API designer

[Studio](preview.md) · [Order route](../examples/custom.json) · [OpenAPI sample](../examples/custom-openapi.json) · [Independent client](../checks/custom.py)

Custom routes let a local application exercise its own request and response shape. They always live on the data listener below `/custom/v1`. The control listener cannot be routed through a document. No imports, credentials or route changes are active on startup.

## Try the order example

1. Start the [Studio preview](preview.md#start) with the example rules. Connect as owner. Choose **Custom APIs** and **Load order example**.
2. Review the method, path, key label, status and record. Select **Review routes** to normalize the draft and inspect its digest. **Apply routes** replaces the complete active list. An update from a second operator preserves a stale draft but blocks activation.
3. In **Test keys**, select only custom, leave provider unrestricted, enter the label shop and issue a short-lived test key. The owner API equivalent is `{"ttl_seconds":600,"label":"shop","scopes":["custom"]}`.
4. From an isolated test client POST `{"request":{"message":"Hello"}}` with the test bearer and JSON content type to the data path `/custom/v1/orders/r17?language=en`. Expect status 201, order r17, locale en and the preview scenario's greeting.
5. Download the active routes for review. To branch from a saved document paste its JSON into a draft. Review, compare and apply. **Restore prior revision** swaps back to the one retained prior list. It never approves a module.

## Mapping and framing

Documents have schema `antigem.routes/v1`, at most 32 routes and a normalized size up to 128 KiB. No two routes of the same method may match the same path. Even an overlap between a literal and a placeholder fails. Use GET, POST, PUT, PATCH or DELETE with up to 12 path segments. Use ASCII names, digits, underscores and hyphens. Do not include a host, percent escapes, dot segments, reserved service prefixes or a query in the pattern.

Every route declares a unique id and an auth label. All declared query names are required once. Unexpected or repeated query parameters fail. Declare up to 24 scalar bindings in extract, using selectors such as `path.order`, `query.language` and `body.request.message`. Only POST, PUT and PATCH carry JSON bodies. A selector cannot access request headers, credentials or server state. Each extracted value is bounded to 4 KiB. Sensitive markers are rejected.

An optional rule object names a model and a prompt binding. It projects the prompt to a text-only Chat request and evaluates the active rules at an initial, non-consuming position. The target must be visible to the test key. Only ordinary stopped text can become the reply binding. No generator, reasoning exchange or tool invocation runs. Omit rule for literal or extracted fixtures.

Use one-field objects like `{"$get":"id"}` anywhere in a JSON record to insert a binding without string concatenation. The reserved index binding counts zero-based repetitions. Reply and result refer to the optional rule and extension. All other JSON is literal.

| Response framing | Wire form |
| --- | --- |
| json | Exactly one JSON value |
| array | One JSON array of the rendered records |
| ndjson | One JSON record and LF per item |
| sse | A fixed event name and one JSON data line per item, separated by blank lines |
| length | Four-byte big-endian UTF-8 byte count followed by JSON for each record |
| binary | One static base64 value decoded to at most 32 KiB of application/octet-stream |

Finite frames have no timing or chunk-boundary guarantee. Use the stream editor for provider pacing. The total cannot exceed 128 records or 128 KiB. Only statuses 200–203, 400–499 and 500–599 are valid. Use up to eight lowercase x-fixture-* headers, content-language or numeric retry-after, with printable ASCII values up to 256 bytes. No cookies, redirects, CORS, transfer headers or content-type overrides. The server sets MIME, no-store, nosniff and a sandbox policy.

## Import and control

Use the owner bearer on `/control/v1/custom`. GET returns the revision, active document, rollback availability, build capabilities and approved and quarantined digests. POST actions are strict JSON.

| Action | Fields and outcome |
| --- | --- |
| example | Return the order document. |
| import | Supply auth and document. Convert the supported OpenAPI subset to an inert draft. |
| preview | Supply expected and document. Validate and return the normalized document and a review digest bound to the current revision. |
| activate | Supply expected, document and reviewed. Verify the digest and availability of all module references before replacing the list. |
| rollback | Supply expected. Restore the prior document once. |
| inspect | Supply module. Check the ABI and resource bounds without invoking the exported function. |
| approve | Supply the exact module and reviewed digest. Only the owner can do this. |
| quarantine | Supply digest. Block this mapper even after a route rollback. |

The [OpenAPI subset](https://spec.openapis.org/oas/v3.1.0.html) accepts 3.1.0 or 3.0.3 JSON with info title and version, paths, operationId and exactly one explicit JSON example response per operation. Required path and query parameters must use inline string schemas. Path parameters must match the placeholders. No server definitions, callbacks, security schemes, dynamic references, components, external files, request schemas or other methods. Paths are relative to the custom prefix. Neither the importer nor a route document can load executable code.

## Optional WebAssembly

Build with `--features studio,extensions` after preparing the locked dependencies. The default build supports the same declarative documents and rejects module requests. Use the Studio inspector or submit a module object with abi `map-i32/v1`, capabilities `["map_i32"]` and base64 holding the module bytes. Read the module source or disassembly separately. Check the SHA-256 of the exact bytes, then explicitly approve that digest. A digest is a content identity, not proof of trust.

The module must export `map(i32) -> i32`. Bind it with `"extension":{"digest":"…","input":"quantity"}` and use `{"$get":"result"}` in the reply. Only the selected signed integer crosses the boundary. No imports, WASI, start functions, floating point, host callbacks or tables. The portable Wasmi interpreter uses a fresh store per call. Limits are 16 KiB module bytes, eight approvals, one 64 KiB memory, recursion depth 32, 10,000 fuel, two concurrent workers and a 250 ms result deadline. Timed-out workers retain their permit until they finish under the fuel limit. A busy refusal does not quarantine a healthy mapper.

A trap or timeout quarantines its digest. Other routes remain usable. Revalidate the input, restore a prior route list and test the affected behavior before reapproving a module. A restart forgets approvals and routes. Standard route or conversation packs carry no executable grants.
