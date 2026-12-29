# Anthropic Messages

[Launch](server.md) · [Example fixture](../examples/messages.json) · [Independent reader](../checks/messages.py)

Start `target/release/antigem-mock serve --scenario examples/messages.json` with the default catalog. Use a local SDK base URL of `<data>/anthropic` and the test key. All operations here are synthetic. No search, code or file operation is performed. Isolate any client that may execute tool calls.

| Endpoint | Credentials and scope |
| --- | --- |
| POST `/anthropic/v1/messages` | x-api-key or bearer plus a single anthropic-version of 2026-10-21 or 2023-06-01 |
| POST `/anthropic/v1/messages/count_tokens` | Same native headers. Preview the rule without advancing the sequence. |
| POST `/anthropic-gateway/v1/messages` | Bearer only. The gateway accepts omission of the version. |

These two native versions share a tested text and tool subset. The current pinned Claude SDK uses 2026-10-21. Only raw HTTP was tested on the older version. Beta headers and query-based beta selection fail explicitly. Use explicit prior content for continuation. A pause_turn fixture lets the caller append the assistant's blocks and request the next turn. A refusal ends the scripted attempt. [Resumable Messages](https://platform.claude.com/docs/en/build-with-claude/handling-stop-reasons) uses different beta continuation requirements. No resumption token is accepted or issued here.

Submit model, max_tokens and ordered user or assistant messages. The optional top-level system instruction accepts text or typed text blocks. Count requests may omit max_tokens. The normalizer preserves native content separately. A tool_result must reference a prior client tool_use. Server web search and web_search_tool_result use separate IDs. The model must allow tools and the request must offer the named tool. The [SDK case](../checks/sdk.py) uses the read_note schema.

```json
{
  "model":"demo-a", "max_tokens":100, "stream":true,
  "messages":[{"role":"user","content":"mixed"}],
  "tools":[{"name":"read_note","input_schema":{"type":"object"}}]
}
```

[Reasoning controls](reasoning.md) add synthetic thought, redaction and scoped signature fixtures.

## Fixture controls

The shared text actions become deltas in the first text block. A rule can attach `wire.anthropic` options for additional text, client tool_use, synthetic web_search server_tool_use and its paired web_search_tool_result, cache_read, cache_write, input_tokens, ping, stop_reason, stop_sequence and one deliberate fault. Named stop reasons include end_turn, max_tokens, pause_turn, refusal, tool_use, stop_sequence and model_context_window_exceeded. A stop_sequence requires a literal sequence. No tokenizer or real cache is used. The fixed input count overrides usage.input, followed by an estimate of one token per four request bytes rounded up. Output defaults to an estimate from scripted text. Set usage explicitly when asserting totals.

| Input in example | Expected effect |
| --- | --- |
| mixed | Ping, two text blocks and a tool request. The first argument delta is an opening brace. Wait for block completion before parsing. |
| hosted | Supply a web_search_20250305 or web_search_20260209 declaration named web_search for a synthetic search and result. |
| pause or decline | Native pause_turn or refusal. |
| future_event | An unknown event between message start and initial block. |
| wrong_order or duplicate_index | Stop before message start or two starts for block zero. Intentionally malformed. |
| overload | A 529 on a plain request, or an error record after successful stream headers. |
| partial or close | Partial tool input with an advertised read_note tool, or an incomplete text block. The connection ends without message_stop. |

A normal [event stream](https://platform.claude.com/docs/en/build-with-claude/streaming) ends with cumulative message usage, stop reason and exactly one message_stop. A transport interruption differs from a server error event. The pinned SDK ignores pings and can expose unknown or badly ordered events to callers. The raw reader independently checks order and type. Switch to the other supported version explicitly or remove the faulty rule to recover.
