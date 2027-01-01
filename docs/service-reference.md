# Generate an offline API reference

[API Studio](api-studio.md) · [Developer handoff](service-handoff.md) · [Shop](../examples/service-data.json) · [Mixed services](service-mixed.md) · [Independent readers](../checks/service_reference.py)

## Follow one order

1. Start `antigem-mock ui --services`. Select **Persistent shop**, use the template, review the design and activate it.
2. Open **Reference** and choose **Generate reference**. Check the source digest, revision, operation count and file list. **Discard generation** leaves the selected book in place. **Use reference** selects this generation.
3. Search for `orders.create`. Expand **Fields, rules and errors**. The order request accepts items and an optional coupon. The response includes the calculated total. Replace the example body with the following synthetic order.

```json
{"items":[{"id":"p1","quantity":1},{"id":"p3","quantity":1}],"coupon":"SAVE20"}
```

4. Choose **Try request**. Expect 201, o1 and 1,120 cents. Each invocation uses a new SQLite memory store, default synthetic seed and a rolled-back transaction. It has no saved rows, ambient identity, service token, sockets or external destination. Use the dedicated client for custom routes, identity, protected scopes, workflows, scheduled services or uploads.
5. Save **Offline HTML** for local search, links and printing. **Markdown** has the same anchors for text search. **Printable PDF** uses a basic ASCII font and replaces other characters with a question mark. Use HTML for Unicode. The HTML uses a single fixed search script allowed by its exact hash. Project text is escaped. The downloadable page never calls a service.
6. After reactivation choose **Refresh** and **Check revision**. A changed source or revision marks the selection stale. Select a new generation to retain the previous one. **Restore reference** switches between the two without changing the active service. Stale examples cannot run. Save needed files before stopping the process. A new instance starts with no generated history.

## Interpret the files

The generator is `antigem.reference/v1.0`. The source digest covers the serialized compiled project, independent of the runtime revision. Each selection also binds the revision and exact output bytes. Same design and revision produce the same files. Keep reference.html alongside the JSON files for navigation.

| File | Contents and limitations |
| --- | --- |
| reference.json | Public operation and service index, validation and relationship metadata, example shapes, event direction, workflow summaries and loss reports. The reference describes declared and simulated behavior. It reads no captured traffic. |
| openapi.json | OpenAPI 3.1.0 HTTP subset with local component references, request and response projections, explicit path parameters, headers and status codes. A typed path loses its inline type suffix. Overlapping operations have a loss entry. Identity checks, workflow effects, branch selection and retry semantics remain in the linked reference. |
| schema.json | JSON Schema 2020-12 definitions keyed by stable operation ID plus input or output, and by event ID plus event. Select a definition before validation. Hidden fields and fixture values are excluded. Defaults and examples are advisory. Cross-field rules, transaction constraints and computed values need the simulator. |
| asyncapi.json | AsyncAPI 2.6.0 logical channels for declared socket rules, Socket.IO namespace events and journey notifications. Directions are relative to the service. Session setup, delivery timing, MQTT transport and device permissions are separate. |
| reference.md, reference.html, reference.pdf | Human-readable service, operation and event sections. Follow the service link to see linked workflow functions, steps and effects. Use the original reviewed design for implementation details. |

Use at most 256 HTTP operations and 256 event descriptions, a 256 KiB compact index and 512 KiB per rendered file. Over-budget generation fails before replacing a selection. Generated fixture types may be incomplete when the route has no contract. Examples do not assert that all runtime requirements will pass. Review exported field names, patterns, enumerations and declared defaults before sharing.

## Automate a generation

The owner CLI sends JSON to `antigem-mock api READY POST /control/v1/services -`. Use a private ready file and the current revision. The [operator MCP](api-studio.md#let-an-assistant-design-the-service) exposes the same action names with the service_ prefix under project access. Omit action from the MCP arguments.

| Action | Fields | Named scope | Result |
| --- | --- | --- | --- |
| reference_status | None | read | Active revision, source, current, staged and previous selections |
| reference_prepare | expected | export | Deterministic candidate and digests |
| reference_commit, reference_cancel | expected, id from staged | export | Select or discard only the matching candidate |
| reference_restore | expected, id from previous | export | Select the earlier version |
| reference_read | id from current, format, optional byte offset | export | UTF-8 text, next offset or null, bytes and SHA-256. Formats are index, openapi, schema, asyncapi, html, markdown and pdf. Concatenate in order and verify the digest. |
| reference_try | expected, current id, request | test | Rolled-back result. Use operation and optional body, record id, list query or if_match. No URL or caller-controlled identity. |

On a lost reply, inspect status first. Repeating a matching commit preserves the previous selection. A partial request cannot select a candidate. An interrupted read can resume from the reported next byte, at most 24 KiB per page. A mismatched selection or revision returns 409. Unsupported trials return 403. Correct an invalid input before retrying.

[Reader checks](../checks/reference-client/package.json) use the pinned OpenAPI and AsyncAPI schemas with jsonschema 4.25.1, lxml 6.2.1 and pypdf 6.4.2. Follow the [offline preparation](replay.md). [Browser checks](../studio/reference.mjs) cover keyboard use, search, downloads, narrow screens and a changed source.
