# Chat Completions developer preview

[Local server](server.md) · [Model discovery](catalog.md) · [Rules](rules.md) · [Example scenario](../examples/preview.yaml)

With the [portable executable](quick_start.md), run `antigem-mock ui --ready ready.json` and then `antigem-mock ask ready.json Hello` from another terminal. The following instructions also support a checkout with the developer build.

## Start

Use the [pinned Rust environment](replay.md#run-a-turn) on Linux x86_64. For the inspector prepare Node 24.24.0, pnpm 11.3.0 and the packages in the [frontend lock](../studio/pnpm-lock.yaml). For a fresh checkout with approved dependency access, prepare the caches with `cargo fetch --locked` and `pnpm --dir studio install --frozen-lockfile --ignore-scripts`. With an existing pnpm store add `--offline`. No browser or model install is part of startup.

```sh
pnpm --dir studio start
```

That command compiles the SolidJS/TypeScript inspector, verifies the bundle, embeds the local entry, stylesheet and lazy modules in Rust and starts the local service with the preview rules. For a terminal-only build, run `cargo run --offline --locked --release -- serve --scenario examples/preview.yaml`. Use `--no-stream` to disable streaming independently. An explicit scenario is required to answer requests. Without one, the model API returns a scenario_missing error until the owner activates rules.

Open the printed **control** URL, choose the private credential file from the readiness line or enter its owner key. Only the owner token goes to the local control listener. Nothing is persisted in browser storage. Pause stops refreshing this view. Lock forgets its key and clears its history view. The latest 64 requests remain in server memory. Closing the tab does not stop the server.

In another terminal run `python3 -B examples/client.py` and paste the readiness JSON printed by your own instance. The [caller](../examples/client.py) reads the private file locally and uses only the test identity. Expect `Hello, local client! 🌲`. Keep the credential file in a trusted directory and never paste the file contents into a terminal history, project or hosted service. Stop the service with Ctrl+C.

See the [dashboard guide](dashboard.md) for viewer keys, redacted event subscriptions, inspection controls and shortcuts.

## Troubleshooting a first run

| Symptom | What to check |
| --- | --- |
| No readiness line | Check process exit and stderr. Retry with free ports and a new credential filename in a private directory. Do not reuse a handoff from a stopped process. |
| Health works but the UI is missing | Use the control URL from the Studio build. A default terminal build serves HTTP without the embedded inspector. Minimal has no listener. |
| Cannot connect or see requests | Match the instance ID from both health endpoints with the current handoff. Unlock the control URL with an owner or viewer identity. Use the test key on the data URL and resume the request display. |
| Missing scenario or unexpected reply | Start with the [preview rules](../examples/preview.yaml) and use exact text `Hello`. The strict [hello rule](../examples/hello.json) has a different greeting and rejects mismatches. |
| A client retries a 429 before you can inspect it | Set its retry count to zero for the first test. Use `Throttle` twice on the same identity to see the scripted rejection followed by success. |
| A database upgrade stops | Preserve the database and its existing backup. Follow [recovery on a copy](sessions.md#optional-recovery-file). |

## Using a client

Use a fresh client configuration with no real credentials, proxies, remote fallbacks, tools, plugins or background connections. Set the API base URL to the printed **data** URL plus `/openai/v1`. Supply the file's `test` value as the bearer API key, never the owner key. For a real agent first isolate its workspace and tools independently. A simulated response does not prevent an application from acting on it.

```python
import openai

def ask(data_url, test_key):
    with openai.OpenAI(base_url=data_url + "/openai/v1", api_key=test_key,
                       max_retries=0, timeout=5) as client:
        with client.chat.completions.create(
            model="demo-a", messages=[{"role":"user","content":"Hello"}],
            stream=True, stream_options={"include_usage":True},
        ) as stream:
            for chunk in stream:
                if chunk.choices:
                    print(chunk.choices[0].delta.content or "", end="")
```

The SDK obtains the same fields as the [independent HTTP client](../checks/chat.py). No upstream requests are needed. Disable automatic retries when counting attempts.

| Last user message | Behavior in preview.yaml |
| --- | --- |
| `Hello` | Two text parts and fixed usage of 3 input and 4 output tokens. |
| `Interrupt` with stream true | A text delta, then an incomplete transfer without a stop or done record. Use a new request to reconnect. |
| `Throttle` | Per-key alternating 429 with a one-second retry hint and 200 with a short reply. |
| `Incomplete` or `Fail` | Length stop or a scripted failure. |
| Other text | The explicitly enabled demo fallback. Use [hello.json](../examples/hello.json) for strict matching instead. |

## Local support matrix

This historical matrix describes M06. See [the current client matrix](clients.md) for the later Python and TypeScript checks. The [ledger](../evidence.md#run-m06) scopes results to specific builds. Tests use private loopback and synthetic IDs.

| Client | Covered | Exclusions |
| --- | --- | --- |
| openai 3.76.1 on CPython 3.14 | List and retrieve, JSON and SSE Chat Completions, usage, transport interruption, reconnect and throttling | One text choice. See the later [tool gate](tool-calls.md) for client functions. No hosted reasoning or billing. |
| anthropic 2.25.0 | Model list, pagination and alias detail | See [Messages](messages.md) for later evidence. |
| google-genai 3.12.0 | Model list, pagination and detail | See [Gemini](gemini.md) for the later version matrix. |
| Independent Python HTTP reader | Chunk boundaries including a split UTF-8 character, stable ID, role, index, text, finish, usage, terminal count, error shapes, cancel and recovery | Application-level framing. No claim about packet segmentation. |
| Chromium headless 156 | Owner login, lock, live updates, pause, filtering, keyboard selection, mobile width, dark mode and same-origin requests | See the [current dashboard](dashboard.md) and [profile editors](profiles.md) for later controls. |

POST `/openai/v1/chat/completions` accepts the [strict request subset](inspection.md). Fixture output is author-controlled. Limits and prices describe the test model, with no real tokenization or charge. Fixed usage is optional. A supplied count is sent on plain replies and as a separate final usage record when requested on streams. Synthetic creation time is zero. One text action makes one content delta. The default [schedule](streaming.md) spaces logical events 20 ms apart subject to client backpressure. The first multibyte character of a record is deliberately split across writes. Clients must decode incrementally.

**Inspector semantics.** Completed indicates the response producer built the plain response or emitted the last stream record. It cannot prove client consumption. Canceled means the body was dropped early. Interrupted is a scripted stream termination. Rejected is a request or rule failure. Keys, raw messages and arguments are excluded from retained records. Rule IDs should be safe synthetic labels. A request rejected before normalization may affect only the service counters.

## Repeat the checks

After preparing dependencies run `bash checks/offline.sh --clean`. This creates fresh Rust build outputs, checks frontend sources and assets and traces the raw client and service tests. It leaves no release binary in the usual target directory. Build `pnpm --dir studio run build` and `cargo build --offline --locked --release --workspace --all-features` for the additional [SDK check](catalog.md#verify-locally) and `CHROMIUM=/path/to/local/headless-shell bash checks/studio.sh`. The [test-only browser launcher](performance.md#reproduce-the-linux-profile) needs a C11 compiler and libseccomp development files. It uses a fresh local profile in an IPv4 loopback-only test environment. Set SHOTS to a private directory if local screenshots are desired. Distribution is outside this review.
