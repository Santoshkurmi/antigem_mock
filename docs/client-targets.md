# Test an explicitly approved target

[API Client](api-client.md) · [Host safety](safety.md) · [Independent HTTP and TLS peers](../checks/service_targets.py) · [Browser checks](../studio/targets.mjs)

The standard simulator serves local requests. An unmatched route never starts this client. With a private host profile, a trusted user can separately approve a bounded test against a disposable peer or an owned development service. Use synthetic request data and disposable credentials. This client does not provide general internet access.

## Target matrix

| Mode | Host setup | Behavior and evidence |
| --- | --- | --- |
| Simulator | --services | Data listener on IPv4 loopback. Test-key authentication, local requests and optional sockets. |
| One temporary test peer | --services --client-peer PORT | Owner-selected disposable IPv4 loopback fixture. Add --client-peer-capture to retain HTTP bodies or inspect peer sockets. Stop the simulator before releasing that port. Cannot coexist with a profile file. |
| Fixture profile | --services --client-targets PRIVATE.json | Linux x86-64. HTTP/1.1 on exactly 127.0.0.1 with a host-selected port, path and method. Tested in an isolated namespace, including cancellation. |
| Development profile | Add --allow-development and build with development | Linux x86-64, HTTPS only. One fixed DNS name for certificate verification, private CA, numeric loopback or RFC 1918 IPv4 address and fixed port. Tested with disposable TLS on loopback. No live external interoperability claim. |
| Other systems | Leave the private profile disabled | The optional host file is refused on unqualified operating systems. Ordinary service operation remains local. The server-only feature set rejects development authorization. |

## Local exercise

Start a disposable test server on an assigned loopback port. It should serve GET /colors with a JSON response. Replace the example port below with that exact port. Create a private file named targets.json **outside every shared project tree**. Only the account running the simulator should own and read this file. Use a trusted parent directory. Do not use a symlink, hard link or executable.

```json
{
  "schema":"antigem.targets/v1",
  "targets":[{
    "id":"orders", "kind":"fixture", "transport":"http",
    "address":"127.0.0.1", "host":"127.0.0.1", "port":48081,
    "methods":["GET"], "paths":["/colors"],
    "data":"synthetic", "effect":"read",
    "ttl_seconds":120, "per_second":5, "calls":10,
    "operators":["owner","helper"], "capture":true
  }]
}
```

```sh
chmod 600 targets.json
antigem-mock serve --services --client-targets targets.json --ready ready.json
```

1. Connect to Studio with the private session file. A profile file disables automatic login. Open **API Client → Targets** and choose orders.
2. Check the pinned address, allowed paths, credential indicators and budget. **Request access** creates a pending ticket. Only the host can approve or deny it. A ticket expires after 60 seconds if undecided.
3. Select GET and /colors. **Preview target request** resolves a masked request. Check the address and expected effect before choosing **Send reviewed request**. The preview token is single-use, bound to this request and grant, and expires in at most 30 seconds.
4. Review the receipt. Responses are consumed once by default. When the profile allows capture, request and approve a separate capture ticket, then enable retention for a particular send. Revoking capture forgets kept bodies. The profile's capture flag alone grants nothing.
5. Use **Stop my sends** to cancel this client's pending transfers and invalidate pending request previews. Revoke an individual ticket or use **Revoke all grants** to withdraw access across all target clients, including named assistants. The ordinary simulator remains available.

## Define a profile

- Choose one effect per profile. A read profile permits GET, HEAD and OPTIONS. A write profile permits POST, PUT, PATCH and DELETE. Declare only the methods used by the fixture. These labels describe the requested operation. The service itself must honor the intended effect.
- Select 1–32 exact ASCII paths per profile. No wildcard, encoded segment, dot segment, authority change or management path. Add query pairs separately. For ordinary application headers the approved set includes Accept, Accept-Language, If-Match, If-None-Match, Idempotency-Key, X-Request-ID and X-Fixture fields. The host supplies authorization, cookies, authority and message framing.
- Use up to 12 profiles, 1–1,000 sends per grant, 1–50 sends per rolling second per profile and a lifetime of 1–3,600 seconds. Up to four concurrent transfers are admitted per client. Bodies are capped at 64 KiB for requests and 256 KiB for responses.
- The optional private bearer field or cookie pair of name and value is supplied only by the host. Use bounded synthetic values. Never include owner or service keys. Reflected credential bytes and recognized sensitive response fields are withheld. A returned cookie is never forwarded on a later call. This screening cannot identify arbitrary disguised secrets.
- For a development profile, set kind to development, transport to https, host to the approved lowercase DNS certificate name, address to the pinned numeric IPv4 peer and ca_der to base64 DER for the approved **public CA certificate**. Never supply a private key. Use a dedicated trust root. A certificate must validate for the configured name and trust root. The port cannot be either simulator listener. No DNS lookup or system proxy is performed. The client verifies the connected address before writing HTTP.
- The host selects the startup file and grants at runtime. Neither a project nor the assistant supplies a CA or broadens the allowlist. Keep independent OS and network restrictions in place. The built-in HTTPS client uses the [rustls client configuration](https://docs.rs/rustls/latest/rustls/client/struct.ClientConfig.html) and the same explicitly selected provider as the portable updater.

## Operator and CLI

Use `POST /control/v1/service-client` with actions prefixed by `client_target_`. The management MCP equivalents begin with `service_client_target_`. Only operators explicitly listed in the host profile are eligible. Each named grant generation has independent tickets and result history.

| Operation | Access and input |
| --- | --- |
| status | Read available profiles and tickets, running IDs and bounded client receipts. A trusted owner sees pending approvals from other eligible operators. |
| request | State scope. Supply profile ID. For retention, also supply capture_for equal to an existing access ticket ID. |
| decide | Host only. Supply id and allow boolean. This operation is absent from the MCP tool list. |
| preview | Test scope. Supply grant, a standard client request with an approved path and method and optional capture boolean. Use no caller credentials, key ID or keep flag. |
| send | State scope. Repeat the exact inputs with reviewed set to the preview's review value. A changed or repeated approval fails. |
| result | State scope. Poll with id. A pending response includes progress. Unclaimed one-use bodies expire after 30 seconds or earlier on revocation. |
| stop, revoke | State scope. Supply a send ID for stop or omit it for all of this client's sends. Supply a ticket ID to withdraw a grant. |
| halt | Host only. Cancel pending targets and revoke every ticket. This operation is absent from the MCP tool list. |

The host can approve a pending request through Studio or the CLI. For example, after verifying ticket 1 belongs to the intended operator and target, use the following in the same private working directory.

```sh
antigem-mock api ready.json POST /control/v1/service-client '{"action":"client_target_decide","id":1,"allow":true}'
```

## Cancellation and receipts

Each send has a sequence, grant, profile, method, path, request digest, remaining call count and terminal disposition. Retain at most 32 results in private memory. Capture never extends past the access grant. Each transfer uses a fresh connection and closes it on completion, expiry, cancellation or revocation. New client calls require another review. Invalid, expired and reused reviews cannot send.

Redirects are refused and the target never changes. This follows [OWASP's defensive guidance on allowlists and redirects](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html). A lost response after handing a write to the transport has an uncertain outcome. There is no automatic retry. Check the service's own receipt or current resource before deciding whether to send a new request. See [HTTP retry semantics](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2). A local receipt cannot establish whether a different server committed a write. Restart without the profile to remove external access.
