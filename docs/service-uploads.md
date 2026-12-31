# Test uploads and private attachments

[HTTP profile](service-http.md) · [Upload project](../examples/service-uploads.json) · [Wire tests](../checks/service_uploads.py) · [Fixture origin](media.md#asset-provenance-and-checks)

Start a [service project](services.md#first-request) with `antigem-mock example service-uploads.json` instead of the inventory example. Use a fresh instance. The upload service is named `listings`. Keep all data synthetic. The in-memory store never opens a path supplied by a client.

## Run a sample without uploading a file

Supply this sample to `service_preview` with the example project and the current revision.

```json
{
  "method": "POST",
  "target": "/services/v1/listings/photo",
  "account": "default",
  "fixture": {
    "source": "synthetic-chart-16x12",
    "sha256": "cd99a37d0b53578395ed2545daaba6fb0e62e322a9f7de7a3352f992bc25e1bc",
    "label": "synthetic-chart"
  }
}
```

Expect 192 pixels, format png and label synthetic-chart. The allowed fixture is the existing generated 16 × 12 [test chart](../fixtures/media/chart-16x12.png). Its digest must match the embedded bytes. No arbitrary file, URL or module lookup is available. A saved collection can carry this fixture descriptor. Use an explicitly reviewed project for sharing. Previewing a fixture never stores a client attachment. Preview IDs such as `preview-0` cannot download a file.

## Upload a listing

Send multipart/form-data to `POST /services/v1/listings/listing`. Let the HTTP client set the boundary and include the service test key. Select a synthetic `X-Mock-Run` and a unique `X-Mock-Operation` per upload to make recovery easy.

| Field | Kind | Example |
| --- | --- | --- |
| metadata | application/json field | An object with title set to Lamp |
| tag | text field, repeated | one and two |
| photo | file | A declared PNG or JPEG |
| document | repeated files | A synthetic PDF and an opaque binary file with different filenames |

The example returns status 201 and the image dimensions, tags, image reference, document names and ordered document references. Each file field can occur more than once with distinct filenames. The service checks a complete batch before publication. Abandoning a partial body stores no files. Use the independent [test client](../checks/service_uploads.py) to see the exact bytes for a boundary split across several chunks.

### Configure a route

In the HTTP service's `uploads` object, map a v2 POST, PUT or PATCH route ID to a mode and positive `ttl_ms` up to 86,400,000. A successful route can publish files. Error responses do not publish them.

| Mode | Input | Selector examples |
| --- | --- | --- |
| multipart | Strict form-data with quoted names. File parts also carry quoted filenames and explicit content types. | `part.metadata.title`, `part.tag[]`, `file.photo.width`, `file.document.id[]` |
| raw | Body with a supported content type. Set field to the desired binding name. | `file.image.format`, `file.image.pixels` |
| base64 | JSON body containing one standard base64 field. Set field and media in the policy. Other object members are fields. | `file.data.size`, `part.description` |

File attributes include field, name, zero-based part index, declared and detected MIME, size, sha256, id and optional label. PNG and JPEG also have format, width, height and pixels. Use `[]` for repeated values. Configure a fixture descriptor in the policy's fixtures list to label a byte-identical upload. A label is a simulated content classification. This version performs no general object recognition.

## Receipts and recovery

All paths below are relative to `/services/v1/listings`. Use the original service key, run, actor and application subject. Use the same application proof rules as for the upload. Keep keys short-lived and the client on loopback.

| Request | Behavior |
| --- | --- |
| GET /_files/receipts/{operation} | Resolve a lost reply. Return current private file metadata, expiry and modification state. |
| GET /_files/{id} | Return the bytes as a download with no-store, nosniff and a sandbox policy. |
| PUT /_files/{id} | Revalidate the replacement against the original MIME type. Keep the reference and original expiry. |
| DELETE /_files/{id} | Delete that file. A modified receipt blocks replay of the original operation. |
| DELETE /_files/ | Purge all upload receipts and files for the current scope. |

The success header `X-Service-Upload` identifies the receipt. Without an operation ID the server derives one from the body. Supply an ID in advance when testing lost replies. An identical request using the same operation recovers its handles without spending the file quota twice. The fingerprint includes the raw body, method, target and content type. Changing even the multipart boundary changes the fingerprint. Inspect the receipt before resending. Expiry, deletion and replacement do not grant access to a different key or actor.

Operators can use `service_attachments` through `--projects` for aggregate counts and sizes. Add `--write` for `service_purge_uploads`, with expected revision, service, key_id and run. Purge affects all actors and subjects of that selected run. The corresponding owner actions are attachments and purge_uploads. Activating, draining, restoring or restarting clears the in-memory file store. This temporary storage is separate from the future saved data store.

## Parser and storage limits

| Boundary | Profile |
| --- | --- |
| Transfer | 1 MiB request, three-second body deadline and at most 32 concurrent data connections. Multipart checks part boundaries incrementally and validates the complete batch again before committing. |
| Parts | Up to 16 total, eight files, 2,048 header bytes per part, 16 KiB per nonfile field, 256 KiB per file. Require ASCII filenames with letters, digits, dot, underscore or hyphen. Reject traversal, duplicate names ignoring case and active types. |
| Images | PNG and JPEG signatures, bounded decode, a maximum 4,096 pixels per dimension and 262,144 pixels per image. Refuse animated PNG and incomplete fixtures. No image preview, metadata extraction beyond the listed fields or general media compatibility claim. |
| Other files | PDF signature only, UTF-8 text/plain and opaque application/octet-stream. Unknown opaque bytes are never executed. No document rendering, full PDF validation or malware inspection. |
| JSON | The existing parser budget of 64 KiB per string also constrains a base64 field. |
| Storage | Up to 64 files and 1 MiB per test key across runs, 16 MiB overall and 256 active receipts. Deleted files release bytes. Purge or expiry releases their receipts. |

Keep report contents separate from private receipts. Decisions record selector names, source, counts, shapes and response sizes. They exclude the original bytes, filenames and attachment handles.
