# Working on AntiGem API Mock

## Start or resume

1. Read [progress.md](progress.md), the relevant [phase](ROADMAP.md), [decisions](DECISIONS.md) and [evidence](evidence.md). Inspect the current worktree and Git history. The latest user request defines the scope. A question or plan request alone does not authorize starting implementation.
2. Work in this repository. Keep the simulator independent of the app and agent repositories. Use synthetic, redistributable data. No client credentials, personal paths, captured prompts, private traffic or real project contents in shared records.
3. Establish the phase ID, prerequisite evidence, numbered tasks, required cases, regression selection, exit review and recovery path before editing. [Verification](docs/verification.md) defines the shared checks. Document ambiguities and preserve existing IDs. Follow D04. Use SolidJS, TypeScript and pnpm for all frontend work, including prototypes. Never use React or components, wrappers or runtimes that require it. Check transitive dependencies and shipped assets.
4. Respect permissions for builds, installs, live access, API spend, real effects and distribution. Mock API traffic and tool execution are distinct. Never send a test miss upstream. Follow [isolation requirements](docs/safety.md).

## Commit and push each completed phase

The owner requests one Git commit and push after each complete, tested phase in this repository. Review the staged diff, commit locally, push that commit to the configured origin branch by fast-forward and verify the remote tip before advancing. Never force a push, overwrite another contributor, bypass hooks, publish releases or open remote pull requests. If a push fails, preserve the local commit, diagnose the cause, retry safely and report any remaining blocker. Keep the authorization scoped to this project.

- Every numbered item, required test and exit check must be done. Include the ordinary path, rejection, interruption and relevant regressions. A skipped, failed or blocked required test leaves the phase open and uncommitted. M00 has a design review and data checks. A planning baseline is separate from M00.
- In the same change, check the phase tasks, update [progress](progress.md) and [evidence](evidence.md), link new decisions and leave a dated handoff with planned subject. Include what changed, exact target and checks, limitations, recovery and next action. Report the resulting short commit ID to the owner. Recover it from Git later. Do not make a hash-only commit.
- Review staged and unstaged work and select only that phase's files or hunks. Preserve unrelated work. Exclude generated output, private recordings and secrets. If isolation or a local hook fails, resolve within scope or report the precise blocker and keep the commit pending.
- Use a subject such as `M06: Serve streaming Chat Completions for local SDKs`. Describe work and passing checks in the body. A reopened phase gets a new focused commit after repeat checks. Preserve earlier commits and evidence.

## Handoff and maintenance

For partial progress, leave unfinished parent items open. Record the completed portion, the unverified remainder, affected files, last useful recovery point and next action. Reopen invalidated evidence if behavior regresses. Keep prior handoffs. Update cross-links, coverage counts and denominators when adding a phase or requirement.

Keep proposals separate from accepted decisions. Do not turn examples into compatibility claims. A test plan, a recorded local run, independent SDK evidence and live interoperability are different. Never claim an executable result from inspection. Leave release decisions target-specific.
