# AntiGem API Mock · Linux review archives

Use an ordinary account on the Linux architecture named in PACKAGE.json with a compatible glibc and libgcc runtime. Check the version and profile in PACKAGE.json. These unsigned archives contain synthetic examples. Studio includes SQLite and can check for updates. Set the following variable before using a review copy to keep maintenance offline.

```sh
export ANTIGEM_NO_UPDATE=1
```

Keep archives in separate folders. The full profile includes the HTTP server, Studio, protocol adapters, MCP, development and extension tools. Scripts and command fixtures need a supported Linux x86-64 host and separate approval. The optional real workspace worker is absent. Read the bundled docs/portable-review.md for target limits and recovery.

## Verify and unpack

Compare the archive SHA-256 with an independently obtained review record before opening it. A checksum next to an archive detects corruption but cannot authenticate its publisher. Check the target and inspect the file list. Extract into an empty private directory, with no root access, using tar without owner or special permission restoration. Run the commands below from that directory. Keep each build in a separate directory.

```sh
umask 077
sha256sum -c SHA256SUMS
bin/antigem-mock --help
bin/antigem-mock validate fixtures/turn.json
bin/antigem-mock replay fixtures/turn.json > actual.jsonl
cmp actual.jsonl fixtures/expected.jsonl
bin/antigem-mock pack run examples/conversation.pack.json
```

The replay output must match byte for byte. The reviewed pack runs three synthetic turns. Help lists some optional commands. Use PACKAGE.json to check the enabled features. Minimal supports JSON replay without a listener or YAML parser. Both programs include the handbook and examples. Use `bin/antigem-mock docs quick_start` or `bin/antigem-mock example` to read them. Optional protocol capabilities still require their own configuration.

## Start Studio

Run `bin/antigem-mock ui --services` to open API Studio and the network examples. Run `bin/antigem-mock ui` for the chat demo. On a shared machine add `--require-key`. For persistent projects, read the included docs/database-studio.md and docs/service-git.md before importing data.

For an isolated preview with an explicit private credentials file and session storage, use the command below.

```sh
work=$(mktemp -d)
bin/antigem-mock serve --scenario examples/preview.yaml --credentials "$work/access.json" --state "$work/sessions.db"
```

Wait for one JSON line with ready set to true. Use the numeric loopback control URL in your browser and select the private credentials file. Give an isolated test client only the generated test key and the data URL plus the correct provider prefix. For Chat use /openai/v1 with model demo-a and the message Hello. Expect a local greeting and seven synthetic usage units. Both listeners support GET /health with the same instance ID. CI should bound the readiness wait, reject process exit, verify both identities and never print keys.

Ports are ephemeral by default. Set --port and --control-port to distinct available local ports if necessary. A bind error requires freeing the selected port or returning to ephemeral selection. Keep both listeners private. Never use a real provider key or configure an upstream fallback. Disable client plugins and real tools.

Ctrl+C, SIGTERM or an authenticated owner POST to /control/v1/shutdown with an empty JSON object stops the service. Wait for exit and check that the credential file disappeared. On a forced stop confirm process exit, isolate stale files and restart with a fresh handoff. Store state outside the application tree. Paths must be owned by the operator with a 0700 directory and regular single-link 0600 files.

## Upgrade and rollback

1. Stop the old service. Preserve the old installation, configuration, project document, reviewed recordings and database with any journal in a private backup. Record checksums. Do not migrate a live database, reuse credentials or open a newer schema in an old reader.
2. Create a separate working copy. Validate the configuration with the new binary. For virtual workspaces run the supplied project and steps with the project run command and --diff. Check the resulting patch before carrying forward user content. Never execute an imported tool proposal.
3. For an older recording use the pack review command on a copy. Inspect all removals and retained synthetic text before pack seal with --reviewed and a new --out path. Check the resulting pack with pack run. Quarantine failed reviews.
4. Start Studio on the copied database. A v1 migration reserves a new .v1-backup sibling before moving to v2. Existing backups stop migration. Treat incomplete backups as suspect. Check integrity and saved runs. Reattach detached state only after reconciling unknown deliveries.
5. Publish the new local path to your test clients only after the checks pass. On failure or interruption stop the new process, preserve the failing copy privately and restore the old executable with a verified copy of its matching data. Never retry an unknown effect automatically.

To uninstall, stop the process and remove its unpacked directory. Credentials, downloads, snapshots and state can live elsewhere. Retain validated backups until recovery is confirmed. Remove sensitive artifacts separately according to your retention policy.
