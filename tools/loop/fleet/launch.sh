#!/bin/bash
# launch.sh <host> <cluster> <base-ref> <brief-file>
# launch.sh --job <host> <name> <base-ref> <cmd-file>
# launch.sh --print-job-command <host> <cluster>
# Opens one omp worker on DeepSeek in herdr, in its own worktree and branch fleet/<cluster>; --job runs a shell command
# instead. <host> is a fleet host (big, bmb, big_mac) that is also an ssh alias; deploy.py places the worker. A host
# carries several workers (owner, 2026-12-01): FLEET_HOST_SLOTS says how many, default 1, and a host at its slots
# exits 1 before creating anything. --print-job-command prints the line a job runs on a host and stops, so the test can
# pin it without a host.
set -euo pipefail
DEPLOY_TOOL=tools/loop/fleet/deploy.py

# **The line a job runs on <host> for <cluster>, as that host's bash receives it: exactly one `bash` in front of the
# script path** (#735). On big that `bash` sits inside `gpu-tenant capped`, which is swap-bound: a heavy command takes
# the shared lock and a RAM cap. A second `bash` outside it made big's line `bash flock -s /tmp/fleet/big-heavy.lock
# gpu-tenant capped ...`, and bash answered 126 by trying to run the flock binary as a script, so no job had ever run on
# big through this path.
job_command() {
  case "$1" in
  big)
    # $VAR, never ${VAR}, in a capped command: systemd-run expands ${...} itself (brief rule 2, which deploy.py writes
    # into every big worker's EXTRA section), so the line is printed with no `${` in it at all.
    printf 'flock -s /tmp/fleet/big-heavy.lock gpu-tenant capped --who ux-%s@big --mem 12G -- bash /tmp/fleet/job-%s.sh\n' "$2" "$2"
    ;;
  *)
    printf 'bash /tmp/fleet/job-%s.sh\n' "$2"
    ;;
  esac
}

