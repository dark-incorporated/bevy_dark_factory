#!/usr/bin/env python3
"""Place every fleet worker, code task and heavy job on a host that has a free slot, and show each in Herdr (#735, UX-01).

    python3 tools/loop/fleet/deploy.py hosts [<lanes.json>]
    python3 tools/loop/fleet/deploy.py up <lanes.json> [--dry-run]
    python3 tools/loop/fleet/deploy.py mark <lanes.json> <name> finished|merged|stopped
    python3 tools/loop/fleet/deploy.py reap <lanes.json>

The one-worker-per-host rule of 2026-11-09 is superseded (owner, 2026-12-01: "maximize parallelism across the hosts so
that compute is never the constraint, through a command whose agents show up in Herdr").

Every `ssh`, `hc`, `gh`, `git` and `launch.sh` call goes through one Runner (`Runner.run`), so the unit tests inject a
fake and nothing here touches a real host. A missing slot, a failing probe, a failed launch: each exits non-zero with a
message naming the host and the command. There is one path.
"""

import argparse
import datetime
import json
import os
import shlex
import subprocess
import sys
from pathlib import Path

# **The fleet's hosts, and how many workers each may carry at once** (owner, 2026-12-01). mac_air is absent: it runs the
# director, integration, the gate and the release runner, and its `hc` core cannot register terminals, so a worker there
# would never show in the Herdr app (`cannot save terminals: registry writer stopped`).
HOSTS = {"big": 3, "bmb": 2, "big_mac": 2}
# A lanes file's `slots` key replaces a host's cap for that run (owner, 2026-12-01). The bound is what a host can hold
# without swapping out: 8 lanes is 8 target dirs of WORKER_DISK_GB, past any fleet host's disk.
SLOTS_MIN = 1
SLOTS_MAX = 8
HOMES = {"big": "/home/ladvien", "bmb": "/Users/rebekahbrittain", "big_mac": "/Users/ladvien"}
# A Night Shift lane's target dir measured 15 to 49 GB, and predone.sh refuses to start under PREDONE_MIN_FREE_GB.
WORKER_DISK_GB = 50
HOST_RESERVE_GB = 30
MODEL = "anthropic/claude-sonnet-5-5"
EDITOR = "dark-incorporated/bevy_dark_factory"
DEFAULT_BASE = "origin/main"
STATES = ("queued", "launched", "finished", "merged", "stopped", "reaped")
# **The states in which an entry's work is on the integration branch**, by kind. A lane is merged onto it; a task or a job
# is finished (its branch may then be merged too). A reap follows that state to free the host's disk and does not undo
# the work, so a reaped entry is landed as well: on 2026-12-01 task `uxdocksmove` waited forever on lane `uxdocks`, which
# was merged and then reaped.
LANDED_STATES = {"lane": ("merged", "reaped"), "task": ("finished", "merged", "reaped"),
                 "job": ("finished", "merged", "reaped")}
KINDS = ("lane", "task", "job")
# big's ad hoc cargo runs take a shared lock, so several may run together but wait behind a whole-suite predone.sh.
BIG_HEAVY_LOCK = "/tmp/fleet/big-heavy.lock"
BIG_MEM_CAP = "12G"
HOST_PATH = "/opt/homebrew/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH"

HERE = Path(__file__).resolve().parent
LAUNCH = HERE / "launch.sh"
BRIEF = HERE / "brief.py"
STATE_DIR = Path("/tmp/fleet-mgr")

