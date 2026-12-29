# Generate a reply from local data

[Snippet library](../examples/templates.yaml) · [Conditions](matching.md) · [Schema support](output.md)

```sh
target/release/antigem-mock validate examples/templates.yaml
target/release/antigem-mock preview examples/templates.yaml --request fixtures/hello-request.json
target/release/antigem-mock serve --scenario examples/templates.yaml
```

**Preview includes the rendered reply.** Use only reviewed synthetic requests. Explain instead when comparing matches without content. The CLI uses the default caller label, Chat route and 1,024-token fixture ceiling. The HTTP service applies the selected model's actual configured ceiling. Ask the example for `Markdown` to render the heading and code snippets. Any other user text becomes a safely serialized property in a generated object.

## Expressions

Use the template action as the only content action, followed by optional usage and a finish. Ordinary strings are data. Ordinary arrays and objects evaluate their children and retain JSON types. A top-level string is text. Other output is compact JSON. No function evaluates text produced by another function as code.

| Form | Meaning |
| --- | --- |
| `{"$get":"capture.topic","default":"other"}` | Read a scalar selected by a guard. An explicit null is a value. Evaluate default only if missing. |
| `{"$text":"Answer to: ${capture.topic}"}` | Insert scalars once. Braces and quotes in captured data remain literal. |
| `{"$call":"heading","with":{"title":"News"}}` | Evaluate a named snippet with a new arg scope. Reuse the same expression from several rules. |
| `{"$each":{"from":{"$get":"fixtures.towns"},"as":"town","do":{"$get":"local.town"}}}` | Evaluate once per ordered item. Local variables expire at the end of the body. |
| `{"$join":["a","b"]}` | Concatenate strings. Use an each expression to generate the string list. |
| `{"$pick":{"$get":"fixtures.towns"}}` | Choose deterministically from a list. An empty list produces an error. |
| `{"$fake":"email"}` | Pick a fictional name, city, word or email. Email uses a reserved domain. |
| `{"$clock":"ms"}` | Read the injected clock_ms value. No wall clock or system lookup. |
| `{"$id":"record"}` | Generate a deterministic label and ordinal. Never use these IDs as secrets or unique database keys. |
| `{"$sample":{"type":"integer","minimum":8}}` | Produce a value with the bounded schema generator. |
| `{"$literal":{"$any":"data"}}` | Keep the whole subtree as data, including keys beginning with a dollar sign. |

## Scope and limits

Define typed parameters and their defaults under templates.parameters. Override only declared names via templates.values. A name in params resolves the override first. The immutable fixtures scope supplies lists or objects. The capture scope is local to the winning guard. Arg names come from the current snippet call. The local scope holds active iterations. Nested paths contain simple names. Re-entering a snippet or shadowing an active iteration is an error. Never load templates, fixtures or schema references from a URL.

The v1 evaluator uses a fixed clock, an authored integer seed plus sequence slot, stable object order and a local deterministic integer generator. The same selected slot and inputs produce the same result. Template preview never changes a running server. This primitive is for fixture variation. [Weighted selection](../phases/03-behavior.md#m17) has a separate versioned decision log.

Limits include 256 combined named definitions, 2,048 expanded expression nodes per check, depth 16, 8,192 evaluation steps, 1,024 items in any one iteration, 256 KiB cumulative serialized intermediate values and 64 KiB final output. The shared input and capture limits apply first. Parameter errors, unknown snippets, recursion and unsafe lookup roots prevent activation. Missing bindings, type errors or budget exhaustion fail the selected action without advancing its sequence. Static examples can run with `templates.enabled: false`. Protected credentials are never supplied as bindings. Treat arbitrary user text as potentially private even when it passes the synthetic key filters.