# A test's door to the line above: it prints and stops, before the FLEET_DEPLOY guard can refuse and before anything
# touches ssh, scp or hc.
if [ "${1:-}" = --print-job-command ]; then
  [ $# -eq 3 ] || { echo "usage: launch.sh --print-job-command <host> <cluster>" >&2; exit 2; }
  job_command "$2" "$3"
  exit 0
fi
# One path: a worker is launched through /fleet-deploy, which places it on a host with a free slot and records it.
[ "${FLEET_DEPLOY:-}" = 1 ] || {
  echo "launch.sh runs through /fleet-deploy ($DEPLOY_TOOL up); FLEET_DEPLOY is unset" >&2
  exit 2
}
if [ "${1:-}" = --job ]; then
  [ $# -eq 5 ] || { echo "usage: launch.sh --job <host> <name> <base-ref> <cmd-file>" >&2; exit 2; }
  job=1 host=$2 cluster=$3 base=$4 cmdfile=$5
else
  [ $# -eq 4 ] || { echo "usage: launch.sh <host> <cluster> <base-ref> <brief-file>" >&2; exit 2; }
  job=0 host=$1 cluster=$2 base=$3 brief=$4
fi
# The fleet's hosts are deploy.py's HOSTS, the one list: this script only ever runs under deploy.py (FLEET_DEPLOY=1),
# which has already chosen the host, so a second copy of the names here would only drift from it.
[[ $cluster =~ ^[a-z]+$ ]] || { echo "cluster must be lower-case letters only: $cluster" >&2; exit 2; }
# Owner, 2026-11-13: ollama cloud ran out of credits, so every fleet worker is Claude Sonnet 5.5. deploy.py passes
# HOSTS's model through FLEET_MODEL (#735); a hand run keeps the default.
MODEL=${FLEET_MODEL:-anthropic/claude-sonnet-5-5}
# Which repository this worker is for: the clone and the worktree are named for it, so several crates share one host.
FLEET_REPO=${FLEET_REPO:-dark-incorporated/bevy_dark_factory}
reponame=${FLEET_REPO#*/}
slots=${FLEET_HOST_SLOTS:-1}
light=${FLEET_LIGHT:-0}

rhome=$(ssh "$host" 'printf %s "$HOME"')
# **Worktrees live in the host's home, never in /tmp** (owner, 2026-11-12): big's /tmp is a 16 GB tmpfs that lives in swap, and
# its worktrees (~230 MB each, plus any stray target/) filled it until swap sat at 27 of 32 GB and systemd-oomd killed the push gate
# eight times in a row.
if [ "$job" = 1 ]; then
  worktree=$rhome/worktrees/$reponame-job-$cluster
else
  worktree=$rhome/worktrees/$reponame-fleet-$cluster
fi
branch=fleet/$cluster
# A light review is not a worker: its brief is named light-<cluster> so no slot scan counts it.
if [ "$light" = 1 ]; then briefname=light-$cluster; else briefname=brief-$cluster; fi

# FLEET_CLONE is a path on the host, so it is expanded there ($HOME), never here in the manager's shell.
remote() { ssh "$host" bash -s; }
remote <<SH
set -e
# A non-interactive ssh shell has a bare PATH: git-lfs (checkout filter) lives under homebrew on a Mac.
export PATH=/opt/homebrew/bin:/usr/local/bin:\$HOME/.local/bin:\$HOME/.cargo/bin:\$PATH
mkdir -p /tmp/fleet \$HOME/worktrees \$HOME/.cargo-target-fleet
clone=\${FLEET_CLONE:-\$HOME/dark-incorporated/$reponame}
if [ "$job" = 0 ] && [ "$light" != 1 ]; then
  busy=0; names=""
  for b in /tmp/fleet/brief-*.md; do
    [ -e "\$b" ] || continue
    x=\${b#/tmp/fleet/brief-}; x=\${x%.md}
    grep -q '^FLEET-RESULT' "/tmp/fleet/result-\$x.md" 2>/dev/null && continue
    busy=\$((busy+1)); names="\$names w\$x"
  done
  if [ "\$busy" -ge "$slots" ]; then
    echo "host full: \$busy of $slots slots (\$names)" >&2; exit 1
  fi
fi
[ -e "$worktree" ] && { echo "worktree exists: $worktree" >&2; exit 1; }
if [ ! -d "\$clone/.git" ]; then
  mkdir -p "\$(dirname "\$clone")"
  git clone -q "git@github.com:$FLEET_REPO" "\$clone"
fi
git -C "\$clone" fetch -q origin
# A clone may fetch only main; fleet branches (a base such as origin/fleet/integration) need their own refspec.
git -C "\$clone" fetch -q origin "+refs/heads/fleet/*:refs/remotes/origin/fleet/*"
if [ "$job" = 1 ]; then
  git -C "\$clone" worktree add -q --detach "$worktree" "$base"
else
  git -C "\$clone" worktree add -q -b "$branch" "$worktree" "$base"
fi
SH

if [ "$job" = 1 ]; then
  # A job has no brief: a one-line marker is all a slot scan needs, and it is written on the host, whose /tmp/fleet
  # the remote script above has just made (a `set -e` script writing it locally dies when /tmp/fleet is absent).
  ssh "$host" "printf '%s\n' $cluster > /tmp/fleet/brief-$cluster.md"
  # The command travels as a file, not as a quoted string: a command holding a single quote cannot survive `bash -c`.
  scp -q "$cmdfile" "$host:/tmp/fleet/job-$cluster.sh"
  # The host's bash runs the line job_command built, and no `bash` is put in front of it a second time (#735).
  cmd=$(job_command "$host" "$cluster")
  # shellcheck disable=SC2016  # $HOME is expanded by the host's bash, not here
  env='export CARGO_TARGET_DIR=$HOME/.cargo-target-fleet/'"$cluster"' CARGO_INCREMENTAL=1 RUSTC_WRAPPER= CARGO_BUILD_JOBS=8 PATH=/opt/homebrew/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH'
  hc run --on "$host" --bg --no-parent --no-notify --outlive-parent --name "j$cluster" --cwd "$worktree" -- \
    bash -lc "$env; $cmd; rc=\$?; echo \"FLEET-RESULT $cluster FINISHED rc=\$rc\" >> /tmp/fleet/result-$cluster.md" || {
    echo "job $cluster started on $host but is not shown in Herdr: hc run failed" >&2; exit 1
  }
  echo "launched job $cluster on $host worktree $worktree"
  exit 0
fi

scp -q "$brief" "$host:/tmp/fleet/$briefname.md"

if [ "$host" = local ]; then H=(herdr); else H=(herdr --machine "$host"); fi
js() { python3 -c "import json,sys; d=json.load(sys.stdin); $1"; }
hd() { local out; out=$("${H[@]}" "$@") || { echo "herdr $* on $host failed" >&2; exit 1; }; printf '%s' "$out"; }

ws=$(hd workspace list | js 'w=[x for x in d["result"]["workspaces"] if x.get("label")=="fleet"]; print(w[0]["workspace_id"] if w else "")')
if [ -z "$ws" ]; then
  out=$(hd workspace create --cwd "$worktree" --label fleet --no-focus)
  pane=$(printf '%s' "$out" | js 'print(d["result"]["root_pane"]["pane_id"])')
  tab=$(printf '%s' "$out" | js 'print(d["result"]["tab"]["tab_id"])')
  hd tab rename "$tab" "w$cluster" >/dev/null
else
  out=$(hd tab create --workspace "$ws" --cwd "$worktree" --label "w$cluster" --no-focus)
  pane=$(printf '%s' "$out" | js 'print(d["result"]["root_pane"]["pane_id"])')
fi
# Powerlevel10k asks its configuration wizard on a host without a p10k config, which hides the prompt.
hd pane run "$pane" "exec env POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD=true zsh -l" >/dev/null
sleep 3
hd agent start "w$cluster" --kind omp --pane "$pane" --timeout 120000 -- --model "$MODEL" --thinking high >/dev/null
hd agent prompt "w$cluster" "Read /tmp/fleet/$briefname.md and follow it exactly; it is your whole task." >/dev/null
# Show the worker in the Herdr app too: the host's own core starts a terminal attached to the agent's pane, so it is the
# app that lists it. mac_air's core cannot register terminals, and this is the one path: a failure stops the launch.
herdr=$(ssh "$host" 'PATH=/opt/homebrew/bin:$HOME/.local/bin:$PATH command -v herdr') || {
  echo "worker w$cluster started on $host but is not shown in Herdr: no herdr on $host" >&2; exit 1
}
[ -n "$herdr" ] || { echo "worker w$cluster started on $host but is not shown in Herdr: no herdr on $host" >&2; exit 1; }
hc run --on "$host" --bg --no-parent --no-notify --outlive-parent --name "w$cluster" -- \
  "$herdr" --session loops agent attach "w$cluster" --takeover || {
  echo "worker w$cluster started on $host but is not shown in Herdr: hc run failed" >&2; exit 1
}
echo "launched w$cluster on $host pane $pane branch $branch worktree $worktree model $MODEL"
