#!/usr/bin/env python3
"""#735 (UX-01): `deploy.py` places every worker, task and job on a host with a free slot, and `brief.py` picks the
brief template for the repository it is given.

No network, no host: every `ssh`, `gh`, `git`, `herdr` and `hc` call deploy.py makes goes through one Runner, and
these tests inject a fake, so nothing here can start a worker on the owner's machines.

    python3 -m unittest tools/loop/fleet/test_deploy.py
"""

import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import brief as brief_mod
import deploy

EDITOR = "dark-incorporated/bevy_dark_factory"


def host_row(cores=24, ram_total_gb=32, ram_avail_gb=20, free_gb=300, busy=0, herdr_ok=True, ssh_error=""):
    return dict(cores=cores, ram_total_gb=ram_total_gb, ram_avail_gb=ram_avail_gb, free_gb=free_gb,
                busy=busy, herdr_ok=herdr_ok, ssh_error=ssh_error)


def rows_all(**over):
    """One probe answer per fleet host, the given host's overriding the default free one."""
    rows = {host: host_row() for host in deploy.HOSTS}
    for host, row in over.items():
        rows[host] = row
    return rows


class FakeRunner:
    """Stands in for every `ssh`, `hc`, `gh`, `git` and `launch.sh` call; records each one and answers from a table."""

    def __init__(self, hosts, launch_rc=0, launch_err=""):
        self.hosts = hosts
        self.calls = []
        self.launch_rc = launch_rc
        self.launch_err = launch_err

    def run(self, argv, stdin=None, env=None, cwd=None):
        self.calls.append((list(argv), stdin, dict(env or {}), cwd))
        if argv[0] == "ssh":
            host = argv[1]
            row = self.hosts[host]
            if stdin is not None and "MemAvailable" in stdin:
                if row.get("ssh_error"):
                    return subprocess.CompletedProcess(argv, 255, "", row["ssh_error"])
                out = "".join([
                    f"cores {row['cores']}\n",
                    f"ram_total_gb {row['ram_total_gb']}\n",
                    f"ram_avail_gb {row['ram_avail_gb']}\n",
                    f"free_gb {row['free_gb']}\n",
                    f"busy {row['busy']}\n",
                    "names\n",
                ])
                return subprocess.CompletedProcess(argv, 0, out, "")
            return subprocess.CompletedProcess(argv, 0, "", "")
        if argv[0].endswith("launch.sh"):
            return subprocess.CompletedProcess(argv, self.launch_rc, "", self.launch_err)
        if argv[0] == "hc":
            host = argv[argv.index("--on") + 1]
            row = self.hosts[host]
            if row["herdr_ok"]:
                return subprocess.CompletedProcess(argv, 0, "", "")
            return subprocess.CompletedProcess(argv, 1, "", "cannot save terminals: registry writer stopped")
        return subprocess.CompletedProcess(argv, 0, "", "")

    def launches(self):
        return [c for c in self.calls if c[0][0].endswith("launch.sh")]

    def launched_names(self):
        names = set()
        for argv, _stdin, _env, _cwd in self.launches():
            names.add(argv[2] if argv[1] != "--job" else argv[3])
        return names


def entry(name, **over):
    record = {"name": name, "kind": "lane", "repo": EDITOR, "issues": ["1"], "needs": [], "base": None,
              "extra": None, "prompt": None, "cmd": None, "light": False, "state": "queued",
              "host": None, "launched_at": None}
    record.update(over)
    return record


