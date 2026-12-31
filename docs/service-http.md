# Typed HTTP routes

[Service startup](services.md) · [Form example](../examples/http-service.json) · [Independent requests](../checks/service_http.py) · [Project files](service-files.md)

Choose `antigem.routes/v2` inside an HTTP service. Keep the outer `antigem.services/v1` project. The original [v1 designer](custom-apis.md) retains its own contract.

## Try the catalog search

Use `antigem-mock example http-service.json` for the complete draft. With a [service operator](services.md#mcp-operator), call `service_preview` using that project, the expected revision and the following sample.

```json
{
  "method": "POST",
  "target": "/services/v1/catalog/v1/stores/7/search?tag=early&tag=late&filter%5Bprice%5D%5Bgte%5D=23",
  "account": "default",
  "content_type": "application/x-www-form-urlencoded",
  "raw": "q=a+b%2Bc%26d%3De+%E2%98%83&active=false",
  "headers": [["X-Client-Locale", "fr"], ["Cookie", "fixture_theme=blue"]]
}
```

The response decodes to the JSON below. Its store and minimum are numbers, active is a boolean and labels preserve both occurrences in order.

```json
{"store":7,"minimum":23,"labels":["early","late"],"query":"a b+c&d=e ☃","active":false,"locale":"fr","theme":"blue"}
```

To compare requests, supply a second sample as `versus` and change only `active=false` to `active=true`. Both samples must match. Expect `comparison.changed` to contain `active`. The comparison gives source, count, type and response equality without either response body or operand values. Neither request reserves a run. Single previews include the encoded body. Store the same sample in a collection by replacing target with service ID and a path relative to that service.

## Routing matrix

| Feature | Local profile |
| --- | --- |
| Namespace | `/services/v1/{service}/` followed by the authored path. Literal version prefixes such as `/v1` are part of the path. Owner controls stay on the separate listener. |
| Methods | GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS. HEAD uses an explicit route or falls back to GET with an empty body and representation length. OPTIONS requires an explicit authenticated route. No automatic browser cross-origin grant. |
| Pattern | Use literal segments, `{name}`, `{id:int}` or final `{rest:*}` for one or more segments as an array. Same-method overlaps fail at compile time. Original route identity and authorization label are required. |
| Encoding | UTF-8 percent decoding once. Query and form plus signs mean spaces. A path plus sign is literal. Reject missing or trailing segments, dot segments, malformed escapes, encoded slashes, double escapes and control bytes. |
| Response | Use the existing six [response framings](custom-apis.md#mapping-and-framing). A single representation is selected by the route. Accept handles exact types, type wildcards, all types and quality values. A more specific zero rejects the representation. |
| Failure | 400 invalid encoding, ambiguous scalar or failed conversion. 403 wrong scope. 404 no matching route or condition. 405 incorrect method with Allow. 406 unacceptable output. 413 size limit. 415 unsupported content type, charset or encoding. |

## Select fields

The route's `extract` object maps binding names to selectors. Omit the v1 query allowlist. Unselected query fields are ignored after structural parsing. The service admission key is never a selector. Use synthetic data throughout.

| Selector | Meaning |
| --- | --- |
| `path.id` | Typed path capture. Integers require canonical signed decimal spelling within the safe integer range. |
| `query.tag[]` | Ordered values, including empty strings. A repeated value without brackets is ambiguous. |
| `filter.price.gte\|int` | Extract a value from `filter[price][gte]` and require an integer. Operators include eq, ne, gt, gte, lt, lte, in and contains. This binds the filter operand. Applying it to stored rows belongs to M52. |
| `header.X-Client-Locale?` | Case-insensitive name. Permitted names include accept-language, content-language, x-request-id and nonsensitive x-client-* names. |
| `cookie.fixture_theme` | Explicitly selected synthetic cookie. Other cookies are unavailable. |
| `body.items.0.qty` | Walk a JSON object or array with up to 16 path components. Preserve native JSON values. |
| `form.q` | URL-encoded form field. Raw percent escapes and repeated form values follow the same rules as query pairs. |
| `text` | The UTF-8 text/plain body. |
| `binary.size` and `binary.sha256` | Length and digest of an application/octet-stream body. No file path or raw byte logging. |

Suffix `[]` collects values. Append `?` for optional selection. An absent optional scalar yields null and a missing shape. An optional list yields an empty array. Use `|exists` to distinguish an explicit JSON null from absence. Other explicit casts are `|int`, `|bool` and `|string`. Boolean strings accept only lowercase true and false. Lists convert each value. The default preserves the original type.

Choose one preview input among `body` for JSON, `raw` for literal text or forms and `base64` for binary. Optional header pairs preserve duplicates. The data listener rejects compressed requests. POST, PUT, PATCH and DELETE can supply body bytes. The host validates origin, framing, authentication and the outer upload limit before a rule can respond.

## Limits and recovery

Use at most 64 routes per v2 document, 48 selectors per route, 12 pattern segments of at most 64 bytes, 24 incoming path segments, 128 decoded bytes per segment and 4,096 bytes after the service prefix. Query and form each allow 128 pairs with keys up to 128 bytes and values up to 4,096 bytes. Body and combined captured values each have a 65,536-byte budget. One captured JSON representation is at most 16,384 bytes. The shared parser and sensitive marker checks apply as well. A cookie line can contribute at most 32 selected cookies across the request, with names up to 64 bytes and values up to 1,024 bytes.

Remove an affected service from a reviewed project and activate the revision, or drain the entire profile to disable it. Restore the previous revision once through the [owner contract](services.md#operator-contract). Existing named requests must observe the revision boundary. The v1 designer and ordinary AI startup remain separate.