# One ssh round trip per host answers everything `hosts` needs, so a probe costs one connection, not five.
PROBE_SCRIPT = r"""
export PATH=/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH
if [ -r /proc/cpuinfo ]; then cores=$(nproc); else cores=$(sysctl -n hw.ncpu); fi
if [ -r /proc/meminfo ]; then
  # /proc/meminfo is kB: kB -> GB is /1048576, rounded down. A MiB step here printed 12523 under a "GB" header.
  total=$(awk '/^MemTotal:/ {print int($2/1048576)}' /proc/meminfo)
  avail=$(awk '/^MemAvailable:/ {print int($2/1048576)}' /proc/meminfo)
else
  # hw.memsize and the vm_stat page sum are bytes: bytes -> GB is /1073741824.
  total=$(($(sysctl -n hw.memsize)/1073741824))
  page=$(vm_stat | awk '/page size of/ {gsub(/\./,"",$8); print $8}')
  pages=$(vm_stat | awk -F: '/Pages free|Pages inactive|Pages speculative/ {gsub(/[^0-9]/,"",$2); s+=$2} END {print s+0}')
  avail=$((pages*page/1073741824))
fi
free_gb=$(df -Pk "$HOME" | awk 'NR==2 {print int($4/1048576)}')
busy=0; names=""
for b in /tmp/fleet/brief-*.md; do
  [ -e "$b" ] || continue
  x=${b#/tmp/fleet/brief-}; x=${x%.md}
  grep -q '^FLEET-RESULT' "/tmp/fleet/result-$x.md" 2>/dev/null && continue
  busy=$((busy+1)); names="$names w$x"
done
echo "cores $cores"
echo "ram_total_gb $total"
echo "ram_avail_gb $avail"
echo "free_gb $free_gb"
echo "busy $busy"
echo "names$names"
"""


def utc_now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat()


class Runner:
    """The only door to the world: one call per `ssh`, `hc`, `gh`, `git` or `launch.sh` invocation."""

    def run(self, argv, stdin=None, env=None, cwd=None):
        return subprocess.run(list(argv), input=stdin, capture_output=True, text=True, env=env, cwd=cwd)


def launch_env(entry: dict, host: str, caps: dict | None = None) -> dict:
    caps = HOSTS if caps is None else caps
    env = dict(os.environ)
    env["FLEET_DEPLOY"] = "1"
    env["FLEET_MODEL"] = entry.get("model") or MODEL
    env["FLEET_REPO"] = entry["repo"]
    env["FLEET_HOST_SLOTS"] = str(caps[host])
    env["FLEET_LIGHT"] = "1" if entry["light"] else "0"
    return env


def repo_name(repo: str) -> str:
    return repo.split("/", 1)[1]


def clone_home(repo: str) -> str:
    """The editor keeps its fleet clone at $HOME/dark-incorporated/<repo name> on every host (launch.sh's default)."""
    return f"dark-incorporated/{repo_name(repo)}"


def worktree_of(repo: str, name: str, kind: str = "lane") -> str:
    """launch.sh's own worktree name: a job is `<repo>-job-<name>`, a lane or task `<repo>-fleet-<name>`."""
    suffix = "job" if kind == "job" else "fleet"
    return f"worktrees/{repo_name(repo)}-{suffix}-{name}"


def parse_probe(stdout: str) -> dict:
    row = {"cores": 0, "ram_total_gb": 0, "ram_avail_gb": 0, "free_gb": 0, "busy": 0, "names": ""}
    for line in stdout.splitlines():
        key, _, value = line.partition(" ")
        if key in ("names",):
            row["names"] = value
            continue
        if key not in row:
            continue
        try:
            row[key] = int(value.strip())
        except ValueError:
            row[key] = 0
    return row


def free_slots(row: dict) -> int:
    """A host's slots: what is left of its maximum, and what its disk can hold (a target dir is WORKER_DISK_GB)."""
    if not row.get("herdr_ok", True):
        return 0
    by_max = row["max"] - row["busy"]
    by_disk = (row["free_gb"] - HOST_RESERVE_GB) // WORKER_DISK_GB
    return max(0, min(by_max, by_disk))


def probe_host(host: str, runner: Runner, caps: dict | None = None) -> dict:
    """Read one host, then ask its own core whether it registers terminals: the Herdr probe, exit 0 or no slots."""
    caps = HOSTS if caps is None else caps
    proc = runner.run(["ssh", host, "bash -s"], stdin=PROBE_SCRIPT)
    if proc.returncode != 0:
        return {"host": host, "cores": 0, "ram_total_gb": 0, "ram_avail_gb": 0, "free_gb": 0, "busy": 0,
                "names": "", "max": caps[host], "herdr_ok": False, "free_slots": 0,
                "error": (proc.stderr or proc.stdout).strip() or f"ssh {host} exited {proc.returncode}"}
    row = parse_probe(proc.stdout)
    row.update(host=host, max=caps[host])
    probe = runner.run(["hc", "run", "--on", host, "--bg", "--rm", "--no-parent", "--no-notify",
                        "--name", f"probe-{host}", "--", "true"])
    row["herdr_ok"] = probe.returncode == 0
    row["error"] = "" if row["herdr_ok"] else ((probe.stderr or probe.stdout).strip() or
                                               f"hc run probe on {host} exited {probe.returncode}")
    row["free_slots"] = free_slots(row)
    return row


