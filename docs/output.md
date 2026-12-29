# Structured responses and usage

[Fixture](../examples/structured.yaml) · [Rule configuration](rules.md) · [Feature matrix](../research/compatibility.md) · [Independent checks](../checks/structured.py)

Start `target/release/antigem-mock serve --scenario examples/structured.yaml`. On the local Chat Completions API, submit the following request with a test key.

```json
{
  "model":"demo-a",
  "messages":[{"role":"user","content":"Generate"}],
  "response_format":{
    "type":"json_schema",
    "json_schema":{
      "name":"note",
      "schema":{
        "type":"object",
        "properties":{"label":{"enum":["Pine"]},"rank":{"type":"integer","minimum":7}},
        "required":["label","rank"],
        "additionalProperties":false
      }
    }
  }
}
```

The response content is a serialized object with label Pine and rank 7. Use a JSON parser on the complete content. For a stream, concatenate deltas by choice index first. If the response was refused, filtered, incomplete or cut off, inspect the stop signal before parsing.

### Author controls

| Last message | Rule | Expected result |
| --- | --- | --- |
| Generate | `wire.output.mode: generate` | Deterministic candidate derived from the request schema. An unconstrained JSON object yields an empty object. |
| Exact | Default exact mode with a JSON action | The authored object, with quotes and a tree emoji. It must match the requested schema. Remove response_format or adapt the enum in the example above to test exact success. |
| Invalid | invalid | Deliberately wrong shape. The server delivers it even though validation would fail. |
| Partial | incomplete | Authored partial JSON, ending at a length stop. |
| Decline | refusal | A refusal field or native block rather than a successful object. |
| Filter | filtered | Chat finish_reason content_filter with no output text. |
| Options | Up to three configured choices | Request n=3 and logprobs=true on Chat for per-choice probabilities and fixture citations. No numeric usage is returned. |
| Mismatch | fault accounting | Report a deliberate total of 100 even though the two counts sum to 6. |

Refusals and malformed JSON are different tests. Responses uses a refusal part, Messages uses a refusal stop and Gemini content uses safety feedback. Only the Chat path supplies the multi-choice, probability and rich usage detail combination. URLs in citations are inert values. Do not fetch them. This release restricts citation fixtures to HTTPS without credentials, query or fragment, and caps log probability requests at 8 KiB of authored text across alternatives. One configured text action represents one synthetic token in that probability fixture.

### Bounded schema subset

The parser accepts object schemas with type, const, enum, properties, required, items, boolean additionalProperties, minimum, maximum, minLength, maxLength, minItems, maxItems, description, title and local `#/$defs/name` references. Use a single JSON type per node. Uppercase primitive names are accepted for compatibility. References cannot have assertion siblings, escaped pointers or an external location. Recursive, unsupported and oversized schemas fail before selecting a sequence slot. No network or file resolution.

Expansion depth is at most 16, with 512 visited schema nodes and a 64 KiB scalar budget. Generation limits are 2,048 visits and 64 KiB of serialized output, subject to the standard request and decoder limits. Length counts Unicode scalars. Numeric boundaries use floating point. Use ordinary finite numeric ranges. Unsupported constraints and complex unions cannot be assumed valid.

For generated values choose the first admissible enum member, required object fields in stable order, lower-bound array length, bounded runs of x for strings and a number satisfying declared boundaries where supported. Validate the result. The generator is intentionally incomplete. A failed search reports cannot_generate, never silent fallback. Author a known valid JSON action in exact mode when needed. Tool argument validation uses the same subset independently of model selection.

### Usage conventions

- **fixed** uses the authored usage action. Counts refer to a whole request including all choices. For OpenAI, cached and audio input are subsets of input. Reasoning and audio output are subsets of output. The total is the sum of input and output, with neither subset added again. Chat accepts optional cached, reasoning, audio_input and audio_output breakdowns. Responses reports cached input and configured reasoning details. Missing counts stay optional.
- **estimate** counts normalized message overhead (four bytes each), UTF-8 text, 256 bytes per image placeholder, 32 per call placeholder and serialized tool definitions with names. Divide by four and round up. Sum rounded text estimates across returned choices for output. The same profile context check reserves the requested or configured maximum output against estimated input. Streaming options never enter this estimate.
- **omit** suppresses optional numerical usage. **fault** requires an explicit faulty_total and fixture counts for deliberate mismatch on supported OpenAI routes. Normal mode rejects an overlarge declared breakdown.
- Anthropic's mandatory usage and cache fields follow the [Messages profile](messages.md). Gemini can include separate thought tokens in total usage. Cache counts represent subsets of the simulated input. [Reasoning](reasoning.md) and safety stops can further adjust visible usage. No route measures real cost, performs vendor tokenization or simulates inference quality.
