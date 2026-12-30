# Optional local inference companion

[Isolation profiles](safety.md) · [Reviewable request](../examples/inference.json) · [Offline packs](packs.md) · [Fake-peer verification](../checks/inference.py)

The simulator never invokes `antigem-infer`. The separate program can make one explicit request to an operator-approved local Chat endpoint. It cannot act as a proxy, execute a tool or turn a test miss into inference. Nothing starts the companion automatically. A local model can retain input, use significant resources or have its own external connections. Isolate the peer too. Do not use live inference without separate authorization.

## Prepare and inspect

The default workspace member is the simulator. For the optional program, prepare the locked cache then build explicitly.

```sh
cargo build --locked --offline --release -p antigem-infer --features bridge
target/release/antigem-infer preview examples/inference.json
```

Preview has no network step. It shows the exact outgoing messages, model, token cap, timeout, disclosure, destination and review digest. The sample port is illustrative. Use the numeric port of the authorized isolated peer and its exact local model ID. Never insert a credential. The only route is HTTP POST `/v1/chat/completions` at 127.0.0.1 with port 1024–65535. No hostname, DNS, model discovery, proxy, environment credential, custom headers, redirect, TLS downgrade or fallback path is supported.

Read the disclosure and confirm the peer and input independently. A digest identifies the payload and configuration. It does not authenticate the local service or replace a review. If either changes, repeat preview before proceeding.

## Generate a candidate

Only after approval, use a private scratch directory with restricted permissions and a new candidate file. Run the companion with an empty environment. Supply the exact reviewed address and digest separately. The following is a command template, with deliberately invalid placeholders.

```sh
umask 077
set -C
env -i target/release/antigem-infer generate examples/inference.json \
  --allow REVIEWED_ADDRESS --reviewed REQUEST_DIGEST > candidate.json
```

An inherited environment, wrong destination, modified input or missing approval fails before connecting. Generated runs are labeled nondeterministic. If record_identity is true the invocation also requires `--record-identity`. With consent the review records the model name and a configuration fingerprint. Otherwise it omits both. The raw URL, headers and complete peer response never go into a frozen pack. Do not commit unreviewed candidate files.

One request uses one connection, no redirects and no retries. Choose timeout_ms from 50 to 5,000 and max_tokens from 1 to 512. The companion bounds both the input and candidate text at 4,096 bytes and the response body at 32 KiB. It checks the reported completion-token count if present. A peer that omits usage cannot prove its token count. Ctrl+C cancels the local wait and closes the connection. A disconnect does not establish whether the independent peer stopped computing. Reconcile uncertain work before another request.

| Mode | Validation and freezing |
| --- | --- |
| draft | Accept a plain-text assistant reply as the proposed fixture response. |
| user | Require a question ending in ?. The generated question becomes the next synthetic user input and a fixed acknowledgment completes the offline pair. |
| action | Require exactly tool and arguments in a JSON text proposal. Only read_note with id 12 or 13 is permitted. Validate the proposal against the [fixture inventory](../examples/toolbox.json) and its typed schema. Store it as inert text. Never grant, invoke or return a tool result. |

Treat candidate text as untrusted, including text that looks like instructions. Check that the intended audience, rights, content and synthetic-data boundary are appropriate. Sensitive markers cause the whole reply to be withheld. The filter is incomplete by nature. Inspect all surviving content manually. Refusals, policy changes, tool envelopes and unsupported responses fail closed. An error exits 2 with a short code. No automatic retry or unredacted fallback is available.

## Freeze and replay

Inspect untrusted_text in the candidate. Approving a generated result is separate from authorizing the original request. To promote the exact reviewed candidate to a portable pack, use its result digest in place of RESULT_DIGEST.

```sh
target/release/antigem-infer freeze examples/inference.json candidate.json \
  --reviewed RESULT_DIGEST --out reviewed.pack.json
target/release/antigem-mock pack run reviewed.pack.json
```

The new file must not already exist. Freeze revalidates both the proposal and the scenario with the ordinary pack compiler and checks offline replay. The simulated playback profile is demo-a. No network permission is embedded in the pack. Stop or remove the separate executable and retain only the reviewed pack for deterministic tests. The Linux suite uses a synthetic peer only. No model runtime or weights are needed to reproduce those checks.
