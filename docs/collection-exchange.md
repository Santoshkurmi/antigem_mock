# Import and export API requests

[Collections](collections.md) · [Postman specimen](../examples/postman-collection.json) · [Environment](../examples/postman-environment.json) · [Wire checks](../checks/service_exchange.py)

## Review an import

1. Open **API Client → Collections → Exchange**. Select Import and the source format. Keep a copy of the original outside the simulator. Use a synthetic, credential-free file.
2. For Postman, open the linked specimen and paste the linked environment in **Environment JSON**. Give the collection a new ID, set the target service to inventory and select local as the environment ID.
3. Click **Stage conversion**. For multi-request input use **Convert one** or **Convert next batch**. Canceling midway leaves the prior draft unchanged. No step sends requests.
4. Review the conversion report and field changes. Inspect the original as text. Disabled values and scripts have no execution path. Missing required variables or unsafe input stop conversion.
5. **Accept as draft** updates the editor. Save separately to a project or select Run to perform an actual local test. **Restore prior draft** works against the exact converted draft. A changed draft is protected from an outdated rollback.

The sample demonstrates several request shapes. Only the first lookup belongs to the inventory service. Use a matching project or edit the other requests before testing. To try a single matching cURL input, use the following with the inventory service active.

```text
curl '/items/p2?region=north'
```

The exchange panel interprets this text as a request. It never starts a command, resolves a remote hostname, follows redirects or reads an implicit host file. Give the importer either a relative path, a URL beginning with `{{baseUrl}}`, the synthetic origin `https://shop.invalid` or the exact current local service prefix. The importer discards origin authority and binds to the named simulator service. A production URL must first be replaced with a placeholder.

## Version and conversion matrix

