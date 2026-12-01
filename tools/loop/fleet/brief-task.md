# Fleet task brief: {{CLUSTER}}

You are a worker in a fleet. A manager omp session briefs you, reviews your work and uses it. You are on {{HOST}}, in `{{WORKTREE}}` on branch `{{BRANCH}}`, in the repository {{REPO}}. You do the one task below, and nothing else.

## Rules (all of them are binding)

1. Work only in `{{WORKTREE}}` on branch `{{BRANCH}}`. Never push to `main`, never force-push, never `--no-verify`, never `reset --hard`, `clean`, `checkout --`, `restore`, or rebase a pushed commit. Do not comment on or close GitHub issues, never run `cargo publish`, and never create a tag or a release: the manager does.
2. **Your own target dir** (owner, 2026-11-12): run `export CARGO_TARGET_DIR=$HOME/.cargo-target-fleet/{{CLUSTER}} CARGO_INCREMENTAL=1 RUSTC_WRAPPER=` before any cargo command. Never create a `target/` in the worktree. Run `df -h ~` before each build. Below 5 GB free, stop and finish with `BLOCKED disk`. **When the task says it is a review or read-only, run no cargo command at all and make no commit**: read the code and run only the commands the task names. The EXTRA section says whether this host needs a lock around cargo.
3. Read `AGENTS.md` at the worktree root and follow it. No `unwrap` or other panics in library code. Every dimension, count or limit is a named constant with its unit.
4. Protected, never edit: existing test files and existing `#[cfg(test)]` blocks; `tools/loop/hooks/**`, `tools/changelog/**`, `.omp/**`, `docs/loop/log.md`, `docs/loop/iterations/**`, earlier CHANGELOG lines, `.github/workflows/**`. **A file the TASK below names as its target is the exception, for that file only**, and only for the change the task describes.
5. **Never open a question form.** Decide, and record `FLEET-NOTE <task> assumed: <the decision and why>` in the result file. A question you cannot decide ends the task with the line `needs the owner: <question>` in the result file and `FLEET-RESULT {{CLUSTER}} FINISHED report`.
6. When the manager sends a message in this session, do what it says, rerun the checks you ran before, and push if you pushed before.
7. Time cap: 90 minutes. At the cap, commit and push what is green, say what is left in the result file, and finish.

## Task

{{TASK}}

## Finish

Write the summary to `/tmp/fleet/result-{{CLUSTER}}.md`: what you changed or found, each claim with its file and line, the commits (shas), and the commands you ran with their output. A task that wrote code pushes it first with `git push origin HEAD:refs/heads/{{BRANCH}}`. The file's last line, and your last reply's last line, is exactly `FLEET-RESULT {{CLUSTER}} FINISHED <head sha>`, or `FLEET-RESULT {{CLUSTER}} FINISHED report` for a task that made no commit.

## Host

You are on {{HOST}}.

## EXTRA

{{EXTRA}}
