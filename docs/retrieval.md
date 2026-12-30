# Retrieval and decision fixtures

[Server setup](server.md) · [Pinned index](../fixtures/retrieval.json) · [Independent calculations](../checks/retrieval.py) · [SDK checks](../checks/sdk.py)

Use these fixed examples to verify client data handling, ordering, failures and retry logic. Scores and labels are synthetic. They measure neither retrieval quality nor safety, calibration or model accuracy. Do not make real moderation or classification decisions from these outputs.

## Access

Start the local service and use the owner listener to issue a key with `{"scopes":["retrieval"],"ttl_seconds":600}`. Use a dedicated key per test identity. All operations use POST with JSON on the data listener. Use the test bearer except on the Gemini data route, which takes `x-goog-api-key`. No URL parameters are supported. An optional provider restriction must match the namespace. Optional model lists restrict the named model and exclude unmodeled operations such as collection management. For the Vertex profile set label to the project ID and omit provider. Limits include 128 KiB per request and 2,048 bytes per embedding text.

## Vectors

| Route and reference | Local contract |
| --- | --- |
| [OpenAI](https://developers.openai.com/api/docs/guides/embeddings) `/openai/v1/embeddings` | text-embedding-3-small, input string or up to 64 strings, dimensions 2–64, encoding_format float or base64. Binary values are little-endian float32. |
| [Perplexity](https://docs.perplexity.ai/docs/embeddings/contextualized-embeddings) `/perplexity/v1/contextualizedembeddings` | pplx-embed-context-v1-0.6b, up to 16 groups of 16 text chunks, maximum 64 chunks. Preserve outer and inner indexes. Local encoding and dimension choices follow the ordinary fixture. |
| [Gemini](https://ai.google.dev/gemini-api/docs/embeddings) `/gemini/v1beta/models/gemini-embedding-2:embedContent` | content.parts with up to eight text or PNG inlineData items. Optional outputDimensionality. No remote files. The PNG marker checks the signature and minimum size only. |

The first two coordinates count the words red and blue. Purple contributes one of each. Without a match, the first SHA-256 byte modulo dimension selects one coordinate. A contextual chunk adds one quarter of its group's coordinate sums. Multimodal inputs add the part vectors. A marked PNG contributes the blue axis. No image content is inferred.

## Collections and readback

POST this request to `/retrieval/v1/index` to create or replace the four-document notes collection from the reviewed seed.

```json
{"collection":"notes","request":"initial","command":{"op":"rebuild"}}
```

Then search the same key's index.

```json
{"collection":"notes","command":{"op":"search","vector":[2,1],"limit":2}}
```

Expect plum then apple. Pass the returned next value as cursor in the same command to get berry then sky. Cosine similarity orders results, then document ID breaks ties. Optional filter is a map of exact metadata pairs, combined with AND. A cursor binds key, collection, revision, vector, filter and page size. It is a consistency marker and grants no access. Reranking at `/retrieval/v1/rerank` accepts query and documents as strings and returns original indexes with cosine scores. Ties keep the original order.

| Command op | Other command fields | Effect |
| --- | --- | --- |
| create | dimensions | New empty named collection. |
| rebuild | none | Replace notes with the [pinned seed](../fixtures/retrieval.json) at a new revision. |
| upsert | expected, document | Insert or replace one document with id, text, vector and metadata at the current revision. |
| remove | expected, id | Withdraw the named document at the current revision. |
| search | vector, optional filter, limit and cursor | Up to 32 results per page, with citation records. |
| file_search | query, optional limit | Rank stored documents using the same fixture embedding. No filesystem access. |
| citation | id, revision, start, end, quote | Validate a nonempty half-open UTF-8 byte interval and exact content. Removed documents give 404, stale revisions 409 and mismatched quotes 400. |

Each mutation needs a unique top-level request ID. Exact retries return their original receipt. Reusing the ID for a different request fails. The tenant holds at most eight collections, 64 documents per collection and 256 mutation receipts. Each document has up to 512 bytes of reviewed synthetic text, eight metadata pairs and a finite nonzero vector. Use a new token for a rebuild. If the tenant is full, revoke its key, issue a fresh one and rebuild. Expired keys are retired during housekeeping. Restart clears all memory.

## Documents and decisions

The [Mistral OCR](https://docs.mistral.ai/capabilities/document_ai/basic_ocr) subset at `/mistral/v1/ocr` accepts model mistral-ocr-latest and `{"type":"file","file_id":"invoice"}` as document. Optional pages uses zero-based indexes. Page 0 has Markdown, a table, page dimensions and a bounding box. Page 1 produces a local corrupt_page error while preserving successful pages. No PDF, image or external URL is opened.

The [moderation](https://developers.openai.com/api/docs/guides/moderation) subset at `/openai/v1/moderations` accepts omni-moderation-latest and one string or an ordered batch of up to 32. Only the exact marker fixture-reject raises the synthetic violence flag.

| Profile and reference | Input and answer contract |
| --- | --- |
| [OpenAI Decisions](https://developers.openai.com/api/reference/resources/decisions/methods/create) `/openai/v1/decisions` | gpt-6-luna, text input, ordered questions with instructions and optional unique names. Predicate returns probability. Choice uses choices with string or boolean value. Score uses labeled levels. Input fixture-refuse returns typed refusals. |
| [Gemini Decisions](https://ai.google.dev/gemini-api/docs/decisions) `/gemini/v1beta/decisions` | gemini-decision-1 or gemini-decision-2, text input and named questions. Named answers for noul, choice and score. |
| [Vertex Decisions](https://docs.cloud.google.com/gemini/platform/models/capabilities/decisions) `/vertex/v1beta1/projects/{project}/locations/{location}/decisions` | Same text profile for gemini-decision-2 only, with project-bound bearer and global, us or eu location. |
| [System One](https://docs.system-one.dev/en/docs/api) `/systemone/v1/systemone` | systemone-fixture, shared text state and named questions with instructions. Noul returns a scalar. Choice uses a criteria map. Score uses an ordered criteria array. No real model catalog or upstream-provider mapping. |
| Local `/retrieval/v1/classify` and `/retrieval/v1/score` | Input and a single choice or score question in the named-question format. |

Up to 16 questions, 2–16 options and 2–10 levels. The scenario selects its alternate branch only when the wrapping sum of x-mock-seed and x-mock-event is 3 modulo 4. The default is zero. A matching string option wins by default, otherwise the first option wins. Maps use sorted keys. The alternate advances one option or switches score preference from highest to lowest. The selected option receives 0.8 and shares the remaining 0.2 among alternatives. Score is the weighted mean of zero-based levels. Returned confidence is a separate fixture constant, 0.8 or 0.6 for System One choices and scores. These are not statistical estimates.

The [SDK probes](../checks/sdk.py) cover OpenAI Python 3.76.1 embedding decoding and ordered decision answers and google-genai 3.12.0 Gemini choice and noul answers. Other operations use the [raw client](../checks/retrieval.py). Review date is 30 December 2026. No external inference or consultation of real data.
