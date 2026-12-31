# Database Studio

[First saved shop](service-data.md#first-project) · [API Studio](api-studio.md) · [Storage tests](../checks/service_recovery.py) · [Browser exercise](../studio/database.mjs)

## Inspect a running shop

Create the [shop starter](service-data.md) and launch a Studio build with the same project parent and slot. For example, use `antigem-mock ui --services --service-root projects --service-project shop`. Sign in with the private credential handoff. Select **API Studio → Database → products**.

- **Rows** lists the current tenant's data. Enter `filter[price][lte]=500&sort=price&aggregate=sum:price` and select **Apply query**. Three starter products should yield two matches and a total of 1,000 cents. Open a record by ID to inspect its nested JSON. Review a change before confirming it. A stale ETag prevents overwriting a newer row.
- **Schema** lets you add a collection, field, relationship or index. Choose integer, name the field stock_value, select multiply, and enter price,stock. Select **Index**, then **Add field to draft** and **Review migration**. Check the number of affected rows and datasets. A migration applies to every retained tenant, run and snapshot of this service.
- **Import** accepts a JSON array of synthetic objects and a mapping from incoming keys to field names. For example, map label to name using `{"label":"name"}`. A transaction batch can combine different write operations. Both paths offer a preview. A batch runs as one transaction.
- **Recovery** can take or compare a snapshot, fork a run, retain a private backup, restore a separate copy, prune history, reset to the seed or purge a run. A purge leaves an empty live run. It retains other runs and independent snapshots.
- **Jobs** holds durable synthetic work. Queue a job, then mark it running, completed or cancelled. A pending job remains pending through restart. A job interrupted while running moves to reconcile. Inspect the outcome before marking it complete or cancelled. These records never execute a host command. Use the separate [Scheduler](service-jobs.md) for automatic timing, dependencies and reviewed local callbacks.

For a read-only database session, add `--service-storage readonly`. This requires an existing compatible store. Opening a missing or corrupt file cannot create a replacement. Data writes, migrations, backup creation and destructive actions fail closed. Read-only applies to application records. The host separately controls operator permissions and portable project files.

## Table design

| Option | Behavior |
| --- | --- |
| version | The database definition starts at 1. A migration advances it by one. |
| indexes | Up to eight declared string, integer or boolean columns per collection. Equality queries can use the stored value-to-ID sets. Row ownership and all other predicates are still checked. |
| computed | Up to eight calculated columns declared in the row schema. Use identifier for the record ID, sum or multiply for checked integer arithmetic, join for strings or count for one array. Refer only to ordinary input fields. The server recomputes values and refuses supplied computed values. |
| foreign and cascade | Foreign keys restrict deletion by default. Add the local field name to cascade to remove authorized dependent rows in the same transaction. Deletion is bounded. Unapproved cascading writes fail the entire request. |
| retention | Number of recent committed event groups to keep, 0–256. The default is 256. This does not enable external notifications. |
| jobs | Up to 128 named jobs per run. The due time is a simulated application deadline. An owner initiates transitions. |
| linked assets | Up to 32 private files totaling 256 KiB per run. Use a unique name, existing table and row, supported MIME, standard base64 and SHA-256. Studio limits individual selections to 48 KiB to fit the JSON string budget. The owner checks the content and digest. Deleting a row removes its linked data. |

A temporary [upload handle](service-uploads.md) is a different object from a saved record attachment. Linking data to a record requires a separate reviewed operation. The service verifies bytes and links before publishing, reopening or restoring. Asset and database paths never come from a client filename.

## Send the same operations through MCP

Use the [named operator](api-studio.md#let-an-assistant-design-the-service). Read data status to obtain the current dataset version. A service revision, a data version and a row ETag refer to different objects. For the CLI, use `antigem-mock api READY_FILE POST /control/v1/services -` with the same action names without the service_ prefix.

1. Send service_data_maintain with the current service revision as expected. Include service, tenant, run, version and task in request. The first call is a preview. It returns a review digest and before and after counts. Add reviewed equal to that digest and repeat the same request to apply. A changed version or mismatched review fails.
2. Use service_data_export under the export scope for a seed. Provide task op seed and a selected map of collection names to ID lists. An empty ID list explicitly selects all eligible rows in that named collection. Studio uses checked rows. Preview the digest and excluded categories. The second approved call returns `antigem.seed/v1`. The seed excludes hidden columns, private assets, owned records, grants, jobs, receipts and history. Review all visible fields manually before sharing. Apply the seeds member to a reviewed new database definition.
3. Use service_data_migrate under the state scope with expected and request containing service, the complete next database definition and edits. Supported edits are rename_table, rename, add, drop and drop_table. Review the structural changes, counts, removed fields and affected assets. Repeat with reviewed to commit. Never reuse an approval across a changed dataset. The raw API also supports immutable schema backups before migration.

For a private backup the CLI body might look like this. Substitute the versions read from your own test run.

```json
{
  "action":"data_maintain","expected":1,
  "request":{"service":"shop","tenant":"default","run":"main","version":"1-0",
    "task":{"op":"backup","name":"before-edit"}}
}
```

Other task values include restore with name and a fresh target, compare with snapshot, job with id, kind and delay_ms, transition with id and state, attach with name, table, row, mime, sha256 and base64, detach with name, import with collection, rows and mapping, retain with events and finished_jobs, and purge. A compare reads a snapshot and reports differences without an apply step. The [recovery client](../checks/service_recovery.py) gives complete examples.

## Backups, moves and schema recovery

A private backup covers one selected tenant run. It contains original row IDs and values, receipts, events, jobs, indexes and linked bytes. The server syncs a new private file and publishes it exclusively. Names are scoped to project ID, service and tenant. Do not use the same private namespace for unrelated projects. Never put raw restoration files in Git. Keep the name and reviewed digest in private records. The current local limit is 64 completed private backups per home.

A clean clone or moved folder selects an independent database. To move saved synthetic state, keep the same project ID, service ID and database definition, take a private backup, and restore into a new run from the new parent. The backup must be available under the same private home. A successful transfer does not grant any old client credentials. A retry of an already committed operation can still use the recovered receipt. A fresh write requires the new row ETag. Forking a snapshot deliberately clears retry receipts.

A migration writes all affected datasets and its schema record under a single SQLite transaction. An explicit named project startup can follow the reviewed chain from its original definition to the latest stored version. This does not edit your Git files. Save the updated active definition into your portable source after review. Up to 32 successive migrations per service are supported. Changed schema versions invalidate old response bodies for retries. Inspect migrated receipts before retrying. The first migration updates the private SQLite format from version 1 to 2. Earlier executables cannot open format 2.

Before an upgrade take a separate backup and preserve the earlier portable source. To inspect the old version, open an independent copy of the earlier project and restore its matching backup to an unused run. Never attempt an in-place downgrade. If space is exhausted, stop new writes, recover space, inspect the last committed version, then retry only a known-safe operation. Preserve failed or corrupt backups separately. See the [full-volume test](../checks/service_full_disk.py).