def probe_all(runner: Runner, caps: dict | None = None) -> dict:
    return {host: probe_host(host, runner, caps) for host in HOSTS}


def pick_worker_host(probes: dict, pin: str | None = None) -> str | None:
    """The host with the most free slots, ties broken in HOSTS order; None when no host has one.

    `pin` is the entry's `where`: that host and no other, and None when it has no free slot. A pin is not a preference,
    so another host's spare slots do not take the entry (seven-stills needs big's Xvfb, 2026-12-01).
    """
    if pin is not None:
        return pin if probes[pin]["free_slots"] > 0 else None
    best, best_slots = None, 0
    for host in HOSTS:
        slots = probes[host]["free_slots"]
        if slots > best_slots:
            best, best_slots = host, slots
    return best


def pick_light_host(probes: dict) -> str | None:
    """A read-only review takes no slot: it goes where the fewest live agents are, so it does not slow a worker.

    Only a host that answered is a candidate; a review run on an unreachable host is no review at all.
    """
    reachable = [host for host in HOSTS if not probes[host].get("error")]
    if not reachable:
        return None
    return min(reachable, key=lambda host: (probes[host]["busy"], list(HOSTS).index(host)))


def cmd_hosts(runner: Runner, lanes_path: str | None = None) -> int:
    """Every host's load and free slots; a lanes file changes each cap it names, and the table prints the effective one."""
    doc = load_lanes(Path(lanes_path)) if lanes_path else None
    probes = probe_all(runner, host_caps(doc))
    header = f"{'host':<8}{'cores':>6}{'ram_avail_gb':>14}{'free_gb':>9}{'busy':>6}{'max':>5}{'free_slots':>12}{'herdr':>7}"
    print(header)
    errors = []
    for host in HOSTS:
        row = probes[host]
        print(f"{host:<8}{row['cores']:>6}{row['ram_avail_gb']:>14}{row['free_gb']:>9}"
              f"{row['busy']:>5}{row['max']:>5}{row['free_slots']:>12}{'yes' if row['herdr_ok'] else 'no':>7}")
        if row["error"]:
            errors.append(f"{host}: {row['error']}")
    for line in errors:
        print(line, file=sys.stderr)
    return 0


def load_lanes(path: Path) -> dict:
    """Read and validate the lanes file; a duplicate name, an unknown state, kind or need exits 2 naming the entry.

    A top-level `slots` map replaces the module default cap of each host it names, and an entry's `where` pins it to one
    host; either one naming a host that is not in HOSTS, or a cap outside SLOTS_MIN..SLOTS_MAX, exits 2 here, before any
    host is probed or anything is launched. Nothing is clamped: a typo stops the command instead of quietly placing a
    worker somewhere else (owner, 2026-12-01).
    """
    try:
        doc = json.loads(path.read_text())
    except FileNotFoundError:
        refuse(f"lanes file not found: {path}")
    except json.JSONDecodeError as exc:
        refuse(f"{path} is not JSON: {exc}")
    entries = doc.get("entries")
    if not isinstance(entries, list):
        refuse(f"{path} has no entries list")
    slots = doc.get("slots")
    if slots is not None:
        if not isinstance(slots, dict):
            refuse(f"{path}: 'slots' is {slots!r}, not a map of host to slot count")
        for host, cap in slots.items():
            if host not in HOSTS:
                refuse(f"{path}: 'slots' names {host!r}, which is not a fleet host ({', '.join(HOSTS)})")
            if isinstance(cap, bool) or not isinstance(cap, int) or not SLOTS_MIN <= cap <= SLOTS_MAX:
                refuse(f"{path}: 'slots' gives {host!r} {cap!r}, not a whole number of slots from "
                       f"{SLOTS_MIN} to {SLOTS_MAX}")
    names = set()
    for record in entries:
        name = record.get("name")
        if not isinstance(name, str) or not name:
            refuse(f"{path}: an entry has no name")
        if name in names:
            refuse(f"{path}: duplicate entry '{name}'")
        names.add(name)
        if record.get("state") not in STATES:
            refuse(f"{path}: entry '{name}' has unknown state {record.get('state')!r}")
        if record.get("kind") not in KINDS:
            refuse(f"{path}: entry '{name}' has unknown kind {record.get('kind')!r}")
        where = record.get("where")
        if where is not None and where not in HOSTS:
            refuse(f"{path}: entry '{name}' has where {where!r}, which is not a fleet host ({', '.join(HOSTS)})")
        model = record.get("model")
        if model is not None and (not isinstance(model, str) or not model):
            refuse(f"{path}: entry '{name}' has model {model!r}, not a non-empty model name")
    for record in entries:
        for need in record.get("needs") or []:
            if need not in names:
                refuse(f"{path}: entry '{record['name']}' needs '{need}', which is no entry of this file")
    return doc


