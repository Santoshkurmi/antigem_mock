# Connect a client and edit a profile

[Open the studio](dashboard.md) · [Model contract](catalog.md) · [Key scopes](oauth.md) · [Accounting](accounts.md)

For the [illustrated walkthrough](user_guide.md#make-your-first-model), launch `antigem-mock ui` and open the Studio address. From source use `pnpm --dir studio start`. Profile changes affect the current local service. Use **Export draft** to keep a catalog between server starts. Supply its path to `serve --catalog FILE` on the next launch. No profile forwards traffic to a provider.

## Pick a protocol

Open **Providers**. Select Chat Completions, Responses, the Open Responses subset, Messages, Messages gateway or GenerateContent. Select a version and model. Copy the displayed local base URL or the Python SDK example. The examples contain only the placeholder TEST_KEY. Replace it locally with one generated test credential.

| Profile | Base path on the data listener | Request path relative to that base |
| --- | --- | --- |
| OpenAI Chat | /openai/v1 | /chat/completions |
| OpenAI Responses | /openai/v1 | /responses |
| Open Responses | /openresponses/v1 | /responses |
| Claude Messages | /anthropic | /v1/messages |
| Messages gateway | /anthropic-gateway | /v1/messages |
| Gemini | /gemini | /v1beta/models/ID:generateContent or /v1/models/ID:generateContent |

The version picker changes client configuration. A disabled Gemini version still fails on the server. Request validation, supported features and default versions are governed by the running [server](server.md).

## Add a model

1. Open **Models** and select **Add model**. Give the model a synthetic ID, provider, context size and output limit. Enable streaming, tools, thinking and modalities as appropriate for this adapter. Add comma-separated aliases if required.
2. Optionally enter price metadata in integer micro-units per million tokens. This describes the catalog entry. Account charging has its own explicit rate table.
3. Open **Identity preview**. Choose a test grant, enter a short synthetic message and select **Preview as key**. Inspect visible model IDs and the candidate rule. A key pinned to an earlier catalog continues to use that pinned revision.
4. Select **Review changes** and check added, changed and removed identities. **Activate catalog** conditionally swaps the whole document. A dry run alone has no effect on active clients.
5. Send a real request using the model ID. In the startup preview, Hello on a text-capable model should select the greeting rule. Inspect the new entry in **Requests**.

Use **Duplicate** to copy a definition without aliases. Disable a model to mark it retired. Retired entries are hidden from default discovery and unavailable for generation. Removing an entry from the draft takes effect at activation. The search and provider filters only affect the displayed list.

**Import JSON** accepts a complete `antigem.catalog/v1` file. Import is a full replacement draft. An invalid file, duplicate, alias conflict or negative price leaves the active revision unchanged. Review removals carefully. To restore a previous active catalog, use **Rollback** and confirm the operation. A restore increments the revision. A stream that has already been accepted keeps its original plan.

## Resolve two editors

The studio remembers unsaved model edits while navigating within the same unlocked session. A tab or process restart loses its local draft. A stale revision opens a comparison of the changed identities.

- **Use server copy** discards the local changes.
- **Keep my changed models** retains unrelated server updates and reapplies this tab's changed identities. Where both edits involve the same model, this tab wins, including deletions. Inspect and review the result again before activation.

The editor validates and activates against the revision displayed on screen. An intervening publish forces another review. Two editors cannot unconditionally overwrite each other.

## Control identities and virtual charges

**Test keys** lists active grants by ID and label. Create a new key with a limited lifetime, optional provider, enabled operations and an optional model allowlist. A restricted empty list hides every model. **Pin catalog revision** preserves the active catalog for later requests from that grant. Provider scope, operation scope, lifecycle and the canonical model allowlist must all permit an operation.

A generated credential appears once for up to a minute. Save it in your isolated test client. Selecting another key or tab hides the value. Existing credentials cannot be revealed again. Rotating a key uses its old ID as a precondition. Review the effect on active streams and sessions before confirming. The new grant carries the old wallet forward without its cached prefixes. An invalid replacement leaves the old key valid. Use the [issuer flow](oauth.md) for OAuth grants.

Open **Quota & pricing** on the selected key. Choose a window, request and token limits, simultaneous streams and a credit cap. Choose fixed or wire estimates, failure and cancellation charges, a refill schedule and prefix caching. Add explicit per-model rates. An added rate row starts at one synthetic credit per unit. Review and apply the complete policy. A missing model price blocks a metered request. A blank cap means unlimited. A zero cap denies further consumption.

Both a linked shared wallet and the individual account must admit a request. Editing a policy preserves recent counters and consumed balance, rejects outstanding reservations and invalidates that wallet's prefixes. A stale policy offers a comparison before retrying. **Reset wallet** clears the selected account's own history after confirmation. Its group and other accounts retain their history.

Under **Failures**, set the number of occurrences and retry delay. This creates a highest-priority [campaign rule](faults.md) matching the grant's label. All grants sharing that label are affected. Quota checks precede the injected error. An eligible provider failure precedes the ordinary reply. Applying or removing a fault restarts campaign counters.

## Management API

Use the owner credential on the control listener.

| Endpoint | Body |
| --- | --- |
| POST /control/v1/profiles/preview | expected catalog revision, key_id, provider, model, prompt up to 4 KiB and an optional candidate catalog |
| POST /control/v1/keys/rotate | id and options, where options follows the ordinary key creation contract |
| POST /control/v1/ledger | action update, expected ledger revision, account and complete policy |
| POST /control/v1/catalog/preview | expected catalog revision and replacement catalog |
| POST /control/v1/catalog/activate | Same reviewed document and revision |
| POST /control/v1/catalog/rollback | expected current revision |

The preview returns a count and up to 100 provider-shaped discovery entries, plus a normalized one-message rule evaluation. It does not publish, consume a sequence, commit a tool, run an account campaign or reserve credits. Treat a successful preview as a rule check. The [independent HTTP test](../checks/profiles.py) covers actual key restrictions, the pinned view and a live stream during replacement and restore. The [browser flow](../studio/profiles.mjs) covers draft review, two editors, invalid pricing and an exhausted account.
