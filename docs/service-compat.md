# Test HTTPS clients on loopback

[Profile](../examples/service-compat.json) · [HTTP and TLS tests](../checks/service_compat.py) · [Browser checks](../studio/compat.mjs) · [Service projects](services.md)

## Try it in Studio

1. Start `antigem-mock ui --services` with realtime support. Choose **HTTP compatibility** in **API Studio** and **Use template**. Select HTTP/1.1, HTTP/2 or both. Edit the response text, private cache duration and extension methods. Review and activate.
2. Choose **Open HTTPS client**. Enter a service key number. Leave the browser port blank for a native client. For a browser app, enter the port of one local test origin at `http://127.0.0.1`. The port must be at least 1024. Start the listener.
3. Select the protocol and request method. Use **First four bytes** to expect 206, **Stale validator** for 412 or **Refuse redirect** for 307. Change the expected status to check that a mismatch is reported. Use **Invalid JSON** to test a client that expects a well-formed response.
4. Inspect the certificate fingerprint, protocol and connection counts. Stop the listener when done. A restart generates a fresh key, certificate and ticket. No trust store is edited.

## Transport and authorization

The host opens a separate IPv4 loopback port for an explicit service-only grant. The profile accepts TLS 1.3 with ALPN only. A client offering both protocols normally negotiates HTTP/2. Unknown protocols, older TLS and missing negotiation receive no HTTP response. No cleartext fallback, HTTP/3, tunneling, reflection or proxy mode is provided.

The certificate is self-signed for 127.0.0.1. An external client should trust the returned certificate only within that test session and validate the address. Keep the temporary ticket in memory. Use it as bearer authorization for the fixture and discard it at shutdown. Never send an owner or service API key to this port. The management API is served separately and remains inaccessible here.

## Methods on /fixture

| Method | Behavior |
| --- | --- |
| GET | Fixed UTF-8 text, byte ranges and conditional caching |
| HEAD | Same representation length and validators as an ordinary GET, with no body |
| POST, PUT, PATCH, DELETE | Check the request body and preconditions, then serve the configured text. No storage changes. |
| REPORT, PROPFIND | Declared extensions in the example. These test method dispatch only. |
| Other declared extensions | Up to eight unique uppercase names, 2–20 letters or hyphens, with the same fixture behavior |
| OPTIONS | Method list. A matching browser origin may request an allowed method and headers without a ticket. Actual resource requests require one. |
| CONNECT, TRACE, TRACK, PRI, undeclared methods | Refused. Protocol-level refusals can close the connection. Method override headers and Upgrade are rejected. |

The CORS profile checks one exact origin. It accepts authorization, content-type, range and the three supported conditional headers. It exposes ETag, Content-Range, X-Protocol and X-Sample-Cookie. The fixture offers a short-lived secure HttpOnly partitioned cookie scoped to /fixture. Cookie presence never grants access.

| Feature | Boundary |
| --- | --- |
| Caching | Private max-age from 0 to 300 seconds. Strong per-representation ETag. If-Match, If-None-Match and If-Range accept tags. No date validators. |
| Ranges | One inclusive, open-ended or suffix byte range. A stale If-Range returns the full response. An invalid range returns 416 and the length. Ranges use identity encoding. |
| Compression | A bare gzip token selects a compressed response. Weighted preferences are outside the profile. Identity and gzip inputs have separate 32 KiB wire and decoded caps. |
| Request text | UTF-8, optional text/plain or application/json type. The fixture reports the decoded length. It does not execute a method or reflect supplied text. |
| /redirect | One fixed relative 307. The native client never follows the target. |
| /parts | Multipart mixed response containing the configured text and a JSON part |
| /slow | GET returns 24 paced 1 KiB frames. Reset the stream to test cancellation. |
| /broken | HTTP 200 and a deliberately incomplete JSON object |
| Capacity | 16 connections, 8 simultaneous HTTP/2 streams per connection, 16 admitted requests per listener. Two seconds for handshake, three for request processing, 30 for connection lifetime. |

## Native CLI and management MCP

Use a private ready file and substitute the current revision and service key number. These calls start the listener, make a native HTTP/2 request, inspect diagnostics and stop it.

```sh
antigem-mock api ready.json POST /control/v1/service-compat '{"action":"compat_start","service":"web","expected":1,"key_id":1}'
antigem-mock api ready.json POST /control/v1/service-compat '{"action":"compat_play","service":"web","expected":1,"call":{"protocol":"http2","method":"GET","path":"/fixture","headers":{"range":"bytes=0-3"},"expect_status":206,"expect_text":"blue"}}'
antigem-mock api ready.json POST /control/v1/service-compat '{"action":"compat_status"}'
antigem-mock api ready.json POST /control/v1/service-compat '{"action":"compat_stop","service":"web","expected":1}'
```

A reader may call `service_compat_status`. Owners with write access can call `service_compat_start`, `service_compat_play`, `service_compat_ticket` and `service_compat_stop` with the same arguments, omitting the action. The private ticket operation takes the service and expected revision. The native editor accepts a fixed fixture path, a body up to 8 KiB and a limited set of lowercase headers. It reports a cookie offer without returning the cookie value.

Inspect status before retrying a lost start. The same grant and origin identify the existing listener. Stop it before changing either setting. Revoke the service key or drain the project to close active connections. Remove the compatibility service for a build without realtime. The regular HTTP data listener does not depend on the HTTPS fixture.