def host_caps(doc: dict | None) -> dict:
    """Each host's cap: the module default, with every host the lanes file's `slots` map names replaced."""
    caps = dict(HOSTS)
    caps.update((doc or {}).get("slots") or {})
    return caps


def refuse(message: str) -> None:
    print(message, file=sys.stderr)
    sys.exit(2)


def save_lanes(path: Path, doc: dict) -> None:
    """Rewrite the lanes file atomically: a reader never sees half a document."""
    tmp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    tmp.write_text(json.dumps(doc, indent=2) + "\n")
    os.replace(tmp, path)


def entry_base(record: dict, doc: dict) -> str:
    if record.get("base"):
        return record["base"]
    integ = (doc.get("integ") or {}).get(record["repo"])
    return integ or DEFAULT_BASE


def big_cargo_rule(name: str) -> str:
    """What a worker on big runs each cargo command through: a shared lock, a RAM cap, `$VAR` and never `${VAR}`."""
    return (
        f"Run every cargo or nextest command as `flock -s {BIG_HEAVY_LOCK} gpu-tenant capped --who ux-{name}@big "
        f"--mem {BIG_MEM_CAP} -- <command>` with `CARGO_BUILD_JOBS=8`. Inside the capped command write `$VAR`, "
        "never `${VAR}`: systemd-run expands `${...}` itself."
    )


def write_extra(record: dict, host: str) -> Path:
    """The worker's EXTRA section: the entry's own file, plus big's cargo rule for anything that compiles."""
    path = STATE_DIR / f"extra-{record['name']}.md"
    text = Path(record["extra"]).read_text() if record.get("extra") else ""
    if host == "big" and not record["light"]:
        # A blank line between the entry's own notes and the rule: `text + rule` glued the rule to a last line that had
        # no trailing newline, and the worker read one run-on sentence.
        text = f"{text.rstrip(chr(10))}\n\n{big_cargo_rule(record['name'])}\n"
    path.write_text(text)
    return path


def write_brief(record: dict, host: str, base: str, extra: Path, runner: Runner) -> Path | None:
    """A lane's or task's brief, rendered by brief.py; a job has none (launch.sh writes its one-line marker)."""
    if record["kind"] == "job":
        return None
    out = STATE_DIR / f"brief-{record['name']}.md"
    argv = [sys.executable, str(BRIEF)]
    if record["kind"] == "lane":
        argv += [str(n) for n in record["issues"]]
    elif record["kind"] == "task":
        if not record.get("prompt"):
            refuse(f"entry '{record['name']}' is a task with no prompt")
        argv += ["--task", str(record["prompt"])]
    argv += ["--repo", record["repo"], "--cluster", record["name"], "--branch", f"fleet/{record['name']}",
             "--worktree", f"{HOMES[host]}/{worktree_of(record['repo'], record['name'])}",
             "--host", host, "--extra", str(extra), "--out", str(out)]
    proc = runner.run(argv)
    if proc.returncode != 0:
        print(f"brief for '{record['name']}' failed: {(proc.stderr or proc.stdout).strip()}", file=sys.stderr)
        sys.exit(1)
    return out


def write_job_cmd(record: dict) -> Path:
    path = STATE_DIR / f"jobcmd-{record['name']}.sh"
    path.write_text((record.get("cmd") or "") + "\n")
    return path


