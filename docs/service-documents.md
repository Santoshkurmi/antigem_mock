# Exchange documents

[Project](../examples/service-documents.json) · [Mirror contract](../crates/cli/src/server/custom/services/documents/mirror.wsdl) · [Python client checks](../checks/service_documents.py) · [Studio walkthrough](../studio/documents.mjs)

## Edit and test a template

Run `antigem-mock ui --services` with the realtime feature. In **API Studio**, select **Document exchange** and **Use template**. Select CSV to edit a table or **Mirror fields** to change the trace, repeated lines and optional reference for all three XML examples.

The built-in WSDL contains both SOAP bindings and the inline schema. The local importer accepts only the reviewed file, up to 4 KiB. It reads a byte array in the draft. No external addresses or imported schemas are resolved. Choose **Review changes**, **Activate** and **Open document client**.

1. Choose CSV and **Check document**. The first record contains a comma inside a quoted field and a quote inside another field.
2. Select **Use fields as assertions**. Change one value and repeat to see the mismatch path.
3. Select SOAP 1.2. Keep the sample action to mirror the data. Change it to `urn:other` and use `{"/fault":"document_operation"}` to assert a SOAP fault.
4. Select HTML to inspect markup as plain source. The preview never injects the supplied document into the page.

## Send an HTTP request

Use your test service key for POST requests to `/services/v1/paper/` followed by the format in this table. Send UTF-8 with no byte order mark. An optional charset must be UTF-8. Do not send compressed bodies or query parameters.

| Format | Content type | Result |
| --- | --- | --- |
| text | text/plain | Original text, including spaces and newlines |
| html | text/html | Original source as a sandboxed attachment |
| custom | application/vnd.antigem.card | Inert UTF-8 download with the configured vendor type |
| csv | text/csv | Original bytes, parsed by column position to retain repeated headers |
| xml | application/xml | Mirror element in urn:antigem:documents with the original prefixes and spacing |
| soap11 | text/xml | Literal MirrorResponse or SOAP 1.1 fault. Set the SOAPAction header to `"urn:antigem:Mirror"`. |
| soap12 | application/soap+xml | Literal MirrorResponse or SOAP 1.2 fault. Add the content type parameter `action="urn:antigem:Mirror"`. A redundant SOAPAction header must agree. |

The SOAP Header must contain a single Trace identifier. The Body contains Mirror. Mirror accepts 1–16 Line elements and an optional final Reference. Use the same namespace for all three field names. The reference must be a declared local identifier such as `cid:blue_mug`. The adapter does not retrieve or attach a file. Inspect HTTP 500 bodies for SOAP faults. Unsupported media and malformed encodings may be rejected before operation dispatch.

The XML parser permits UTF-8 XML 1.0. No DTDs, entity declarations, processing instructions, comments, external references, encoded bindings or additional headers are supported. The host caps XML at 512 nodes, ten ancestor levels and 4 KiB per field. CSV permits a header and up to 128 data rows with 1–16 fields per row and 4 KiB per field. Use double quotes around separators and newlines, and two double quotes for a literal quote. The whole HTTP body is limited to 128 KiB. The server discards interrupted input before processing. Treat downloads as untrusted text. Opening a downloaded file in another application is outside the simulator.

## Compare from the CLI or MCP

Inspect the active design, then check a document using a private ready file. Substitute your revision and key ID.

```sh
antigem-mock api ready.json POST /control/v1/service-documents '{"action":"documents_status"}'
antigem-mock api ready.json POST /control/v1/service-documents '{"action":"documents_check","service":"paper","key_id":1,"expected":1,"kind":"csv","body":"id,label\np1,Mug","assertions":{"/rows/0/1":"Mug"}}'
```

The management MCP reader can use `service_documents_status` to obtain examples, WSDL, digest and declared media. Owners with write access can use `service_documents_check` with the same fields as the CLI, omitting `action`. For SOAP, pass `action_name` from status. Studio, CLI and MCP use the same parser as HTTP and display the expected response. These controls perform an in-process comparison. Use an independent client to exercise headers and wire encoding.

The control body accepts up to 16 KiB of source. Compare up to 16 string values with paths of up to three parts. Use zero-based indexes, for example `/columns/1`, `/rows/0/1`, `/lines/0`, `/reference`, `/trace` or `/text`. An expected fault must include `/fault`. No expression language or remote lookup is available.

Restore the prior project revision to undo a media mapping or template change. Requests are stateless. Repeating a check creates no data or jobs. Use a design without the documents service on an earlier build.
