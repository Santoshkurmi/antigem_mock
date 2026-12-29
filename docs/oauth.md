# Synthetic OAuth issuer

[Service guide](server.md) · [Usage accounts](accounts.md) · [Runnable clients](../checks/accounts.py)

This fixture lets an application encounter a pending login, approval, denial, expiry or refresh without reaching a real identity provider. It is disabled until the owner registers a client. Use only generated synthetic identifiers and a test application on the same isolated machine. It uses numeric loopback HTTP and is unsuitable for production authentication. There is no browser redirect, external callback or real account login.

## Register a client

On the owner listener, POST JSON to `/control/v1/oauth` with the owner bearer. A registration returns HTTP 201 with client_id, the allowed scope string and, for client credentials, a one-time client_secret. A device client is public and has no secret. The optional account must already exist in the [virtual ledger](accounts.md).

```json
{"action":"register","identity":"qa","provider":"openai","flow":"device_code","scopes":["models","generate"],"ttl_seconds":120}
```

GET the same route for a list with no credentials. POST `{"action":"remove","client_id":"ID"}` to revoke the current grant and delete the registration. The process accepts at most 64 clients. The supported provider names are openai, anthropic and gemini. Present the issued token using the [provider's test credential header](server.md#try-a-check-from-a-second-terminal).

| Scope | Eligible surface |
| --- | --- |
| models | Model discovery and detail |
| generate | Generation and count operations |
| debug | Inspect, explain and simulate |
| store | Stored response operations and cache fixtures |
| jobs | Job and batch paths where available |

A scope never enables a missing route. The check endpoints only verify credentials. The owner listener always requires the independent owner key. The same optional `scopes` array works on ordinary test-key creation. Omitting it on an ordinary test key preserves existing unrestricted test operations within that key's provider and model permissions.

## Exchange credentials on the data listener

Use GET `/.well-known/oauth-authorization-server` for the local issuer and endpoint metadata. POST form data using `application/x-www-form-urlencoded`. Keep secrets out of the URL. Duplicate form fields, unsupported fields, cookies, bearer headers, query strings and external redirect destinations are refused. Requests are bounded to 8 KiB.

### Client credentials

Register with flow `client_credentials`. POST client_id, client_secret, grant_type set to client_credentials and an optional space-separated scope subset to `/oauth/token`. The response contains access_token, token_type, expires_in and scope. This profile issues one active token per registration. Another successful exchange invalidates the previous token. Request a new token when it expires.

### Device authorization

1. POST client_id and optional scope to `/oauth/device`. The response includes device_code, user_code, verification_uri, expires_in and interval. A new request replaces that client's pending code.
2. Poll `/oauth/token` with client_id, device_code and `grant_type=urn:ietf:params:oauth:grant-type:device_code`. Use the server interval. Early polling produces slow_down. A pending decision returns authorization_pending.
3. On the owner listener POST `{"action":"approve","user_code":"CODE"}` or `{"action":"deny","user_code":"CODE"}` to `/control/v1/oauth`. The verification URL contains instructions only. Only the owner can approve. A second decision fails.
4. After the interval, poll once more. Approval issues a token pair. Denial returns access_denied. Device codes expire after five simulated minutes. A consumed code cannot issue another token.
5. POST client_id, grant_type set to refresh_token, refresh_token and optionally a narrower scope to `/oauth/token`. The returned pair replaces the previous one. Reusing any of the last 16 retired refresh tokens invalidates the active pair. Refresh tokens expire after one simulated hour.

Both token flows use a 1–86,400 second access lifetime. The earlier of the monotonic deadline and the [virtual provider deadline](timeline.md#pause-a-real-local-client) wins. Advancing time beyond a live token's expiry interrupts its stream. Revocation also wakes a paused delivery. A new access token gets a new key ID, so a linked account retains its balance while its previous key's prefixes remain isolated.

To revoke, POST client_id, token and the client secret if applicable to `/oauth/revoke`. The matching pair is invalidated. Unknown tokens give the same empty success response. All registrations and tokens disappear at shutdown.

## Reference contracts

These profiles exercise portions of [client credentials and refresh](https://www.rfc-editor.org/rfc/rfc6749.html), [device authorization](https://www.rfc-editor.org/rfc/rfc8628.html), [issuer metadata](https://www.rfc-editor.org/rfc/rfc8414.html), [token revocation](https://www.rfc-editor.org/rfc/rfc7009.html) and [refresh rotation](https://www.rfc-editor.org/rfc/rfc9700.html#section-4.14). Their scope is limited to generated credentials and the documented local endpoints.
