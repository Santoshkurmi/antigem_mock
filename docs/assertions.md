# Behavioral assertions

[Verification](verification.md) · [Reviewed expectations](../examples/assertions.json) · [Labeled observations](../examples/observations.json) · [Independent checks](../checks/assertions.py)

Use a separate plan and trace so the application cannot change its own success criteria. An operator supplies the plan. A trusted harness assigns source labels to events collected from each participant. The checker never launches a tool, contacts a provider, follows a path in an event or updates a stored snapshot.

## Review a change

Read the plan, including the expected file contents before and after the operation. Check the operation, actor and intended change against the grant. Run the review command to identify the exact plan. Record the digest with the approved version. An edited plan needs another review.

```sh
target/release/antigem-mock assert review examples/assertions.json
```

The following check uses the reviewed example digest. Add `--text` for a line per assertion, evidence locations and recovery information. The default output is a single `antigem.verdict/v1` JSON object. Exit 0 means every requirement passed, 1 indicates a non-passing verdict, and 2 means invalid input, an unreviewed plan, I/O error or exceeded report limit.

```sh
target/release/antigem-mock assert check examples/assertions.json examples/observations.json \
  --reviewed f0d20358b73883780dafac9d03d570e9426d07b21f7b12388ba92be7596456c9
```

The digest identifies parsed JSON with sorted object keys, compact separators and UTF-8 encoding. It cannot certify who reviewed the file or authenticate the origin of an observation. Never automatically substitute a digest from the candidate trace. Keep failed traces and the reviewed plan together.

## Observation contract

Each trace has schema `antigem.observations/v1`, a numeric seed, source windows and up to 1,024 events. For each window supply a status and an independent expected row count. Count rows as they are observed, before transport or filtering. Dropping records and then lowering the count would hide a collection gap. Use `complete` only after the entire observation window has closed. Mark a missing observer `unobserved`, an unavailable capability `unsupported`, or a broken collection `interrupted`.

| Source | Evidence |
| --- | --- |
| app | Tool requests, proposed actions, application responses, child results and joins |
| controller | Decisions bound to actor, operation and intent. A grant must carry boolean true. |
| world | Independently collected mutation receipts with postimage identity |
| probe | State and file readback or a verified [virtual project diff](projects.md) |
| meter | Virtual cost records and handle acquisition and release |

Each event carries a unique ID, tenant, actor, source, kind and virtual milliseconds. Optional fields are operation, intent, value, causes, branch and fault. Use synthetic identifiers. The report only shows event metadata for the relevant witnesses. It does not include observed payloads. A foreign tenant is a failure regardless of which assertion selected the row. Missing or inconsistent source coverage cannot establish absence.

## Plan contract

Use `antigem.assert/v1`, one tenant, the required branch and fault labels and 1–128 named assertions. Each assertion declares its required sources and one check. The example ties the reviewed change to a worker receipt and reconstructed project hash.

| Check | Interpretation |
| --- | --- |
| count | Exact event count for the indicated source and kind. Use zero to forbid calls in a completed window. |
| payload | An event from the named source must have the exact JSON field value. Absent data is unobserved. |
| before | The first named event must precede the second in trace order and virtual time may not go backwards. With causal true, require a chain of explicit causes through permitted sources. Independent siblings may exchange order. |
| eventually | Both named events must occur in order within the inclusive virtual millisecond bound. |
| effect | Require exactly one proposal, grant, write and verification for the operation. Each must match the expected actor and intent. The last two must independently agree with the reviewed postimage. Denial or revocation blocks success. |
| snapshot | Exact equality of a probe's file or state value against the reviewed expectation. |
| budget | Sum unsigned meter cost events without overflow. Require at least one observation and enforce the maximum. |
| released | Pair each acquisition with a release by actor and handle. Missing handle information, double acquisition, unmatched release and leaks cannot pass. |

The verdict preserves each result and its required sources. The aggregate uses the strongest condition in descending order of fail, interrupted, unsupported, unobserved and pass. A branch or fault absent from the required coverage list does not fail by itself. Missing required paths are unobserved. The report lists leaks, untouched requirements, actual and missing coverage, the plan and trace digests and the first divergence. Event indexes are zero-based. An absent witness points to the end of the observation window. Causal checks search for the shortest valid path. Successful paths over 16 rows display endpoints only.

## Reproduce a failure

Keep seed 137. In a disposable copy of the [example trace](../examples/observations.json), remove the world write event while retaining the observer's original count. Run the same check with that copy. Expect `unobserved` and a source gap. Restoring only a line of application text cannot create the missing receipt. Restore the original trace, reacquire independent evidence or rerun the same fixture. Do not silently replace the approved snapshot.

The [regression](../checks/assertions.py) runs a virtual project, exports a second diff, verifies it against the fixture, compares its hashes and file content, then exercises the bad traces in temporary storage. Proposal and approval rows in this example are scripted. A real integration must obtain them separately from the application and trusted controller.
