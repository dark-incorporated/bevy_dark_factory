# Fleet: parallel workers in herdr

One manager and several workers work a cluster of related issues at once. The manager is one omp session on mac_air. A worker is an omp agent on the model `MODEL` in `deploy.py` (`anthropic/claude-sonnet-5-5`) unless its entry names another, one per lane (one to four related issues), opened in a herdr tab and shown in the Herdr app so the owner can watch it. The manager briefs the workers, reviews and merges their branches, pushes through the gate, publishes, and closes the issues. Workers never touch main and never comment on issues.

**Nothing is launched except through `/fleet-deploy`** (`tools/loop/fleet/deploy.py`; the command's text is `.omp/commands/fleet-deploy.md` in the workbench). Every worker, every code-writing task, every review and every heavy job is an entry of one lanes file, and `deploy.py up` places it on the host that has a free slot. `launch.sh` exits 2 unless `FLEET_DEPLOY=1`, which only `deploy.py` sets.

## Commands

```sh
python3 tools/loop/fleet/deploy.py hosts [<lanes.json>]              # cores, RAM, free disk, busy workers, free slots, Herdr probe
python3 tools/loop/fleet/deploy.py up <lanes.json> [--dry-run]        # place and launch every ready entry
python3 tools/loop/fleet/deploy.py mark <lanes.json> <name> finished|merged|stopped
python3 tools/loop/fleet/deploy.py reap <lanes.json>                  # remove finished entries' worktrees, branches, target dirs, files and Herdr presence
tools/loop/fleet/status.sh            # FLEET_MACHINES="big bmb big_mac" by default
tools/loop/fleet/watch.sh             # blocks for the next FLEET-ISSUE / FLEET-RESULT / STALL / DEAD line of /tmp/fleet-mgr/roster.txt
```

`watch.sh` prints `DEAD <host> <cluster>` and exits 0 when a worker with no `FLEET-RESULT` has had `agent_not_found` from `herdr agent get` for three polls: the herdr session restarted, the agent is gone, and whatever it never committed is still in its worktree. An answer that is not JSON at all (ssh or herdr unreachable, a timeout) says nothing about the agent, moves no counter and prints nothing, so a network outage never marks a lane dead. `STALL`, for a live agent whose revision has not moved for six polls, is unchanged.

**The lanes file** is JSON: `{"integ": {"<owner/repo>": "<ref>"}, "slots": {"<host>": <count>}, "entries": [...]}`. An entry has a `name` (lower-case letters only; the herdr agent is `w<name>`), a `kind`, the `repo` it works in, its `issues`, the entries it `needs` (it waits until each is `merged` or `reaped`; a task or a job it needs is `finished`), a `base` ref (`integ[repo]`, else `origin/main`), an `extra` file appended to its brief, a `light` flag, an optional `where` host it must run on, an optional `model` (a non-empty string such as `ollama-cloud/deepseek-v4.1-flash:1017`: the worker model of that entry alone, handed to `launch.sh` as `FLEET_MODEL`; absent or null means `MODEL` in `deploy.py`, Sonnet 5.5), and its `state` (`queued`, `launched`, `finished`, `merged`, `stopped`, `reaped`) with the `host` and time it was launched. `deploy.py` refuses a file with a duplicate name, a `needs` naming no entry, an unknown state, a `model` that is not a non-empty string, a `slots` or `where` naming no fleet host, or a slot count that is not a whole number from 1 to 8, naming the entry or the key (exit 2, before a host is probed or anything is launched).

`slots` and `where` are the director's two levers over placement (owner, 2026-12-01). `slots` replaces the cap of each host it names, for that run, in every verb that reads the file (`up`, `mark`, `reap`) and in `hosts <lanes.json>`, whose table prints the effective `max`; a host it does not name keeps its cap from `HOSTS`, and the disk rule still caps it. `where` pins one entry — a `job` as much as a lane or a task — to one host: it waits there while that host is full even when another host is empty, `up` prints `waiting for <host>: <names>` beside its `queued:` line, and `up --dry-run` shows the pinned host in its plan. An entry with no `where` is placed as before, and a `needs` list gates a pinned entry exactly as it gates any other. Both are optional: a file with neither places exactly as before.

**Three kinds of entry.**

- `lane`: issues of one repository, rendered by `brief.py` into `brief.md` (the editor) or `brief-family.md` (any other repository), worked on branch `fleet/<name>`.
- `task`: one prompt file (`prompt`), rendered into `brief-task.md`, for what is not an issue: a contract move, a merge fix, a hook edit, a review or a verification. A `light` task is read-only (no cargo, no commit), takes no slot, and goes to the host with the fewest live agents; its brief is `/tmp/fleet/light-<name>.md` so no slot scan counts it.
- `job`: a shell command (`cmd`), run in a detached worktree of `base` with its own target dir, under `hc` on the host: a pre-gate build, a measurement. It has no agent; its marker `/tmp/fleet/brief-<name>.md` counts it as a slot until its `FLEET-RESULT <name> FINISHED rc=<n>` line is written. On big it runs under `flock -s /tmp/fleet/big-heavy.lock gpu-tenant capped --mem 12G`.

`brief.py` renders the brief from a template and a cluster of issues (`N` in `--repo`, or `owner/repo#N`) or one `--task` file, and refuses (exit 1, nothing written) when `gh` fails, a template is missing or a placeholder survives. `launch.sh` makes a worktree `$HOME/worktrees/<repo>-fleet-<name>` on branch `fleet/<name>` on the host (cloning the repository to `$HOME/dark-incorporated/<repo>` first when the host lacks it), copies the brief to `/tmp/fleet/brief-<name>.md`, adds a tab `w<name>` to the herdr workspace `fleet` (created if missing), starts omp there and prompts it to follow the brief. It never reuses or removes an existing worktree. A worker reports in `/tmp/fleet/result-<name>.md`: one `FLEET-ISSUE <n> DONE|PARTIAL|BLOCKED <sha>` line as each issue is pushed, and last `FLEET-RESULT <name> FINISHED <sha>`; `status.sh` prints those. `watch.sh` reads `/tmp/fleet-mgr/roster.txt` (`<host> <name>` per line, which `deploy.py up` appends), blocks until a line not yet in `/tmp/fleet-mgr/seen.txt` appears and prints it, or prints `STALL <host> <name>` when a worker without a result has had an unchanged pane revision for 3 minutes (`herdr agent wait` and `agent_status` read idle while omp is mid-turn, so neither can supervise). A clone that fetches only `main` needs `git fetch origin "+refs/heads/fleet/*:refs/remotes/origin/fleet/*"` before it sees a fleet branch; `launch.sh` does that itself.

## Slots

Slots per host, from `HOSTS` in `deploy.py` (owner, 2026-12-01: maximize parallelism, compute must not be the constraint; this replaces the one-worker-per-machine rule of 2026-11-09): big 3, bmb 2, big_mac 2. mac_air carries none: it runs the director, the integration worktree, the gate and the release runner, and its `hc` core cannot register terminals.

A host's free slots are `min(max - busy, (free disk GB - 30) // 50)`. A lanes file's `slots` map replaces `max` for the hosts it names (a whole number from 1 to 8; anything else stops the verb, exit 2), so a host with room can be given a lane without editing `deploy.py`. A worker is busy while its brief has no `FLEET-RESULT` line, a Night Shift lane's target dir measured 15 to 49 GB (hence 50), and 30 GB stays free for the host. A host whose Herdr probe fails has no slots. `launch.sh` re-counts on the host and exits 1 with `host full: <n> of <slots> slots (<names>)` when the host is at its slots. A worker stopped by hand gets `FLEET-RESULT <name> STOPPED <head sha>` appended by the manager, then `deploy.py mark <name> stopped`.

## Watching

The Herdr app lists `hc` terminals (herdr-core), not the herdr-CLI sessions the workers run in, so `launch.sh` starts an `hc` terminal `w<name>` on the worker's own host (`hc run --on <host> ... herdr --session loops agent attach w<name> --takeover`), and `deploy.py hosts` probes that each host's core can register one. A host whose own `hc` core has its registry writer stopped (`cannot save terminals: registry writer stopped`; bmb's core, up for 27 days, answered so even to `hc ls` on 2026-12-01) cannot show its workers, so it gets no slots; there is no local fallback. `hc machine update <host>` copies the current hc there and restarts its core while its terminals keep running, which is what repaired bmb. `reap` closes the worker's herdr tab and removes its viewer terminal.

`/fleet-view`'s Ghostty window attaches to the same agents with `--takeover`, and herdr gives an agent one attach, so the owner uses either the Herdr app or that window.

From the herdr CLI: run `herdr`, choose the machine `big`, `bmb` or `big_mac`, then the workspace `fleet`: one tab per worker. From a script, `herdr --machine <host> agent read w<name> --source recent-unwrapped --lines 120`, and `agent wait w<name>` to block until it settles.

## Merge and gate

Workers push only `fleet/*` branches. `tools/loop/hooks/pre-push` gates `refs/heads/main` alone, so branch pushes are free. The manager merges branches into `fleet/<series>integ` in a worktree on mac_air, in dependency order, reviewing each branch's diff first (no edited tests but new files and `mod` lines in `all.rs`; nothing under the protected paths), then pushes `HEAD:main` from a gate worktree on mac_air with `CARGO_TARGET_DIR=$HOME/.cargo-target-gate`, the gate's own target dir. Every worker has its own target dir (`~/.cargo-target-fleet/<name>`): worktrees that shared one target dir overwrote each other's test binaries, and the only cure, touching every source file, forced a full rebuild per gate (about 10 minutes and 10-12 GB, the step systemd-oomd kept killing). Nothing touches sources to force a rebuild any more. Worktrees live in `$HOME/worktrees`, never in `/tmp`: big's `/tmp` is a 16 GB tmpfs that lives in swap. The manager asks a worker for its one `predone.sh` run after the review (see `brief.md` rule 6), merges, and runs one gate per round of two or three lanes; a version-bump commit needs no test run (`tools/loop/hooks/pre-push`). `deploy.py reap` removes a merged lane's worktree, local branch and target dir.

## Hosts

- big: reachable by saved herdr profile; its login shell is fish, which is why `launch.sh` and `deploy.py` pipe a script into `bash -s`.
- bmb: needs `OLLAMA_API_KEY` in `~/.omp/agent/.env` (mode 600), or `omp models` there lists no DeepSeek. bmb's omp is on zsh's PATH, not bash's, so the pane is started with `exec zsh -l`.
- big_mac: carries workers again. The 2026-11 measurement that it had no internet no longer holds: five Night Shift lanes ran there on 2026-11-30. Its disk is the limit.
- mac_air: directs; no workers.
