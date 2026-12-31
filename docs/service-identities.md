# Test application login and access rules

[Example policy](../examples/service-identities.json) · [Service commands](services.md) · [Typed fields](service-http.md) · [Identity tests](../checks/service_identities.py)

Use a disposable local client and synthetic data. These opaque fixtures simulate identity outcomes. There is no external identity provider, JWT verification or production session security.

## Two independent checks

1. The simulator admits a test key with only the `service` scope. Put the key in `X-Mock-Service-Key` on `/services/v1/...` when the application needs its own Authorization header. A route still requires the matching test-key label. The original bearer location remains usable for host-only calls.
2. A service with an `identity` policy then checks the application credential. Choose exactly one of the following. Conflicting inputs fail even when one credential is valid. A real browser that retains the session cookie should omit the bearer header or use a separate cookie jar.

| Scheme | Input | Lifetime |
| --- | --- | --- |
| anonymous | Omit the application credential on a route that allows anonymous access. | Host admission still applies. |
| basic | Authorization with Basic and the standard base64 representation of the synthetic username and password pair. | Ends at provisioning expiry or revocation. |
| api_key | X-Api-Key containing the generated application key. | Ends at provisioning expiry or revocation. |
| bearer | Authorization with Bearer and the latest access token. | Ends at access expiry, rotation, logout or revocation. |
| cookie | Cookie containing the synthetic app_session from login or refresh. | Same server lifetime as the access token. |

Keep the owner credential on the control listener. Never put a key in a URL, a project file, a shared recording or an assistant prompt. Application credentials cannot open a control session or be used as a provider key.

## First session

Use the [service guide](services.md#first-request) with `antigem-mock example service-identities.json` as the project. Omit the original inventory sample. To dry-run the protected route without provisioning a secret, include this `sample` in a preview.

```json
{
  "method":"GET",
  "target":"/services/v1/shop/shops/north/buyers/ada/orders",
  "account":"default",
  "principal":{"subject":"ada","scheme":"bearer"}
}
```

The returned buyer is ada. Change north to south for a denial. A preview claim is accepted only for policy simulation. Actual data requests require a real local fixture grant. Preview never issues tokens or consumes a quota. You can save the same principal alias in a project request.

After activation at revision 1, POST these management objects to `/control/v1/service-identities` through the authenticated owner client.

| Action | Fields | Result |
| --- | --- | --- |
| provision | expected, service, subject, key_id, ttl_ms | Allocate one expiring identity bound to the selected host key ID. Return a random handle and expiry. |
| reveal | expected, handle | Return the private username, password and API key once. Read directly into local test client memory. If lost, revoke and provision again. |
| identities | None | Inspect handles, alias, service, expiry and whether a handoff or session exists. |
| revoke | expected, handle | Remove one identity and all its session material. |
| revoke_issuer | expected, service | Remove all current identities for that service. Future provisioning is still available. |

For a fresh service instance the bootstrap service key ID is 1. A sample provisioning request follows.

```json
{"action":"provision","expected":1,"service":"shop","subject":"ada","key_id":1,"ttl_ms":60000}
```

Add `--identities` to the [operator](services.md#mcp-operator) to offer `service_identities`. With `--write`, also offer `service_provision`, `service_revoke` and `service_revoke_issuer`. The private reveal action is never an MCP tool. Use claims and scoped previews in automated design loops. The independent [local client](../checks/service_identities.py) demonstrates the grant exchange without printing credentials.

## Login, renewal and recovery

POST an empty body with the host key and the indicated application proof. These paths are relative to `/services/v1/shop`. Do not append a query.

| Path | Proof | Observable effect |
| --- | --- | --- |
| `/_auth/login` | Basic or API key | Replace any prior session. Return access and refresh tokens, virtual deadlines and a scoped HttpOnly cookie. |
| `/_auth/refresh` | Bearer with the current refresh token | Replace both tokens and the session cookie atomically. Only one simultaneous use succeeds. |
| `/_auth/logout` | Current access bearer or session cookie | Clear the session, expire the cookie and retain the underlying login credential until it is revoked. |

If a refresh reply is lost, the previous proof may already have been spent. Start a new synthetic login to replace the uncertain session. If the underlying handoff is lost, revoke it and provision again. A truncated upload cannot commit logout. Activation, drain, restore and process exit clear all grants. Restarting a saved project requires fresh local credentials.

## Policy and denial order

- Every route in an identity-enabled v2 service must have a policy and the same host account label. Use explicit anonymous routes. A missing, expired, conflicting, unknown or wrong-audience proof gets 401 with a fixture challenge. An application may supply safe error labels for 401, 403 and 429. The host's own errors remain independent.
- One service supports up to 64 declared subjects. Membership, audience, roles and scopes come from the reviewed subject table. A principal can see only its own service and host key. Use separate subjects and handles to test other tenants.
- An optional `quota` sets calls and window_ms per provisioned identity. Authenticated resource attempts consume it before route-level authorization. Login, refresh, logout and anonymous requests bypass this counter. On exhaustion return 429 with Retry-After using the configured window rounded up to seconds.
- Require an allowed scheme, reject any denied role, require all named scopes, then require at least one listed role if specified. Bind tenant_path and owner_path to simple named path captures. A mismatch is 403. Check these rules before selecting protected fields.
- Use `claim.subject`, `claim.tenant`, `claim.roles`, `claim.scopes`, `claim.scheme`, `claim.issuer` and `claim.audience` in approved response bindings. Anonymous callers have only the scheme. No raw credential selector is available.
- Up to 128 live handles can be held at once. Use positive millisecond lifetimes no greater than 86,400,000. Access must be shorter than refresh. Both are capped by the underlying grant. Use the existing virtual clock to cross expiry exactly. A client time hint cannot change these checks. The host key's real expiry and revocation still apply.
