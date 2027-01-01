# Run your first backend

[Build from source](quick_start.md#build-from-source) · [API Studio](api-studio.md) · [Project files](service-files.md) · [Assistant walkthrough](#use-an-assistant) · [AI chat demo](quick_start.md#send-your-first-message)

## Choose a project

Start `antigem-mock ui --services`, open the printed Studio address and choose **API Studio → Starters**. Each card lists the source size and required features. Choose **Check example** to compare a sample response with a saved expectation. Nothing starts listening or changes your saved design when you select a card.

| Project and source | What to try | Expected result |
| --- | --- | --- |
| [Form inventory](../examples/starters/inventory.json) | Parse a form, then use the collection to create and retrieve p5 | Stock 7 and price 275 |
| [Authenticated shop](../examples/starters/shop.json) | Use the local buyer ada to log in, save a product and check out | Two products cost 1,120 cents after the discount |
| [Chat replies](../examples/starters/chat.json) | POST a message to the chat route | A pickup reply from the counter |
| [Media processing](../examples/starters/media.json) | Inspect the synthetic chart and send a preview job | 192 PNG pixels, then queued and ready fixture responses |
| [SaaS permissions](../examples/starters/saas.json) | Request team settings as ava in north, then try south | HTTP 200 then 403. Viewer mia cannot use the admin route. |
| [Simulated ledger](../examples/starters/ledger.json) | Compare two 450-cent entries, then change one amount | A balanced check, then 422. No transfer occurs. |
| [Device telemetry](../examples/starters/telemetry.json) | Submit a temperature and optionally enable the separate [MQTT station](service-mqtt.md) | HTTP 202 for 21 degrees. The broker starts only on request. |

The chat project supplies a JSON route. For provider-compatible requests, start the ordinary `antigem-mock ui` demo. It keeps the model, test key and first message ready for you. Use [TCP or UDP devices](service-peers.md) for a packet-level example.

## Walk through Studio

1. Select **Form inventory → Check example**. Look for **Example matched · HTTP 200**. The preview checks form parsing. It does not write a product.
2. Choose **Use as draft**. Until activation, **Undo** returns to the prior draft. **Leave guide** keeps the current selection and folder name in this Studio session. Reopen **Starters** and rerun the preview to continue.
3. Choose **Review changes**. Check the endpoints and any changed services before **Activate**. Stop the current service explicitly before switching project IDs. A stale revision requires a new preview.
4. Return to **Starters** and choose **Run starter collection**. It runs on a private copy. A case with a login uses a temporary synthetic binding. Review the steps and verdict.
5. Choose **Open reference → Generate reference → Use reference**. Inspect the [generated routes](service-reference.md). You can use [API Client](api-client.md) for your own requests.

For files, start with an existing private directory using `antigem-mock ui --services --service-root projects`. Open the owner credential file identified in the terminal. Choose a new folder after checking the example, then **Create starter folder**. The simulator writes the service, request, expected result and collection together. To reopen, choose the matching starter and **Resume saved folder**. The application validates it again. An existing folder cannot be overwritten by creating another starter.

![Inventory walkthrough in API Studio with its seven project cards and expected-result check](images/starter-projects.png)

## Save a row and restart

Use an empty, private working directory and the full build on Linux. With a saved slot, use the same named startup option on every launch. An ad hoc activation and a named startup use different database identities.

```sh
umask 077
export ANTIGEM_NO_UPDATE=1
mkdir projects
antigem-mock services projects exec '{"action":"project_create","slot":"stock","starter":"inventory"}'
antigem-mock services projects validate stock
antigem-mock serve --services --service-root projects --service-project stock --ready first.json
```

From another terminal in the same directory, save one product. The CLI sends JSON. The bundled collection and [independent restart check](../checks/service_starters.py) also exercise the URL-encoded form path.

```sh
antigem-mock api first.json POST /services/v1/shop/api/products '{"id":"p5","name":"Paper journal","sku":"J-5","stock":7,"price":275}'
```

Stop the server with Ctrl+C. Restart without recreating the project. Supply a fresh ready file.

```sh
antigem-mock serve --services --service-root projects --service-project stock --ready second.json
```

In the second terminal, verify the saved row. Clone only the portable project to a fresh folder for a separate exercise.

```sh
antigem-mock api second.json GET /services/v1/shop/api/products/p5
antigem-mock services projects exec '{"action":"project_clone","slot":"stock","expected":1,"to":"stock-copy"}'
antigem-mock services projects validate stock-copy
```

The row stays in the original private SQLite store. The copy contains definitions, seeds and tests. Keep the same home directory, service root, project ID and slot to recover the original rows. On Linux, the database lives under `~/.antigem_mock`. Store ready files, credentials and private backups separately from any shared project directory.

## Use an assistant

A trusted launcher keeps the ready file and grants a named session through **Assistants**. Use the [operation catalog](service-inventory.md) for fields, roles, request IDs and approval steps. Give the assistant only the restricted MCP stream.

1. A **designer** calls `service_templates` with `{"name":"starters"}`. Use an available ID and read its full definition with `{"name":"starter_inventory"}`.
2. Call `service_project_create` with `{"slot":"stock","starter":"inventory"}`, then `service_project_open` and `service_project_validate`. Check the revision and cases. Use the opened project in `service_preview`, then request activation of that exact review.
3. A **runner** can use the collection from the guide. Call `service_client_collection_validate` with the collection and environment `local`. For a collection with a binding, use `service_client_collection_bind` for its alias, service and synthetic subject at the active revision. Keep the handle private.
4. Call `service_client_collection_run` with a batch containing the collection, environment, expected revision and any handle. Poll `service_client_collection_status` and verify `passed`. Unbind a temporary handle. Return to the designer for reference preparation and review. Revoke both grants.

The [independent MCP walkthrough](../checks/mcp-client/starters.mjs) opens all seven projects and checks the authenticated buyer flow. It requires no live AI model.

## Optional examples and limits

| Example | Requirements and limits | How to try it |
| --- | --- | --- |
| [Checkout graph](../examples/service-flow.json) | Server build and SQLite, seeded catalog and synthetic checkout | Choose **Shop with flows** and follow the [visual debugger](service-flows.md). Inspect the price before committing. |
| [Discount hook](../examples/discount-script.json) | Linux x86-64 scripting build, procfs, seccomp, worker limits and a separate host decision | Use the same graph and the [fixture-only script walkthrough](service-scripts.md#try-an-extra-discount). The result is 840 cents. |
| [Thumbnail action](../examples/thumbnail-fixture.json) | A fixture adapter for the media project. No program or network target. | Copy the file privately, inspect it and select it with `--service-actions`. Follow [action setup](service-actions.md). The example returns 240 × 160 and records effect `none`. |

The source checkout contains these examples. The executable also provides `antigem-mock example service-flow.json`, `antigem-mock example discount-script.json` and `antigem-mock example thumbnail-fixture.json`. Export into a new file when you want to keep an editable copy. Project cloning never carries live worker authority.

- All seven guides use synthetic data authored for this repository. Each source is below 32 KiB. The chart uses the built-in synthetic image generator. The [restart test](../checks/service_starters.py) compares saved definitions and exact clone bytes. The [browser walkthrough](../studio/starters.mjs) checks keyboard access and a 320-pixel viewport.
- The server feature supports six starters. Telemetry requires realtime. Studio requires the embedded frontend. The minimal CLI has no service listener. Portable projects allow 96 objects, 512 KiB of compact object data and a batch of 64 edits. See [database limits](service-data.md) and [worker budgets](service-scripts.md).
- If the browser cannot open a saved project, verify the service root and selected folder. If a save was interrupted, use [project recovery](service-files.md). Never delete a locked database to clear a busy error. Stop the other writer first and restore a private backup into a copy.
- To return to the original experience, leave the guide and undo a draft, or stop the service and run `antigem-mock ui` for chat. This leaves saved project files intact. Keep local server dependencies and the embedded Studio build available for offline use.
