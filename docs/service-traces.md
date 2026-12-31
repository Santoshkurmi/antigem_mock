# Investigate an API contract change

[Quote example](../examples/service-drift.json) · [Contract checks](service-contracts.md) · [API suites](service-suites.md) · [Wire comparison](../checks/service_traces.py) · [Studio exercise](../studio/traces.mjs)

## Trace an optional field

1. Run a Studio build with `antigem-mock ui --services`. Choose **API Studio → Quote analysis → Use template**, review and activate.
2. Open **Analysis**. Check the service, run, actor and top-level request and response fields. Under query and headers, inspect the key ID, field lists, count and lifetime. **Review capture** creates an inactive proposal. Only the host can choose **Approve capture**.
3. Send a VIP quote and an ordinary quote with **Send quote**. The same requests work from API Client or another local client. Use the service key plus `X-Mock-Run: trial` and `X-Mock-Actor: tester`, POST to `/services/v1/pricing/quote` and set the JSON body to `{"tier":"vip","comment":"example"}`.
4. Select the two samples and choose **Infer fields**. The offer appears on only one response. The currency is present twice. Look under **Coverage** for the unobserved EUR variant, the unused rates route and which branches fired. Request europe and repeat to reveal a second type for offer.
5. For a one-record check, choose **Inspect trace** and **Replay offline**. Playback uses the current declarative rules and recorded timeline. It sends no request and runs no command or JavaScript. A successful dry evaluation does not establish network delivery.

## Reproduce a missing amount

Keep the earlier VIP example. Stop capture. In the project source, remove amount from the VIP response and remove amount from the output schema’s required list. Retain the currency requirement. Review and activate that revision. Open Analysis, change the run to second and approve a new scope. Send the same VIP request.

Choose the old VIP record first and the new one second. **Compare pair** flags amount as removed. Inspect the difference in request, status, projected data, selected branch, validation codes and time. The replay section holds the active definition fixed and varies one group at a time. A true clock result means the outcome changes when only time_ms is replaced. A difference in timestamps alone does not establish this. A baseline that no longer reproduces is a reason to check the design or an excluded dependency.

**Review regression** uses the first outcome as a proposed expectation for the second request. Check that this makes sense, especially when inputs changed. With minimization on, the dry evaluator removes comment and keeps tier. It tries at most 24 top-level body fields or query pairs, keeping a removal only if status, branch, validation codes and selected output stay equal. This is a bounded reduction, with no guarantee of a globally minimal input.

Review the remaining request and selected expected fields. Choose **Accept as suite draft → Open in Suites → Load regression**. Check the plan and run. The changed project fails at `/amount`. Restore the earlier design in API Studio, load the same suite and check its plan against the restored revision. The case now passes. Purging trace examples leaves both the authored service and any suite you explicitly saved intact.

## What counts as evidence

| Evidence | Interpretation |
| --- | --- |
| Captured responses | The server checked the entire produced response against the planned bytes. Producer time includes rendering and scheduled delivery. Client receipt requires an independent observer. |
| Incomplete records | A lost or interrupted producer retains only bounded metadata. Inspection, export, replay and inference reject it. |
| Unused routes and branches | These had no complete match in the retained eligible sample at the selected revision. This says nothing about traffic outside the approved scope. The coverage inventory uses the active design. |
| Inferred types | Top-level observed JSON kinds, presence counts, a small approved example and a confidence label. One observation is insufficient. Multiple observed types are mixed. Consistency describes this sample only. |
| Required candidates | Present on at least two samples with no observed omission. The draft does not automatically require them. A missing field required by the current contract is flagged separately. |
| Template and contract | Compare observed fields with a schema generated from literal response fields and with declared properties. Dynamic substitutions have unknown template type. An authored error status can legitimately differ from a default response. |
| Variants | For top-level anyOf and oneOf, count matching projected responses only when no response fields were omitted. Excluded fields stay outside the evidence. |

The profile follows the distinction between [property presence and type](https://json-schema.org/draft/2020-12/json-schema-validation) and the [semantics of schema alternatives](https://json-schema.org/understanding-json-schema/reference/combining). A missing property differs from a present null. A status is part of the [response contract](https://spec.openapis.org/oas/v3.1.1.html#responses-object). Generated drafts are suggestions for review.

## Capture limits and privacy

Capture is off by default. Scope requires a specific service key, project revision, named HTTP routes, run and actor. The approved policy selects top-level JSON object fields, query names and optional x-fixture headers or x-client-locale. A selected object includes its children. Do not select private subtrees. Credential patterns, sensitive property names and forbidden values fail screening. Unselected fields are omitted before retention. Stored paths, approved header values, labels and examples must all be synthetic. Header names for service authentication and cookies cannot be selected.

The profile covers named JSON-object HTTP routes without application login. File uploads, protected routes, raw streams, manual responses, commands, generated database handlers and non-JSON input need their own observers. The simulator continues serving a request if capture refuses it. Validation rejections retain status and issue codes. Values outside the approved field lists are unavailable to comparisons. Replay and extraction refuse incomplete input projections. Development targets, provider APIs and arbitrary network traffic are outside this profile.

Up to 24 routes and 64 selected field names can share a policy. A host approval lasts at most five real minutes and covers up to 48 matching attempts. Capture holds at most eight in-flight examples and retains the last 48 in memory, up to 8 KiB each. Rejected and evicted counts explain gaps. Changing project revision stops capture. Retained examples support a comparison after activation or restore. Use **Purge traces** before switching tasks. Restarting drops trace memory.

## Exchange and management

Select only finished synthetic samples. **Prepare trace export** starts a staged operation. Advance four records at a time. Only the final step produces a file. Cancel to discard progress. A packet contains the selected records and a consistency digest. **Replay an export** checks that digest, validates the entire packet and evaluates a selected ID against the same active project. A checksum cannot authorize capture or imported code. The reader adds no records to the current history.

The owner endpoint is `POST /control/v1/service-traces`. [Management MCP](api-studio.md#let-an-assistant-design-the-service) uses `--projects` with a `service_` prefix. Use `--write` for proposals, extraction, stopping and purging. A named operator needs the export scope for sample access.

| Action | Inputs |
| --- | --- |
| trace_status, trace_summary | Status has no arguments. Summary needs service and optionally revision. |
| trace_review | expected revision and policy. Set synthetic true and list service, key_id, run, actor, routes, request, response, optional query and headers, limit and ttl_ms. |
| trace_decide | Host only. Supply expected, reviewed digest and approve. |
| trace_inspect, trace_play | One retained id. |
| trace_infer | ids for the same service, key scope, route, projection, revision and status. |
| trace_compare | first and second record IDs. |
| trace_extract | first, second, expected and reduce. Repeat with reviewed to accept the exact proposed regression. The result is inactive. |
| trace_export, trace_next, trace_cancel | Start with ids, advance the ticket at its current cursor, or cancel by ticket. |
| trace_play_bundle | bundle, digest and id. No activation. |
| trace_stop, trace_purge | expected revision. Stop invalidates authority and staging. Purge also removes retained records for the active project. |