def launch(record: dict, host: str, base: str, brief: Path | None, runner: Runner, caps: dict | None = None) -> None:
    env = launch_env(record, host, caps)
    if record["kind"] == "job":
        cmd = write_job_cmd(record)
        argv = [str(LAUNCH), "--job", host, record["name"], base, str(cmd)]
    else:
        argv = [str(LAUNCH), host, record["name"], base, str(brief)]
    proc = runner.run(argv, env=env)
    if proc.returncode != 0:
        print(f"launch of '{record['name']}' on {host} failed: {(proc.stderr or proc.stdout).strip()}",
              file=sys.stderr)
        sys.exit(1)


def ensure_label(repo: str, runner: Runner) -> None:
    """Make `worker:fleet` in one idempotent call: `--force` makes an existing label a success.

    `gh label list` prints 30 labels and the editor has 51, so a "not found" from it was a lie: the create then answered
    "already exists; use --force" and `up` stopped right after launching a lane (director review round 3).
    """
    created = runner.run(["gh", "label", "create", "worker:fleet", "-R", repo, "--color", "0E8A16",
                          "--description", "claimed by a fleet worker", "--force"])
    if created.returncode != 0:
        print(f"gh label create worker:fleet -R {repo} --force failed: {(created.stderr or created.stdout).strip()}",
              file=sys.stderr)
        sys.exit(1)


def claim_issues(record: dict, runner: Runner, labelled: set[str]) -> None:
    """Every issue a lane takes is marked `worker:fleet`; an `owner/repo#N` issue is labelled in its own repository.

    `labelled` is the repositories this `up` has already made the label in, so five lanes of one repository make it once.
    """
    for issue in record.get("issues") or []:
        if "#" in str(issue):
            repo, _, number = str(issue).partition("#")
        else:
            repo, number = record["repo"], str(issue)
        if repo not in labelled:
            ensure_label(repo, runner)
            labelled.add(repo)
        proc = runner.run(["gh", "issue", "edit", number, "-R", repo, "--add-label", "worker:fleet"])
        if proc.returncode != 0:
            # The lane is live and recorded; only the marking failed. Say which, and leave the entry `launched`.
            print(f"launched {record['name']} on {record['host']}, but labelling issue {number} failed: "
                  f"{(proc.stderr or proc.stdout).strip()}", file=sys.stderr)
            sys.exit(1)


def pick_host(probes: dict, record: dict) -> str | None:
    """Where one entry goes: its `where` host, or the placement rule for its kind; None when it has nowhere to go.

    A pin holds: a pinned worker whose host is full waits for that host even when another has spare slots, because the
    task needs something only that host has (seven-stills needs big's Xvfb). A light entry takes no slot, so a pin sends
    it to its host whenever that host answers.
    """
    pin = record.get("where")
    if record["light"]:
        if pin is None:
            return pick_light_host(probes)
        return pin if not probes[pin].get("error") else None
    return pick_worker_host(probes, pin)


def cmd_up(lanes_path: str, runner: Runner, dry_run: bool = False) -> int:
    path = Path(lanes_path)
    doc = load_lanes(path)
    caps = host_caps(doc)
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    probes = probe_all(runner, caps)
    launched: list[str] = []
    queued: list[str] = []
    # The pinned entries that are queued only because their own host is full, by host: the one thing the `queued:` line
    # cannot say, so it is a line of its own rather than a name in a list with no host beside it.
    waiting: dict[str, list[str]] = {}
    labelled: set[str] = set()
    for record in doc["entries"]:
        if record["state"] != "queued":
            continue
        if any(not has_landed(by_name(doc, need)) for need in record.get("needs") or []):
            continue
        host = pick_host(probes, record)
        if host is None:
            queued.append(record["name"])
            if record.get("where"):
                waiting.setdefault(record["where"], []).append(record["name"])
            continue
        base = entry_base(record, doc)
        if dry_run:
            print(f"{host} {record['name']} {base}")
            # A plan is a plan of the real run: the entry takes its slot here too, or every entry would print the host
            # that has the most free now and the real run would spread them.
            if not record["light"]:
                probes[host]["free_slots"] -= 1
            continue
        extra = write_extra(record, host)
        brief = write_brief(record, host, base, extra, runner)
        launch(record, host, base, brief, runner, caps)
        # A live worker is recorded before anything can fail: the launch succeeded, so the file must not still say
        # `queued` when a later step stops the run (round 3: a failed label step left a live lane saved as queued).
        record.update(state="launched", host=host, launched_at=utc_now())
        if not record["light"]:
            probes[host]["free_slots"] -= 1
        roster = STATE_DIR / "roster.txt"
        with roster.open("a") as handle:
            handle.write(f"{host} {record['name']}\n")
        save_lanes(path, doc)
        if record["kind"] == "lane":
            claim_issues(record, runner, labelled)
        launched.append(record["name"])
    if queued:
        print(f"queued: {', '.join(queued)}")
    for host in HOSTS:
        if waiting.get(host):
            print(f"waiting for {host}: {', '.join(waiting[host])}")
    if launched:
        print(f"launched: {', '.join(launched)}")
    return 0