class Scratch(unittest.TestCase):
    """A temp dir per test, named for the test and the process, and a lanes file inside it."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix=f"deploy-{self._testMethodName}-{os.getpid()}-"))
        self.addCleanup(shutil.rmtree, self.dir, ignore_errors=True)
        self.state = self.dir / "fleet-mgr"
        self._state_dir = deploy.STATE_DIR
        deploy.STATE_DIR = self.state
        self.addCleanup(setattr, deploy, "STATE_DIR", self._state_dir)

    def lanes(self, entries, integ=None):
        path = self.dir / "lanes.json"
        path.write_text(json.dumps({"integ": integ or {}, "entries": entries}))
        return path

    def write(self, name, text):
        path = self.dir / name
        path.write_text(text)
        return path


class SlotArithmetic(Scratch):
    def test_a_busy_host_with_213_gb_free_has_two_slots_and_with_60_gb_none(self):
        rows = rows_all(big=host_row(busy=1, free_gb=213))
        probe = deploy.probe_host("big", FakeRunner(rows))
        self.assertEqual(probe["free_slots"], 2, probe)
        rows = rows_all(big=host_row(busy=1, free_gb=60))
        self.assertEqual(deploy.probe_host("big", FakeRunner(rows))["free_slots"], 0)

    def test_a_host_whose_herdr_probe_fails_has_no_slots_and_shows_its_message(self):
        rows = rows_all(big=host_row(busy=0, free_gb=300, herdr_ok=False))
        probe = deploy.probe_host("big", FakeRunner(rows))
        self.assertEqual(probe["free_slots"], 0)
        self.assertIn("registry writer stopped", probe["error"])

    def test_a_host_that_cannot_be_reached_has_no_slots(self):
        rows = rows_all(big=host_row(ssh_error="ssh: connect to host big port 22: refused"))
        probe = deploy.probe_host("big", FakeRunner(rows))
        self.assertEqual(probe["free_slots"], 0)
        self.assertIn("refused", probe["error"])


class HostChoice(Scratch):
    def test_the_host_with_the_most_free_slots_wins(self):
        rows = rows_all(big=host_row(busy=3), bmb=host_row(busy=2), big_mac=host_row(busy=0))
        self.assertEqual(deploy.pick_worker_host(deploy.probe_all(FakeRunner(rows))), "big_mac")

    def test_a_tie_breaks_in_hosts_order(self):
        self.assertEqual(deploy.pick_worker_host(deploy.probe_all(FakeRunner(rows_all()))), "big")
        rows = rows_all(big=host_row(busy=3))
        self.assertEqual(deploy.pick_worker_host(deploy.probe_all(FakeRunner(rows))), "bmb")

    def test_no_host_with_a_slot_leaves_the_rest_queued(self):
        rows = {host: host_row(busy=deploy.HOSTS[host]) for host in deploy.HOSTS}
        fake = FakeRunner(rows)
        path = self.lanes([entry("alpha")])
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        self.assertEqual(fake.launched_names(), set())
        self.assertIn("queued: alpha", out.getvalue())


class Needs(Scratch):
    def test_needs_blocks_until_the_needed_entry_is_merged(self):
        path = self.lanes([entry("alpha"), entry("beta", needs=["alpha"])])
        fake = FakeRunner(rows_all())
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        self.assertEqual(fake.launched_names(), {"alpha"})
        self.assertEqual([e["state"] for e in json.loads(path.read_text())["entries"]], ["launched", "queued"])
        self.assertEqual(deploy.cmd_mark(str(path), "alpha", "merged"), 0)
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        self.assertEqual(fake.launched_names(), {"alpha", "beta"})


class Light(Scratch):
    def test_a_light_entry_takes_no_slot_and_takes_the_quietest_host(self):
        prompt = self.write("review.md", "Review the fleet tools, read-only.\n")
        path = self.lanes([entry("review", kind="task", issues=[], prompt=str(prompt), light=True),
                           entry("alpha")])
        rows = rows_all(big=host_row(busy=3), bmb=host_row(busy=0), big_mac=host_row(busy=1))
        fake = FakeRunner(rows)
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        states = json.loads(path.read_text())["entries"]
        self.assertEqual(states[0]["host"], "bmb")
        self.assertEqual(states[1]["host"], "bmb")  # the light review consumed no slot on bmb
        self.assertEqual(fake.launched_names(), {"review", "alpha"})
        light_env = fake.launches()[0][2]
        self.assertEqual(light_env["FLEET_LIGHT"], "1")
        self.assertNotEqual(fake.launches()[1][2]["FLEET_LIGHT"], "1")

    def test_a_light_entry_on_big_gets_no_cargo_rule(self):
        prompt = self.write("review.md", "Review the fleet tools, read-only.\n")
        path = self.lanes([entry("review", kind="task", issues=[], prompt=str(prompt), light=True)])
        fake = FakeRunner(rows_all())
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        extra = self.state / "extra-review.md"
        self.assertEqual(extra.read_text(), "")


class DryRun(Scratch):
    def test_dry_run_prints_the_plan_and_launches_nothing(self):
        path = self.lanes([entry("alpha"), entry("beta", needs=["alpha"])])
        fake = FakeRunner(rows_all())
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(deploy.cmd_up(str(path), runner=fake, dry_run=True), 0)
        self.assertEqual(fake.launches(), [])
        self.assertEqual(out.getvalue().split("\n")[0], "big alpha origin/main")
        self.assertEqual([e["state"] for e in json.loads(path.read_text())["entries"]], ["queued", "queued"])


class LaunchFails(Scratch):
    def test_a_failed_launch_stops_up_with_its_message_and_leaves_the_entry_queued(self):
        path = self.lanes([entry("alpha")])
        fake = FakeRunner(rows_all(), launch_rc=1, launch_err="host full: 1 of 1 slots (wnscue)")
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.main(["up", str(path)], runner=fake), 1)
        self.assertIn("host full", err.getvalue())
        self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")


class Reap(Scratch):
    def test_reap_removes_a_merged_lane_and_leaves_an_entry_it_did_not_launch(self):
        gone = entry("alpha", state="merged", host="big", launched_at="2026-12-01T00:00:00+00:00")
        never = entry("beta", state="merged", host=None)
        path = self.lanes([gone, never])
        fake = FakeRunner(rows_all())
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.cmd_reap(str(path), runner=fake), 0)
        states = [e["state"] for e in json.loads(path.read_text())["entries"]]
        self.assertEqual(states, ["reaped", "merged"])
        scripts = [c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1]]
        self.assertEqual(len(scripts), 1)
        self.assertIn("/home/ladvien/worktrees/bevy_dark_factory-fleet-alpha", scripts[0])
        self.assertIn(".cargo-target-fleet/alpha", scripts[0])


class Malformed(Scratch):
    def refused(self, entries, fragment):
        path = self.lanes(entries)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            self.assertEqual(deploy.main(["up", str(path)]), 2)
        self.assertIn(fragment, err.getvalue())

    def test_a_duplicate_name_is_refused_with_the_entry_named(self):
        self.refused([entry("alpha"), entry("alpha")], "'alpha'")

    def test_a_need_that_names_no_entry_is_refused_with_the_entry_named(self):
        self.refused([entry("alpha", needs=["ghost"])], "'alpha'")

    def test_an_unknown_state_is_refused_with_the_entry_named(self):
        self.refused([entry("alpha", state="done")], "'alpha'")


class Templates(unittest.TestCase):
    def test_the_editor_gets_brief_md_and_any_other_repo_brief_family_md(self):
        self.assertEqual(brief_mod.template_for(EDITOR, None).name, "brief.md")
        self.assertEqual(brief_mod.template_for("dark-incorporated/bevy_gooey", None).name, "brief-family.md")

    def test_a_task_gets_brief_task_md(self):
        self.assertEqual(brief_mod.template_for(EDITOR, Path("task.md")).name, "brief-task.md")

    def test_every_template_in_the_base_renders_with_no_placeholder_left(self):
        values = {"CLUSTER": "c", "REPO": "dark-incorporated/bevy_gooey", "ISSUES": "#1",
                  "ISSUE_BODIES": "## Issue #1: t\n\nb\n\n", "BRANCH": "fleet/c", "WORKTREE": "/w",
                  "HOST": "big", "EXTRA": "", "TASK": "a task\n"}
        for path in (HERE / "brief.md", HERE / "brief-family.md", HERE / "brief-task.md"):
            text = brief_mod.render(path.read_text(), values)
            self.assertNotIn("{{", text, path.name)
        family = brief_mod.render((HERE / "brief-family.md").read_text(), values)
        self.assertTrue(family.startswith("# Fleet worker brief: cluster c, repository dark-incorporated/bevy_gooey"))


class TaskBrief(Scratch):
    def brief(self, *extra, out=None):
        out = out or self.dir / "brief.md"
        proc = subprocess.run([sys.executable, str(HERE / "brief.py"), *extra,
                               "--cluster", "uxprobe", "--branch", "fleet/uxprobe",
                               "--worktree", str(self.dir / "wt"), "--host", "big", "--out", str(out)],
                              capture_output=True, text=True)
        return proc, out

    def test_a_task_brief_renders_its_task_and_leaves_no_placeholder(self):
        task = self.write("task.md", "Fix the thing in `launch.sh`.\n")
        proc, out = self.brief("--task", str(task))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        text = out.read_text()
        self.assertIn("Fix the thing in `launch.sh`.", text)
        self.assertNotIn("{{", text)

    def test_a_task_and_issue_numbers_are_refused_together(self):
        task = self.write("task.md", "t\n")
        proc, _out = self.brief("--task", str(task), "735")
        self.assertEqual(proc.returncode, 2, proc.stderr)

    def test_neither_a_task_nor_an_issue_is_refused(self):
        proc, _out = self.brief()
        self.assertEqual(proc.returncode, 2, proc.stderr)


if __name__ == "__main__":
    unittest.main()