The selected [Postman collection 2.1.0 schema](https://schema.postman.com/collection/v2.1.0/collection.json) is a Draft 7 document. The reviewed 39,305-byte source had SHA-256 `90a81dbfd6aae2b1605f5d987d08a2bdab51a68c2a027ecffc52b11656ef7d8b`. Postman publishes [distinct schema versions](https://schema.postman.com/). The supported exchange here is an explicit JSON subset of 2.1.0. Use separate [JSON environment exports](https://learning.postman.com/docs/getting-started/importing-and-exporting/exporting-data/). There is no Postman login, synchronization or runtime compatibility guarantee.

| Source | Supported | Preserved in the original or reported as lossy | Rejected |
| --- | --- | --- | --- |
| Collection 2.1.0 | Stable request IDs, description, folder hierarchy up to eight levels, string variables, item overrides and sequential depth-first order | Source IDs and metadata, disabled entries, folder variables and import name adjustments. A generated ID replaces a nonportable name. | Other versions, missing required shapes, unresolved variables, invalid or duplicate IDs |
| URL and headers | String or object with raw URL, named colon path parameters, query arrays and ordered ordinary header rows | Raw URL is authoritative for the path. An explicit query list supersedes a conflicting query string. | Credential and transport headers, cross-origin targets, ambiguous or unsupported parameter shapes |
| Request body | Raw UTF-8 including JSON, URL-encoded fields and multipart text fields. Raw media type may include a UTF-8 charset. | Multipart boundaries are regenerated. Raw JSON is preserved as text. | Host files, file parts, GraphQL mode, unsupported media parameters and implicit file reads |
| Authorization | Explicit noauth and placeholder-only Basic, bearer and X-API-Key through a separately bound synthetic alias. Request settings override nearest folder and collection. | Local placeholders have no transferable authority. Cookie jars, refresh behavior and real auth material are omitted on export. | Literal credentials, auth placeholders defined as public values, secret or system variables, saved cookies, proxies, certificates and unsupported schemes |
| Examples | Up to four example status and body pairs. The first status becomes the draft expectation. | Response metadata and original requests remain inert. Review the provisional 200 when no example exists. | Unsafe examples or unsupported response forms |
| Scripts and tests | Report script locations and disabled state | Inline prerequest and test code remains in the original text only. No code is copied into the exported collection. | External script sources and unknown script events |
| Environment subset | name and values with string key and value. Optional enabled, disabled, type string, default or any. Use a unique environment ID. | Disabled rows and export metadata. Export the selected environment as a separate file. | Non-string values, duplicate names, secret markers, active credentials and incorrect variable scope |
| OpenAPI 3.1.0 and 3.1.1 JSON | Import the [existing contract subset](service-contracts.md) as requests. The operationId becomes the request ID. Supply named parameter values as strings. Include the request example and response expectation. | Component schemas stay in the contract. Optional parameters without values stay unset. | Unsupported contract shapes, remote references, missing required parameter values or operation IDs |
| cURL text | One explicit request, ordered headers, URL-encoded data, raw text, inline binary, text multipart and single or double quoting | One request only, provisional expected status, no credentials. Boundaries can differ across clients. | Shell operators, expansion, executable options, credentials, host files, redirects, alternate protocols and additional URLs |

A Postman export groups steps into folders. The report calls out any order change, native condition, dependency, wait, test or local setup that cannot run in Postman. Native collection exports preserve the full local workflow. A cURL export resolves one request against the selected public environment. For active sessions, provide a separate local credential in the trusted client. Exported text contains no test key.

## cURL grammar

The declared data options follow the [cURL manual](https://curl.se/docs/manpage.html). Accepted flags are `-q`, `--disable`, `-g`, `--globoff`, `-s`, `-S`, `-sS`, `--silent`, `--show-error`, `--url`, `-X`, `--request`, `-H`, `--header`, `-d`, `--data`, `--data-raw`, `--data-binary`, `--data-urlencode`, `-F`, `--form` and `--form-string`. Separate options from values with whitespace. Quote URLs and values with punctuation. The supported URL encoding form is name=value. Repeated data arguments join with an ampersand. The exact token @- after --data-binary is valid only with separately supplied stdin_base64. The caller provides bytes directly to the converter. No stream is opened. A literal @ in --data-raw is data.

A JSON cURL export carries command and optional stdin_base64. Review both as data. Never run an untrusted imported command. The independent local tests invoked the installed cURL 8.22.0 only with synthetic reviewed arguments in an isolated namespace. They compared the exact binary and raw payloads, ordered fields, and separately parsed multipart parts. The application contains no command execution logic in this converter.

## CLI and operator

Use `POST /control/v1/service-client` with action names prefixed by `client_exchange_`. The corresponding [operator](api-studio.md#let-an-assistant-design-the-service) tools use `service_client_exchange_` with projects and write enabled for conversion. The formats tool is visible with projects alone. The operations below run entirely within one client grant.

| Action | Input and result |
| --- | --- |
| formats | Read scope. Get the version pin, supported inputs and limits. |
| begin | Draft scope. Pass input with format postman, environment, curl or openapi, text, collection id and service. Optional environment_id defaults to local. Add environment JSON text or binding alias for Postman, stdin_base64 for cURL, or a values map for OpenAPI. Supply current to protect an existing draft. |
| step, status | Draft scope. Supply id. Step takes count from 1–16. The final step returns report, changes and review. A rejected conversion provides no usable partial collection. |
| cancel | Draft scope. Stop staging or discard pending review by id. |
| accept | Draft scope. Supply id, reviewed equal to review, and the unchanged current collection if supplied at begin. Only this step returns the converted draft. |
| rollback | Draft scope. Supply id and current equal to the unchanged accepted draft. Returns the previous definition. |
| source | Export scope. Use id to retrieve the original screened input text with executable false. Treat all script and response text as untrusted. |
| export | Export scope. Pass collection, environment and format postman, environment or curl. For curl supply request_id. Inspect report and output separately. |

The `antigem.exchange/v1` report assigns each listed field a category and reason. A diff has escaped JSON pointer paths, operation, prior and proposed digests, and short scalar previews. The review digest covers the full original, previous definition, candidate and report. Keep at most eight conversions per private client, 48 requests each, 128 KiB of primary source and up to 64 KiB of environment or encoded stdin. Inspect the original when the first 256 changes are insufficient. The source and rollback window are in process memory. Clear the client to discard them. Imported scripts remain disabled even after review.

The [schema reader](../checks/postman_schema.py) checks the pinned assertion keywords against separately supplied copies of the source and export. It refuses a different digest. The [OpenAPI operation identifier](https://spec.openapis.org/oas/v3.1.1.html#operation-object) links the generated example to the source operation. These are offline checks of a declared subset.
