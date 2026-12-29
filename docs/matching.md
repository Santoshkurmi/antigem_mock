# Conditional routing

[Rules](rules.md) · [Example conditions](../examples/conditions.yaml) · [Independent checks](../checks/matching.py)

Compare two requests that differ by one field. The [first](../fixtures/hello-request.json) omits temperature. The [second](../fixtures/hello-null.json) explicitly clears it.

```sh
target/release/antigem-mock explain examples/conditions.yaml \
  --request fixtures/hello-request.json --versus fixtures/hello-null.json
```

The first selects local-welcome. The second selects temperature-cleared. The comparison reports each candidate's priority, examined field, operator, cardinality, type, boolean outcome, skipped comparisons and selected capture names. It omits operand and capture values. Test the same scenario with `serve --scenario examples/conditions.yaml`. Use `POST /openai/v1/explain` to evaluate against the live account, catalog and current sequence slot.

## Build an expression

A leaf has a field, one operator and optional comparison controls. Combine leaves with all, any and not. Groups short-circuit. The first successful any branch contributes captures. A failed branch cannot leak values. A negated condition may not capture data.

```yaml
when:
  all:
    - {field: provider, eq: openai}
    - {field: model, in: [demo-a, demo-b]}
    - {field: 'messages[*].role', select: any, eq: user}
    - {field: 'messages[0].attachments', eq: 0}
    - {field: last_user.text, starts_with: "Ticket ", capture: subject}
    - not:
        any:
          - {field: native.temperature, gt: 0.5}
          - {field: stream, eq: true}
```

| Selector | Source |
| --- | --- |
| provider, model, route, account | Provider family, exact supplied model, service operation, owner-issued test key label. Bootstrap account label is default. |
| messages[0].role, messages[1].text, messages[*].attachments, message_count | Normalized ordered history, joined text parts, media counts and number of messages. Zero-based array indexes. |
| last_user.text, result.status | Last normalized user text, and ok or error for a final tool result batch. |
| tools.names, tools.schemas.read_note.type | Offered function names and schema fields. |
| stream, temperature, max_output | Effective typed parameters. Test explicit null and missing through native fields. |
| native.temperature, $.native.messages[0].content | Original parsed body, before aliases and defaults. Never includes transport headers. |
| headers.x-mock-client, language | Optional non-authoritative x-mock-client and x-mock-language hints. Only short safe labels. No automatic language detection. |

Set a key's optional label using the owner key issuance API. A client cannot choose the account label by sending a header. Use chat for Chat Completions, simulate and explain, responses for either Responses profile, messages for Messages, and generate_content or interactions for Gemini. Header hints can select a synthetic behavior. They never authorize a tool, profile or account.

## Semantics

- **Paths.** A deliberately small JSONPath subset supports an optional `$.` prefix, simple keys separated by dots, array indexes and `[*]` over arrays. No recursive descent, functions, arbitrary filters, wildcard object traversal or dynamic field names. Use simple ASCII field names.
- **Cardinality.** Default one fails on multiple hits. Any and all require a nonempty selection. Count compares its size including zero. Present checks whether there is a hit, so null is present. Other comparisons fail on no hits, including ne. Use an explicit not group when absence should satisfy a negative assertion.
- **Typed tests.** eq, ne, in (allowed values), includes (member of the selected array), present, type, gt, gte, lt, lte and inclusive between. Type names are null, boolean, string, array, object, integer or number. Quote YAML type names such as `"null"`. Numeric ordering uses double precision. No coercion from strings.
- **Text.** contains, starts_with, ends_with and regex are for textual selectors. Use case: lower for lowercase comparison and normalize: nfc for Unicode normalization. Regular expressions use regex-lite syntax with its case-insensitive flag. Enum comparisons such as message roles stay exact. Literal substrings have no pattern semantics.
- **Captures.** capture stores a named scalar from the original, untransformed value. The first matching value wins under any or all. Count captures the number. No capture of raw headers, metadata, credentials or schema objects. The matcher blocks reserved selectors and recognizable test credential prefixes. Use synthetic data because arbitrary text can contain sensitive material.
- **Priority.** Only highest-priority winners count. A tie is a failure. Identical guards trigger a lint warning on validation and owner revision status. Distinct predicates that overlap only at runtime still need test cases. Multiple fallbacks, empty groups, ambiguous predicates and universal empty patterns fail compilation.

## Limits and recovery

Guards have at most eight nesting levels, 32 children per group, 128 nodes per rule and 1,024 terms per scenario. A path has at most 16 segments and 256 bytes. Wildcard expansion stops at 256 results. A request shares a 32,768-visit and 2 MiB comparison budget across candidates. Regex limits are 256 pattern bytes, depth 12, 32 KiB compiled and 16 KiB per string. Each winning branch has up to 16 named captures with at most 2 KiB per serialized value and 8 KiB total.

A limit error stops selection and cannot select a friendly fallback. Fix the invalid guard in a draft. Validate and compare it on a positive and negative request before atomic activation. A failed revision leaves the previous scenario and its counters intact.
