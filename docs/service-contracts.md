# Validate a service contract

[Booking example](../examples/service-contracts.json) · [OpenAPI input](../examples/service-openapi.json) · [Independent checks](../checks/service_contracts.py) · [HTTP selectors](service-http.md)

A contract checks the shape and meaning of a request before the reply is rendered. It can also reject a bad response before a file or other application change is committed. The existing model-output validator and v1 route designer keep their own profiles.

## Try a delivery booking

Use [service preview](services.md#operator-contract) with the project from `antigem-mock example service-contracts.json`. Add this sample to the preview.

```json
{
  "account":"default",
  "method":"POST",
  "target":"/services/v1/delivery/slots/1",
  "body":{"start":10,"end":11,"quantity":"3","comment":null}
}
```

The reply has status 201, integer quantity 3 and default unit box. The incoming quantity is a string. Only the explicit coercion in the example converts it. Change end to 10. The first issue has path `/body/start` and code `lt`. Add an Accept-Language pair with value es to receive the Spanish message. Set express to true and omit zone to trigger the conditional requirement.

## Contract format

In an HTTP service, map each route ID in `contracts` to an `antigem.contract/v1` object. Only v2 routes have contracts. Each property of `inputs` contains a schema for one required source. Omit the source entirely to skip that check. A request still has to pass simulator admission and the [application policy](service-identities.md).

| Source | Value |
| --- | --- |
| path | Named path captures, preserving typed integers and tail arrays |
| query, form, cookie, header | Maps of parsed fields. One value is a string and repeated values are arrays. Only approved cookies and headers are available. Header names are lowercase. |
| body | JSON value, UTF-8 text or size metadata for a binary body |
| part, files | Arrays per part name in input order, with typed field values or checked file metadata. No raw file bytes. |
| claim | Permitted synthetic application identity fields |
| event | Message payload supplied to the independent validation operation |

Use `output` to check one rendered JSON value or array. Input failures default to 422. Map a first issue code in `statuses` to a 400–499 value. Output failures return 500. Use `negative: true` with an output schema only for a deliberately invalid response. Such a reply carries `X-Service-Negative: invalid_output`, produces a marked decision and cannot publish an upload. An unexpectedly valid negative fixture is rejected.

### Supported schema subset

| Family | Accepted values |
| --- | --- |
| Types | object, array, string, boolean, integer, number, null or a nonempty array of types including null |
| Values | const, enum of 1–64 values, minimum, maximum, exclusiveMinimum and exclusiveMaximum. Numeric bounds compare finite double-precision values. |
| Strings | minLength and maxLength count Unicode scalar values. Format checks cover a simple email shape, calendar date and hyphenated UUID shape. Pattern uses regex-lite with limited size and nesting. |
| Collections | minItems, maxItems, uniqueItems, items, minProperties, maxProperties, properties, required and boolean additionalProperties |
| Composition | allOf, anyOf and oneOf with 1–8 alternatives. Local named definitions use `$defs` and `#/$defs/name`. No external references, cycles or executable code. |
| Annotations | title, description and default. Set `defaults` to true to apply missing JSON body properties. An explicit null remains present. |

Each schema is bounded to 256 visited nodes, depth 14, 65,536 bytes of schema work and 16 patterns of at most 256 bytes each. A validation has a separate visit and text budget. Unknown keywords fail compilation. A format check cannot verify a real mailbox, database or external account.

### Relationships and errors

Use JSON-pointer-style paths with up to 16 simple components. `coerce` maps selected JSON body paths to integer or boolean. Use a matching type constraint to reject unsuccessful conversions. A check names a path and op. Optional `when` compares a second path to a literal equals value. For eq, ne, lt and lte specify a right pointer. Use required to demand a present non-null value, unique for distinct array entries and in with values for a reviewed literal collection. Compare with `/claim/subject` to check user ownership inside a body. Stored data relations come in M52.

Ordering is deterministic. Source names are sorted. Within a schema, required entries use declaration order and supplied properties use sorted names. Array indices use wire order. Cross-field checks follow structural checks in declaration order. Unknown property names are omitted from diagnostics. Set `fail_fast` for a single issue. The normal limit is 32. Supply `messages` keyed by language, then issue code. The first requested language selects a message set with default fallback.

## Assistant and CLI tools

Use the [operator](services.md#mcp-operator). The action names below use the `service_` prefix in MCP. CLI users send the equivalent action to `POST /control/v1/services`. Each operation is inert.

| Action | Arguments and result |
| --- | --- |
| validate | Supply contract and context. Optionally supply language and output. The result gives valid or a structured report. Omitted output skips that check. Explicit null is checked. |
| cases | Supply schema and a conforming object sample up to 4 KiB. Review up to 48 drafts varying individual top-level fields, omissions, nulls, integer bounds and adjacent values. Only zero- or one-issue variants are included. Author an independent expectation before adopting a draft. |
| openapi_import | Supply project id, service ID, synthetic auth label and document. Returns a proposed project, request samples by operation and conversion diagnostics. Preview and activate separately. |
| openapi_export | Supply project, selected service ID and samples by operation. Returns a document after reimporting and comparing supported contract and path behavior. Reject lossy input. |

## OpenAPI feature matrix

| Profile | Scope |
| --- | --- |
| Original v1 designer | Existing [3.0.3 and 3.1.0 example subset](custom-apis.md#import-and-control) remains available |
| Typed import | 3.1.0 or 3.1.1 JSON. Title and version, GET, POST, PUT, PATCH or DELETE, operationId, up to 32 per-operation parameters, optional required JSON body and exactly one explicit JSON response with example. Both media schemas and examples must validate. |
| Parameters | String or integer path parameters, string query parameters, approved lowercase string headers and fixture cookies. Integer captures are translated into typed route segments. |
| References | Up to 16 local component schemas, expanded under limits. The importer rejects foreign sources, unsupported controls, unknown keywords and incompatible examples. |
| Typed export | Emit 3.1.1 for a selected plain example service. Require the corresponding request examples. Preserve supported schemas. Inline component references, normalize descriptions and regenerate info metadata. Host admission remains separate. No silent conversion of conditions, scripts, uploads, identity policies or custom checks. |

The input must be at most 128 KiB. Preserve the source privately for nonrepresented annotations. A failed or interrupted import cannot replace an active service. To compare revisions, run the same hand-authored case before and after a change. Restore the preceding revision and repeat the case before retiring a contract.