def by_name(doc: dict, name: str) -> dict:
    return next(record for record in doc["entries"] if record["name"] == name)


def has_landed(record: dict) -> bool:
    """Is this entry's work on the integration branch? The one rule `up` and `reap` both ask.

    A `queued`, `launched` or `stopped` entry has not landed, so nothing may wait on it as done.
    """
    return record["state"] in LANDED_STATES[record["kind"]]


def cmd_mark(lanes_path: str, name: str, state: str) -> int:
    path = Path(lanes_path)
    doc = load_lanes(path)
    if state not in ("finished", "merged", "stopped"):
        refuse(f"mark takes finished, merged or stopped, not {state!r}")
    if name not in {record["name"] for record in doc["entries"]}:
        refuse(f"{path}: no entry '{name}'")
    by_name(doc, name)["state"] = state
    save_lanes(path, doc)
    return 0


# The /tmp/fleet files a reap moves aside. Each pattern takes the name exactly (`brief-ab.md`) or a `-` extension of it
# (`brief-ab-2.ndjson`); a bare `<kind>-<name>*` also took a longer entry's files (`ab` vs `abc`, director review #735).
REAP_KINDS = ("brief", "light", "result", "predone", "job")


VIEWER_NAME = {"job": "j", "lane": "w", "task": "w"}


def end_viewer(entry: dict, runner: Runner, host: str) -> None:
    """End what shows the entry in the Herdr app: its agent's tab (not a job's) and its terminal on the host's core.

    A reaped worker that stayed in the app was the live run's finding (director review round 2): the herdr agent and tab
    `wprobe` sat idle and the `hc` viewer terminal stayed live on big's own core. Every step goes through the Runner, and
    a failure stops the reap with the host, the command and the entry named; there is no fallback.
    """
    name, kind = entry["name"], entry["kind"]
    terminal = f"{VIEWER_NAME[kind]}{name}"
    if kind != "job":
        got = runner.run(["herdr", "--machine", host, "agent", "get", f"w{name}"])
        if got.returncode == 0:
            tab = json.loads(got.stdout)["result"]["agent"]["tab_id"]
            closed = runner.run(["herdr", "--machine", host, "tab", "close", tab])
            if closed.returncode != 0:
                stop_reap(host, f"herdr --machine {host} tab close {tab}", name,
                          (closed.stderr or closed.stdout).strip())
        # An agent herdr no longer knows (`agent get` exits non-zero) needs no tab closed.
    ref = f"{host}/{terminal}"
    removed = runner.run(["hc", "rm", ref])
    if removed.returncode != 0:
        # A lane whose agent already ended has no terminal left: `hc rm` answers `not_found`, which is the goal reached.
        if hc_error_kind(removed) == HC_NOT_FOUND:
            return
        if "live" not in (removed.stderr + removed.stdout).lower():
            stop_reap(host, f"hc rm {ref}", name, (removed.stderr or removed.stdout).strip())
        killed = runner.run(["hc", "kill", ref])
        if killed.returncode != 0:
            stop_reap(host, f"hc kill {ref}", name, (killed.stderr or killed.stdout).strip())
        again = runner.run(["hc", "rm", ref])
        if again.returncode != 0:
            stop_reap(host, f"hc rm {ref}", name, (again.stderr or again.stdout).strip())


HC_NOT_FOUND = "not_found"


