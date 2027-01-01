# Run an HTTP fixture as a service project

[API Studio](api-studio.md) · [API Client](api-client.md) · [Order journeys](service-journeys.md) · [Connected shop](service-mixed.md) · [Offline reference](service-reference.md) · [Example](../examples/services.json) · [Typed routes and forms](service-http.md) · [Application identity](service-identities.md) · [Uploads](service-uploads.md) · [Contracts](service-contracts.md) · [Response rules](service-behavior.md) · [Existing custom routes](custom-apis.md) · [Roadmap](../phases/08-services.md#m50) · [Wire checks](../checks/services.py) · [Independent MCP client](../checks/mcp-client/services.mjs)

This first profile serves synthetic HTTP fixtures and can enable the existing AI providers on the same local data listener. It requires a build with the server feature. The ordinary AI demo and the existing custom API designer keep their original startup behavior. Save this design using [portable project files](service-files.md). Use the [saved shop](service-data.md) for persistent application records and the [GraphQL catalog](service-graphql.md) for typed operations. A realtime build supports [document formats and SOAP](service-documents.md) and [HTTPS client testing](service-compat.md). Use [WebSocket rooms](service-sockets.md), [TCP and UDP device fixtures](service-peers.md), a [local MQTT broker](service-mqtt.md) or a [gRPC station](service-grpc.md) with a realtime-enabled build.

## First request

Use a fresh private directory. In one terminal, start the server and leave it running. Use an absolute path to the executable if it is outside your command search path.

```sh
umask 077
export ANTIGEM_NO_UPDATE=1
antigem-mock serve --services --require-key --ready ready.json
```

The ready file names two numeric loopback endpoints and a private credential handoff. Keep both files private. The temporary test key can only reach service HTTP routes labeled `default`. The owner controls the active service list. The server starts with no active project. A blank model catalog is valid.

In a second terminal in the same directory, extract the sample and review the proposed operation. Python here only prepares JSON for the CLI. The application does not need Python to serve requests.

```sh
antigem-mock example services.json > shop.json
python3 - <<'PY' | antigem-mock api ready.json POST /control/v1/services - > review.json
import json
project = json.load(open("shop.json"))
sample = dict(method="GET", target="/services/v1/inventory/items/p2?region=north", account="default")
print(json.dumps(dict(action="preview", expected=0, project=project, sample=sample)))
PY
python3 -m json.tool review.json
```

Check the returned project, added service `inventory`, matched route `lookup`, effective status 200 and review digest. The preview has no application effect. Activate the reviewed version and try two regions.

```sh
python3 - <<'PY' | antigem-mock api ready.json POST /control/v1/services -
import json
r = json.load(open("review.json"))
print(json.dumps(dict(action="activate", expected=r["revision"], project=r["project"], reviewed=r["review"])))
PY
antigem-mock api ready.json GET '/services/v1/inventory/items/p2?region=north'
antigem-mock api ready.json GET '/services/v1/inventory/items/p2?region=south'
```

The first read returns `{"available":true,"item":"p2"}`. The second returns 404 and a failing CLI status. The condition compares the extracted `zone` binding with the string `north`. A string and a number compare differently. A missing required query is an input error. No miss is forwarded.

## Operator contract

Use `GET /control/v1/services` for status or POST a JSON object with one of these actions. The Rust server library exposes `antigem_mock::server::services::Registry::default()` and `execute(&mut self, bytes)` for the same management objects in memory. The embedding host provides authentication and synchronization.

| Action | Input and result |
| --- | --- |
| status | Inspect the active project, revision, service limits, run count, restore availability and up to 32 recent decisions. Decisions omit raw requests, response values and keys. |
| import | Supply project `id`, `service` ID and v1 `document`. Inspect a separate draft and loss report. Routes using model rules or extension bindings stay visible but block activation in this profile. The legacy v1 registry is untouched. |
| preview | Supply `expected` revision, `project` and optional HTTP `sample` with method, target, account label and optional JSON body. Compile and lint, compare service IDs and return the normalized draft and a review digest. A successful sample includes a decision, custom headers and base64 wire body. |
| activate | Supply `expected`, the exact reviewed `project` and `reviewed` digest. The project ID must match the active one. Changes install atomically and advance the revision. |
| drain | Supply `expected`. Stop admitting new work, clear service run reservations and retain the prior plan for restore. An already produced response may still be in transit. |
| restore | Supply `expected`. Restore the previous plan once and advance the revision. This can also return to the initial inactive state. |

The review digest detects stale or changed input. The host grant supplies authorization. On a lost response, inspect status before attempting another change. If a new revision is already active, compare the active project with the intended draft. Refresh the preview on conflict. Stop the process to discard this in-memory registry. Save a reviewed source copy separately.

## MCP operator

For an assistant, configure the command `antigem-mock` and arguments `mcp --operator READY_FILE`. Use an absolute ready path. This separate stdio profile negotiates the 2025-11-25 handshake. It pins the server instance and exposes `service_status`, `service_import` and `service_preview`. Pass the table fields as tool arguments without the action. A tool result includes structured data and a JSON text equivalent. The same data rules apply to assistant and operator input.

An owner may launch with `--write` to add `service_activate`, `service_drain` and `service_restore` for this instance. That delegates real control of the active service list. Stop the operator process to withdraw that delegation. A caller cannot choose another path or grant itself write tools. The existing [test peer](mcp.md) has no operator tools. The launcher is a trusted local process with access to the handoff. Do not give an untrusted application access to that file.

## Project and limits

- Use schema `antigem.services/v1`, a project ID and 1–16 uniquely named services. IDs use 1–64 ASCII letters, digits, underscores or hyphens, subject to the existing sensitive marker checks. The normalized project limit is 256 KiB. The shared parser also bounds the outer message, strings, depth and node count.
- An HTTP service uses `kind` set to `http`, an ID, a [v1 document](custom-apis.md#mapping-and-framing) and optional `conditions` keyed by route ID. Each condition compares an extracted field to one scalar `equals` value. Use `/services/v1/{service}/...` on the data listener. V1 limits apply per service, including 32 routes, 128 KiB normalized document and bounded response framing.
- Use a dedicated test key with only scope `service`, a matching label and no provider or model restriction. A named `x-mock-run` reserves the current revision on the first successful service request for that key. Stale runs fail with 409 instead of crossing revisions. Choose another run or drain and restore. At most 256 reservations exist per registry. Optional `x-mock-version` must match the current revision.
- One service with `kind` set to `ai` and its own ID can open the existing provider routes. The server catalog, AI scenario and provider test keys stay separate. Removing the entry prevents new provider requests. The service profile supports the [socket adapter](service-sockets.md) with realtime enabled. It refuses remote binding and query keys. Legacy realtime and v1 custom routes remain available on an ordinary server outside this profile.
- Stop with Ctrl+C. Restart without `--services` to return to the existing AI workflow. Reapply a saved v1 route list using its original review procedure if needed. This profile never rewrites the original file.
