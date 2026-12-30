# Files, media and background work

[Local service](server.md) · [Fixture inventory](../fixtures/media/SHA256SUMS) · [Wire and decoder checks](../checks/media.py)

This is a data-only media lab. It serves reviewed test assets from the executable and user-supplied synthetic bytes from volatile memory. A prompt selects a fixed response. Nothing calls a model, opens a supplied filename, resolves a user URL or sends a webhook. Test the client in a disposable profile without credentials, personal files or automatic uploads.

## Identity and storage

Start `antigem-mock serve`. Issue a dedicated test identity with `{"scopes":["media"],"ttl_seconds":600}` through the owner key API. Omit provider and models. Use the returned test bearer on the data listener. Even an initial broad test key cannot use the media lab. Every returned URL uses the server's numeric data origin and still requires the same key.

A bucket belongs to one key. Limits are eight buckets, 64 files and 1 MiB of retained file bytes per bucket, 32 cached handles, 32 jobs and eight input files per batch. The overall retained file budget is 8 MiB. The service writes zero media bytes to disk. The 1 MiB request bound and 64 KiB JSON scalar limit apply before file storage. GET `/control/v1/media` with the owner bearer to check quotas, counts and actual retained bytes. POST `{"action":"purge","key_id":2}` with the correct ID to release an entire bucket. Expiry and housekeeping also release references. Restart discards all content and grants.

## Upload and retrieve

POST `/media/v1/files` or `/openai/v1/files`. This is the local file envelope, including on the OpenAI-shaped path. Use JSON with mime, base64 data and optional ttl_ms from 1 to 60,000. The default is 60,000 provider milliseconds. For example, the following uploads four bytes.

```json
{"mime":"text/plain","data":"VGVzdA==","ttl_ms":5000}
```

Multipart uploads accept `multipart/form-data` with a simple boundary, CRLF framing, one file part and purpose batch, assistants or user_data. Supply a filename consisting of a simple label and a part MIME. No path components, duplicates, preambles, trailing data or additional headers. The file field is capped at 256 KiB. Accepted types are text/plain with synthetic UTF-8 text, image/png with a PNG marker and audio/wav with RIFF/WAVE markers. Recognition is intentionally shallow. Treat opaque user bytes as untrusted. The server only selects a known byte-for-byte fixture for transformations.

| Method and path under /media/v1 | Result |
| --- | --- |
| GET files/{id} | Identifier, media type, byte count, expiry and local URL |
| GET files/{id}/content | Binary attachment in chunks of at most 4,096 bytes. Single inclusive, open-ended and suffix byte ranges return 206. Invalid ranges return 416 with the total size. |
| DELETE files/{id} | Remove content and cached references. An active batch pins its input against deletion but cannot extend expiry. |
| POST cache | Supply file_id and optional ttl_ms. Cache lifetime cannot exceed source lifetime. |
| GET cache/{id} | Read the referenced bytes while both handles are live. |

File detail, content and delete also accept the OpenAI-shaped files prefix. Downloads use attachment disposition, no-store, nosniff and a sandbox policy. Set `x-mock-corrupt: truncate` to deliberately serve only the first five bytes of a binary response. Content-Length describes actual delivery.

## Jobs, failed delivery and recovery

POST `/media/v1/jobs` with a unique request ID, kind, ttl_ms and optional fault. Exact retries return the retained job. Changing a token's meaning returns 409. Batch jobs take a nonempty files list. Video and predict jobs take no input references. The only faults are none, render and delivery.

```json
{"request":"clip-one","kind":"video","ttl_ms":30000,"fault":"delivery"}
```

GET `/media/v1/jobs/{id}` to poll. The job is queued until 10 virtual ms, processing until 100 ms, then completed or failed. The [provider clock](timeline.md) controls progress. A processing image or video includes a base64 preview. A completed job returns an authenticated output link that expires with the job. Batch output contains JSON lines with per-file hashes and sizes. An expired input or exhausted file budget prevents publication.

POST an empty JSON object to a job's `cancel`, `retry` or `redeliver` suffix. Cancel only pending work. A failed render may retry once within the original lifetime. The local inbox at `GET /media/v1/inbox` deduplicates by job and attempt. A delivery fault leaves the result available and the inbox empty for that attempt until redelivery. External destinations are refused.

An owner can POST `{"action":"checkpoint","key_id":2,"id":"job-..." }` to `/control/v1/media` for a pending first-attempt video or prediction. Save the returned packet privately. It includes only a synthetic job specification, virtual age, format and checksum. After restarting, review it and POST action restore with a fresh key_id and the packet. The job receives a new ID and resumes with its remaining virtual lifetime. Changed content invalidates the checksum, and a repeated restore into the same active bucket fails. Checksums are not authentication. Never use an untrusted packet. Uploads, batches, completed outputs, delivery events and credentials are not restored.

## Media profiles

The route review on 30 December 2026 uses [image generation](https://developers.openai.com/api/docs/guides/image-generation), [speech](https://developers.openai.com/api/docs/guides/text-to-speech), [transcription](https://developers.openai.com/api/docs/guides/speech-to-text) and [long-running video](https://developers.openai.com/api/docs/guides/video-generation) as references. The following are test-only model IDs and bounded HTTP subsets, without vendor SDK or live inference claims.

| POST path | Input and expected shape |
| --- | --- |
| /openai/v1/images/generations | Model fixture-image and prompt chart. Choose response_format b64_json or url. Stream true with partial_images 1 and inline output emits a small partial image and the complete chart as named SSE events. |
| /openai/v1/images/edits | Multipart image equal to the full chart, model fixture-image, prompt flip. Returns the reviewed horizontal flip. |
| /openai/v1/audio/speech | Model fixture-speech, input test, voice fixture, response_format wav. Binary mono PCM audio. |
| /openai/v1/audio/transcriptions | Multipart file equal to the test WAV and model fixture-transcribe. Response formats json, verbose_json with a timed segment, srt and vtt. |
| /media/v1/models/chart:predict | Instances array containing exactly one object with prompt chart. Returns predictions with inline PNG bytes. |
| /media/v1/models/chart:predictLongRunning | Same input plus a request ID. Poll the returned name with GET under /media/v1/operations for the output reference. |
| /media/v1/jobs | Local batch, prediction or video workflow described above. No vendor-hosted video API or external cached-content storage. |

## Asset provenance and checks

The five [reviewed binary fixtures](../fixtures/media/SHA256SUMS) were produced offline. FFmpeg 9.1 testsrc generated the 64×48 and 16×12 diagnostic charts, the horizontal flip and a silent eight-frame 64×48 VP9 WebM at 8 fps. eSpeak NG 1.52.0, English voice at speed 150, generated the word test as 17,229 mono 16-bit samples at 22,050 Hz. No external footage, recordings, human likenesses or music were used. The service contains fixed bytes and has no media tool dependency. The Linux verification host needs FFmpeg for independent, pipe-only decoding of the pinned fixtures. Python checks WAV parameters, range contents and subtitles. A damaged stream must fail decoding. Verify the hashes before replacing any fixture.