def hc_error_kind(proc: subprocess.CompletedProcess) -> str | None:
    """The `error.kind` of an `hc` failure printed as `{"error":{"kind":...}}`, or None when it is not that JSON."""
    for text in (proc.stdout, proc.stderr):
        try:
            kind = json.loads(text)["error"]["kind"]
        except (ValueError, KeyError, TypeError):
            continue
        if isinstance(kind, str):
            return kind
    return None


def stop_reap(host: str, command: str, name: str, detail: str) -> None:
    print(f"reap of '{name}' on {host} stopped: `{command}` failed: {detail}", file=sys.stderr)
    sys.exit(1)


def reap_remote(entry: dict, runner: Runner, host: str) -> None:
    """Take one finished entry off its host: its worktree, its local branch (not a job's), target dir and files."""
    repo, name, kind = entry["repo"], entry["name"], entry["kind"]
    end_viewer(entry, runner, host)
    home = HOMES[host]
    clone = f"{home}/{clone_home(repo)}"
    worktree = f"{home}/{worktree_of(repo, name, kind)}"
    lines = [
        "export PATH=/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH",
        f"git -C {shlex.quote(clone)} worktree remove --force {shlex.quote(worktree)} || "
        f"echo \"no worktree {worktree}\" >&2",
    ]
    if kind != "job":
        # A job is a detached worktree with no branch of its own; deleting fleet/<name> there would be a lie.
        lines.append(f"git -C {shlex.quote(clone)} branch -D {shlex.quote('fleet/' + name)} || "
                     f"echo \"no branch fleet/{name}\" >&2")
    patterns = " ".join(f"/tmp/fleet/{kind}-{name}.* /tmp/fleet/{kind}-{name}-*" for kind in REAP_KINDS)
    lines += [
        f"rm -rf {shlex.quote(home + '/.cargo-target-fleet/' + name)}",
        "mkdir -p /tmp/fleet/done",
        # nullglob (bash 3.2 on the Macs has it too): an unmatched pattern is no word, so no `|| true` is needed.
        "shopt -s nullglob",
        "for f in " + patterns + "; do",
        '  [ -e "$f" ] && mv "$f" /tmp/fleet/done/',
        "done",
        "",
    ]
    script = "\n".join(lines)
    proc = runner.run(["ssh", host, "bash -s"], stdin=script)
    if proc.returncode != 0:
        stop_reap(host, f"ssh {host} bash -s", name, (proc.stderr or proc.stdout).strip())


def cmd_reap(lanes_path: str, runner: Runner) -> int:
    path = Path(lanes_path)
    doc = load_lanes(path)
    for record in doc["entries"]:
        # A landed entry still on a host is reaped; a second `reap` skips one already reaped, whose host entry is kept.
        if not has_landed(record) or record["state"] == "reaped" or not record.get("host"):
            continue
        reap_remote(record, runner, record["host"])
        record["state"] = "reaped"
        save_lanes(path, doc)
        print(f"reaped {record['name']} on {record['host']}")
    return 0


def main(argv=None, runner: Runner | None = None) -> int:
    runner = runner or Runner()
    ap = argparse.ArgumentParser(prog="deploy.py")
    sub = ap.add_subparsers(dest="verb", required=True)
    sub.add_parser("hosts").add_argument("lanes", nargs="?")
    up = sub.add_parser("up")
    up.add_argument("lanes")
    up.add_argument("--dry-run", action="store_true")
    mark = sub.add_parser("mark")
    mark.add_argument("lanes")
    mark.add_argument("name")
    mark.add_argument("state")
    reap = sub.add_parser("reap")
    reap.add_argument("lanes")
    a = ap.parse_args(argv)
    try:
        if a.verb == "hosts":
            return cmd_hosts(runner, a.lanes)
        if a.verb == "up":
            return cmd_up(a.lanes, runner, a.dry_run)
        if a.verb == "mark":
            return cmd_mark(a.lanes, a.name, a.state)
        return cmd_reap(a.lanes, runner)
    except SystemExit as exc:
        # refuse() and argparse both end a command with a code; main reports it rather than raising, so a caller and a
        # test read the same answer `python3 deploy.py` exits with.
        return exc.code if isinstance(exc.code, int) else 2


if __name__ == "__main__":
    sys.exit(main())
