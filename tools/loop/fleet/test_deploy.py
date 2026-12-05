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
    """Stands in for every `ssh`, `hc`, `gh`, `git`, `herdr` and `launch.sh` call; records each one and answers."""

    def __init__(self, hosts, launch_rc=0, launch_err="", agent_gone=False, fail_close=False, live=(), fail_kill=False,
                 fail_label=False, fail_label_list=True, fail_issue_edit=False, rm_error=None):
        self.hosts = hosts
        self.calls = []
        self.launch_rc = launch_rc
        self.launch_err = launch_err
        self.fail_label = fail_label                # `gh label create` exits 1
        # `gh label list` prints 30 of the editor's 51 labels by default: a fleet label is invisible in it (round 3).
        self.fail_label_list = fail_label_list
        self.fail_issue_edit = fail_issue_edit      # `gh issue edit` exits 1
        self.agent_gone = agent_gone      # herdr no longer knows the agent: `agent get` exits 1
        self.fail_close = fail_close      # `herdr ... tab close` exits 1
        self.live = set(live)             # hc terminals that are still live: `hc rm` refuses until `hc kill`
        self.fail_kill = fail_kill        # `hc kill` exits 1
        self.rm_error = rm_error          # JSON `error.kind` that `hc rm` answers with (exit 1), e.g. "not_found"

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
            if argv[1] in ("rm", "kill") or argv[1] not in ("run",):
                return self.hc_terminal(argv)
            host = argv[argv.index("--on") + 1]
            row = self.hosts[host]
            if row["herdr_ok"]:
                return subprocess.CompletedProcess(argv, 0, "", "")
            return subprocess.CompletedProcess(argv, 1, "", "cannot save terminals: registry writer stopped")
        if argv[0] == "gh":
            return self.gh(argv)
        if argv[0] == "herdr":
            if argv[3:5] == ["agent", "get"]:
                if self.agent_gone:
                    return subprocess.CompletedProcess(argv, 1, "", f"no agent {argv[5]}")
                return subprocess.CompletedProcess(
                    argv, 0, json.dumps({"result": {"agent": {"tab_id": f"tab-{argv[5]}"}}}), "")
            if argv[3:5] == ["tab", "close"]:
                if self.fail_close:
                    return subprocess.CompletedProcess(argv, 1, "", "tab close failed")
                return subprocess.CompletedProcess(argv, 0, "", "")
        return subprocess.CompletedProcess(argv, 0, "", "")

    def gh(self, argv):
        if argv[1:3] == ["label", "list"]:
            if self.fail_label_list:
                return subprocess.CompletedProcess(argv, 0, "bug\ntriage\n", "")
            return subprocess.CompletedProcess(argv, 0, "", "")
        if argv[1:3] == ["label", "create"]:
            if self.fail_label:
                return subprocess.CompletedProcess(argv, 1, "", "HTTP 403: Forbidden")
            return subprocess.CompletedProcess(argv, 0, "", "")
        if argv[1:3] == ["issue", "edit"]:
            if self.fail_issue_edit:
                return subprocess.CompletedProcess(argv, 1, "", "issue 735 not found")
            return subprocess.CompletedProcess(argv, 0, "", "")
        return subprocess.CompletedProcess(argv, 0, "", "")

    def hc_terminal(self, argv):
        """`hc rm <machine>/<name>` refuses while the terminal is live; `hc kill` ends it."""
        verb, ref = argv[1], argv[2]
        if verb == "kill":
            if self.fail_kill:
                return subprocess.CompletedProcess(argv, 1, "", "hc kill failed")
            self.live.discard(ref)
            return subprocess.CompletedProcess(argv, 0, "", "")
        if verb == "rm" and self.rm_error is not None:
            body = json.dumps({"error": {"kind": self.rm_error, "message": f"{ref}: {self.rm_error}"}})
            return subprocess.CompletedProcess(argv, 1, body, "")
        if ref in self.live:
            return subprocess.CompletedProcess(argv, 1, "", f"{ref} is still live")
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


class SlotCaps(Scratch):
    """Owner, 2026-12-01: the caps were the `HOSTS` constant, and bmb had 18 GB of its 48 GB free with its two lanes
    running, so nothing short of editing the source could give it the third worker it had room for."""

    def lanes_with_slots(self, entries, slots):
        path = self.dir / "lanes.json"
        doc = {"integ": {}, "entries": entries}
        if slots is not None:
            doc["slots"] = slots
        path.write_text(json.dumps(doc))
        return path

    def up(self, path, rows):
        fake = FakeRunner(rows)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = deploy.main(["up", str(path)], runner=fake)
        return rc, fake, out.getvalue(), err.getvalue()

    def test_an_override_of_three_on_a_host_with_room_gives_it_a_third_slot_and_up_fills_it(self):
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"]), bmb=host_row(busy=0, free_gb=300),
                        big_mac=host_row(busy=deploy.HOSTS["big_mac"]))
        names = ["alpha", "beta", "gamma"]
        plain = self.lanes_with_slots([entry(n, where="bmb") for n in names], None)
        rc, fake, out, err = self.up(plain, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"alpha", "beta"}, out)  # bmb's default cap of 2
        self.assertIn("waiting for bmb: gamma", out)

        wider = self.lanes_with_slots([entry(n, where="bmb") for n in names], {"bmb": 3})
        rc, fake, out, err = self.up(wider, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"alpha", "beta", "gamma"}, out)
        self.assertNotIn("waiting for bmb", out)
        self.assertEqual([e["host"] for e in json.loads(wider.read_text())["entries"]], ["bmb", "bmb", "bmb"])

    def test_launch_sh_is_given_the_effective_cap_and_not_the_module_default(self):
        path = self.lanes_with_slots([entry("alpha", where="bmb")], {"bmb": 3})
        rc, fake, _out, err = self.up(path, rows_all())
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launches()[0][2]["FLEET_HOST_SLOTS"], "3")

    def test_a_host_the_file_does_not_name_keeps_the_module_default(self):
        path = self.lanes_with_slots([entry("alpha")], {"bmb": 3})
        doc = json.loads(path.read_text())
        self.assertEqual(deploy.host_caps(doc), {"big": 3, "bmb": 3, "big_mac": 2})
        self.assertEqual(deploy.host_caps({"entries": []}), deploy.HOSTS)
        self.assertEqual(deploy.host_caps(None), deploy.HOSTS)

    def test_the_disk_rule_still_caps_a_raised_slot_count(self):
        """A cap is a ceiling, not a promise: bmb's disk holds one target dir of the 213 GB it has free."""
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"]), bmb=host_row(busy=0, free_gb=100),
                        big_mac=host_row(busy=deploy.HOSTS["big_mac"]))
        names = ["alpha", "beta", "gamma"]
        path = self.lanes_with_slots([entry(n, where="bmb") for n in names], {"bmb": 3})
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"alpha"}, out)
        self.assertIn("waiting for bmb: beta, gamma", out)

    def test_a_slots_map_naming_no_fleet_host_exits_2_and_launches_nothing(self):
        path = self.lanes_with_slots([entry("alpha")], {"ghost": 3})
        rc, fake, _out, err = self.up(path, rows_all())
        self.assertEqual(rc, 2, err)
        self.assertIn("'ghost'", err)
        self.assertIn(str(path), err)
        self.assertEqual(fake.calls, [], "a refused file must not even probe a host")
        self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")

    def test_a_slots_value_outside_one_to_eight_exits_2_and_launches_nothing(self):
        for bad in (0, 9, -1, "3", 2.5, True, None):
            with self.subTest(cap=bad):
                path = self.lanes_with_slots([entry("alpha")], {"bmb": bad})
                rc, fake, _out, err = self.up(path, rows_all())
                self.assertEqual(rc, 2, err)
                self.assertIn("'bmb'", err)
                self.assertIn(str(path), err)
                self.assertEqual(fake.calls, [])
                self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")

    def test_a_slots_map_that_is_not_a_map_exits_2(self):
        for bad in (3, ["bmb"], "bmb"):
            with self.subTest(slots=bad):
                path = self.lanes_with_slots([entry("alpha")], bad)
                rc, fake, _out, err = self.up(path, rows_all())
                self.assertEqual(rc, 2, err)
                self.assertIn("'slots'", err)
                self.assertEqual(fake.calls, [])

    def test_mark_and_reap_refuse_the_same_bad_slots_map(self):
        for verb in (["mark", "alpha", "merged"], ["reap"]):
            with self.subTest(verb=verb[0]):
                path = self.lanes_with_slots([entry("alpha")], {"ghost": 3})
                err = io.StringIO()
                with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(deploy.main([verb[0], str(path), *verb[1:]]), 2)
                self.assertIn("'ghost'", err.getvalue())

    def test_hosts_with_a_lanes_file_prints_the_override_and_without_one_prints_the_default(self):
        path = self.lanes_with_slots([], {"bmb": 3})
        rows = rows_all(bmb=host_row(busy=0, free_gb=300))

        def max_column(lanes_arg):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(deploy.main(["hosts", *([str(lanes_arg)] if lanes_arg else [])],
                                             runner=FakeRunner(rows)), 0)
            row = next(l for l in out.getvalue().splitlines() if l.startswith("bmb"))
            return int(row.split()[5]), int(row.split()[6])

        self.assertEqual(max_column(None), (2, 2))
        self.assertEqual(max_column(path), (3, 3))


class PinnedHost(Scratch):
    """Owner, 2026-12-01: the seven-stills task needs big's Xvfb and kept landing on bmb, whose network to big drops
    for an hour at a time; it failed three times."""

    def up(self, path, rows, dry_run=False):
        fake = FakeRunner(rows)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = deploy.main(["up", str(path), *(["--dry-run"] if dry_run else [])], runner=fake)
        return rc, fake, out.getvalue(), err.getvalue()

    def test_a_pinned_entry_waits_for_its_full_host_though_another_is_empty_and_launches_when_it_frees(self):
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"]), bmb=host_row(busy=0),
                        big_mac=host_row(busy=0))
        path = self.lanes([entry("stills", where="big")])
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), set(), out)
        self.assertIn("queued: stills", out)
        self.assertIn("waiting for big: stills", out)
        self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")

        rows["big"] = host_row(busy=deploy.HOSTS["big"] - 1)
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"stills"}, out)
        saved = json.loads(path.read_text())["entries"][0]
        self.assertEqual((saved["state"], saved["host"]), ("launched", "big"))
        self.assertNotIn("waiting for big", out)

    def test_a_pin_beats_a_host_with_more_free_slots(self):
        rows = rows_all(big=host_row(busy=2), bmb=host_row(busy=0), big_mac=host_row(busy=0))
        path = self.lanes([entry("stills", where="big")])
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(json.loads(path.read_text())["entries"][0]["host"], "big", out)

    def test_dry_run_shows_the_pinned_host_and_launches_nothing(self):
        """big is the pin and the worst host here, so a plan that prints it is a plan that read `where`."""
        rows = rows_all(big=host_row(busy=2), bmb=host_row(busy=0), big_mac=host_row(busy=0))
        path = self.lanes([entry("stills", where="big"), entry("other")])
        rc, fake, out, err = self.up(path, rows, dry_run=True)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launches(), [])
        self.assertEqual(out.splitlines()[0], "big stills origin/main", out)
        self.assertEqual(out.splitlines()[1], "bmb other origin/main", out)

    def test_a_dry_run_of_a_pinned_entry_whose_host_is_full_plans_nothing(self):
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"]), bmb=host_row(busy=0),
                        big_mac=host_row(busy=0))
        path = self.lanes([entry("stills", where="big")])
        rc, _fake, out, err = self.up(path, rows, dry_run=True)
        self.assertEqual(rc, 0, err)
        self.assertNotIn("big stills", out)
        self.assertIn("waiting for big: stills", out)

    def test_two_pinned_entries_of_one_host_take_its_slots_in_turn(self):
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"] - 1), bmb=host_row(busy=0),
                        big_mac=host_row(busy=0))
        path = self.lanes([entry("one", where="big"), entry("two", where="big")])
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"one"}, out)
        self.assertIn("waiting for big: two", out)

    def test_a_where_naming_no_fleet_host_exits_2_before_launching_anything(self):
        path = self.lanes([entry("alpha"), entry("stills", where="bigger")])
        err = io.StringIO()
        with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.main(["up", str(path)]), 2)
        self.assertIn("'stills'", err.getvalue())
        self.assertIn("'bigger'", err.getvalue())
        self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")

    def test_a_needs_list_still_gates_a_pinned_entry(self):
        """The pin places the entry; it never releases the gate in front of it, and the pin is where it lands after."""
        rows = rows_all(big=host_row(busy=0), bmb=host_row(busy=0), big_mac=host_row(busy=0))
        path = self.lanes([entry("alpha", where="bmb"), entry("stills", where="big_mac", needs=["alpha"])])
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"alpha"}, out)
        self.assertNotIn("stills", out, "gated on its need, not on its host")
        self.assertEqual(deploy.cmd_mark(str(path), "alpha", "merged"), 0)
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launched_names(), {"stills"}, out)
        self.assertEqual(json.loads(path.read_text())["entries"][1]["host"], "big_mac", out)

    def test_a_pinned_light_entry_goes_to_its_host_even_with_no_slot(self):
        prompt = self.write("review.md", "Review the fleet tools, read-only.\n")
        rows = rows_all(big=host_row(busy=deploy.HOSTS["big"]), bmb=host_row(busy=0))
        path = self.lanes([entry("review", kind="task", issues=[], prompt=str(prompt), light=True,
                                 where="big")])
        rc, fake, out, err = self.up(path, rows)
        self.assertEqual(rc, 0, err)
        self.assertEqual(json.loads(path.read_text())["entries"][0]["host"], "big", out)


class ProbeUnits(Scratch):
    """Director review round 2: `hosts` printed MiB (12523 for big) under a header that says GB."""

    def test_ram_is_reported_in_gb_rounded_down(self):
        probe = "cores 24\nram_total_gb 31\nram_avail_gb 12\nfree_gb 255\nbusy 1\nnames\n"
        row = deploy.parse_probe(probe)
        self.assertEqual((row["ram_total_gb"], row["ram_avail_gb"]), (31, 12))
        self.assertLess(row["ram_avail_gb"], 16, "a 12.2 GiB answer must not read 12523")

    def test_the_probe_script_divides_mib_down_to_gb(self):
        fake = FakeRunner(rows_all(big=host_row(ram_total_gb=31, ram_avail_gb=12)))
        probe = deploy.probe_host("big", fake)
        self.assertEqual((probe["ram_total_gb"], probe["ram_avail_gb"]), (31, 12))
        script = fake.calls[0][1]
        # Linux kB -> GB and macOS bytes -> GB, both rounded down; the MiB step a "12.2 GiB" answer used is gone.
        self.assertIn("/1048576", script)
        self.assertIn("/1073741824", script)
        self.assertNotIn("/1024)'", script)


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


class NeedsLanded(Scratch):
    """UX-01 follow-up, seen 2026-12-01: task `uxdocksmove` needed lane `uxdocks`, which was merged and then reaped to
    free disk, and `up` listed `uxdocksmove` as queued on every call because a reaped lane read as not done."""

    def test_an_entry_whose_need_was_a_lane_reaped_after_its_merge_launches(self):
        prompt = self.write("move.md", "Move the docks contract.\n")
        path = self.lanes([entry("uxdocks", state="reaped", host="big"),
                           entry("uxdocksmove", kind="task", issues=[], prompt=str(prompt), needs=["uxdocks"])])
        fake = FakeRunner(rows_all())
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        self.assertEqual(fake.launched_names(), {"uxdocksmove"})

    def test_a_need_on_a_lane_that_never_merged_does_not_launch(self):
        for state in ("queued", "launched", "finished", "stopped"):
            with self.subTest(state=state):
                path = self.lanes([entry("uxdocks", state=state), entry("uxdocksmove", needs=["uxdocks"])])
                fake = FakeRunner(rows_all())
                self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
                self.assertNotIn("uxdocksmove", fake.launched_names(), state)

    def test_an_entry_whose_need_was_a_reaped_task_launches(self):
        path = self.lanes([entry("review", kind="task", issues=[], state="reaped", host="bmb"),
                           entry("beta", needs=["review"])])
        fake = FakeRunner(rows_all())
        self.assertEqual(deploy.cmd_up(str(path), runner=fake), 0)
        self.assertEqual(fake.launched_names(), {"beta"})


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

    def test_reap_asks_the_same_landed_rule_as_up(self):
        """A reaped entry is landed for a need, and a second `reap` must not reap it again."""
        spent = entry("alpha", state="reaped", host="big")
        review = entry("review", kind="task", issues=[], state="finished", host="bmb")
        path = self.lanes([spent, review])
        fake = FakeRunner(rows_all())
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.cmd_reap(str(path), runner=fake), 0)
        states = [e["state"] for e in json.loads(path.read_text())["entries"]]
        self.assertEqual(states, ["reaped", "reaped"])
        scripts = [c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1]]
        self.assertEqual(len(scripts), 1, "a reaped entry has nothing left to take off its host")
        self.assertIn("fleet-review", scripts[0])

    def test_a_not_found_hc_rm_lets_the_reap_finish_and_another_error_stops_it(self):
        """The 2026-12-02 `uxscopetwo`/`uxpie` stop: a finished lane's terminal is gone, and `hc rm` says `not_found`."""
        path = self.lanes([entry("alpha", state="merged", host="big"), entry("beta", state="merged", host="big")])
        fake = FakeRunner(rows_all(), rm_error="not_found")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.cmd_reap(str(path), runner=fake), 0)
        states = [e["state"] for e in json.loads(path.read_text())["entries"]]
        self.assertEqual(states, ["reaped", "reaped"])
        scripts = [c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1]]
        self.assertEqual(len(scripts), 2)

        path = self.lanes([entry("gamma", state="merged", host="big"), entry("delta", state="merged", host="big")])
        fake = FakeRunner(rows_all(), rm_error="timeout")
        err = io.StringIO()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(err), \
                self.assertRaises(SystemExit):
            deploy.cmd_reap(str(path), runner=fake)
        self.assertIn("reap of 'gamma' on big stopped", err.getvalue())
        self.assertIn("timeout", err.getvalue())
        states = [e["state"] for e in json.loads(path.read_text())["entries"]]
        self.assertEqual(states, ["merged", "merged"])
        self.assertFalse([c for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1]])


class DryRunSpreads(Scratch):
    def test_a_dry_run_places_entries_as_the_real_run_does(self):
        """Director review #735: a dry run consumed no slot, so every entry printed the host that had the most free."""
        names = ["alpha", "beta", "gamma"]
        planned = self.lanes([entry(n) for n in names])
        real = self.lanes([entry(n) for n in names])
        rows = rows_all(big=host_row(busy=0), bmb=host_row(busy=0), big_mac=host_row(busy=0))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(deploy.cmd_up(str(planned), runner=FakeRunner(rows), dry_run=True), 0)
        plan = [line.split()[0] for line in out.getvalue().splitlines() if line]
        fake = FakeRunner(rows)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(deploy.cmd_up(str(real), runner=fake), 0)
        went = [c[2] for c in fake.calls if c[0][0] == "ssh" and "MemAvailable" in (c[1] or "")]
        self.assertEqual(len(went), 3)
        launched = [e["host"] for e in json.loads(real.read_text())["entries"]]
        self.assertEqual(plan, launched)


class ReapPatterns(Scratch):
    """The reap script's file move, run for real against a scratch /tmp/fleet and the names it must not take."""

    def moved(self, record: dict, files: list[str]) -> list[str]:
        fake = FakeRunner(rows_all())
        deploy.reap_remote(record, fake, "big")
        script = next(c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1])
        fleet = self.dir / "fleet"
        fleet.mkdir(exist_ok=True)
        for name in files:
            (fleet / name).write_text("x\n")
        block = "\n".join(line for line in script.splitlines()
                          if ("shopt -s nullglob" in line) or line.startswith("for f in ") or "done" == line.strip()
                          or "mkdir -p" in line or "[ -e \"$f\" ]" in line)
        block = block.replace("/tmp/fleet", str(fleet))
        subprocess.run(["bash", "-c", block], check=True)
        return sorted(p.name for p in (fleet / "done").iterdir())

    def test_reaping_ab_leaves_a_longer_entry_s_files_alone(self):
        """Director review #735: `brief-<name>*` also took `abc`'s files when `ab` was reaped."""
        record = entry("ab", state="merged", host="big")
        moved = self.moved(record, ["brief-ab.md", "result-ab.md", "brief-abc.md", "result-abc.md",
                                    "predone-ab.log", "job-ab.sh", "job-ab.log"])
        self.assertEqual(moved, ["brief-ab.md", "job-ab.log", "job-ab.sh", "predone-ab.log", "result-ab.md"])

    def test_reaping_a_job_removes_its_job_worktree_and_no_branch(self):
        """Director review #735: a job's worktree is `<repo>-job-<name>`, and it has no branch to delete."""
        fake = FakeRunner(rows_all())
        deploy.reap_remote(entry("beta", kind="job", state="finished", host="big"), fake, "big")
        script = next(c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1])
        self.assertIn("worktrees/bevy_dark_factory-job-beta", script)
        self.assertNotIn("bevy_dark_factory-fleet-beta", script)
        self.assertNotIn("branch -D", script)

    def test_reaping_a_lane_still_removes_its_lane_worktree_and_its_branch(self):
        fake = FakeRunner(rows_all())
        deploy.reap_remote(entry("alpha", state="merged", host="big"), fake, "big")
        script = next(c[1] for c in fake.calls if c[0][0] == "ssh" and c[1] and "worktree remove" in c[1])
        self.assertIn("worktrees/bevy_dark_factory-fleet-alpha", script)
        self.assertIn("branch -D fleet/alpha", script)


class ReapEndsTheHerdrView(Scratch):
    """Director review round 2: a reaped worker stayed live in the Herdr app (`wprobe` on big)."""

    def reap(self, record, **fake_over):
        path = self.lanes([record])
        fake = FakeRunner(rows_all(), **fake_over)
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
            rc = deploy.main(["reap", str(path)], runner=fake)
        return rc, fake, err.getvalue(), json.loads(path.read_text())["entries"][0]["state"]

    def order(self, fake, needles):
        """The index of the first call whose argv matches each needle; -1 means never called."""
        seen = []
        for argv, _stdin, _env, _cwd in fake.calls:
            joined = " ".join(argv)
            for i, needle in enumerate(needles):
                if i not in seen and needle in joined:
                    seen.append(i)
        return seen

    def test_a_lane_s_tab_is_closed_before_its_viewer_terminal_is_removed(self):
        record = entry("probe", state="merged", host="big")
        rc, fake, err, state = self.reap(record)
        self.assertEqual(rc, 0, err)
        self.assertEqual(state, "reaped")
        got = self.order(fake, ["herdr --machine big agent get wprobe", "herdr --machine big tab close tab-wprobe",
                                "hc rm big/wprobe"])
        self.assertEqual(got, [0, 1, 2], [c[0] for c in fake.calls])

    def test_a_live_viewer_terminal_is_killed_and_then_removed(self):
        record = entry("probe", state="merged", host="big")
        rc, fake, err, _state = self.reap(record, live={"big/wprobe"})
        self.assertEqual(rc, 0, err)
        joined = [" ".join(c[0]) for c in fake.calls]
        self.assertIn("hc kill big/wprobe", joined)
        self.assertGreater(joined.index("hc kill big/wprobe"), joined.index("hc rm big/wprobe"))

    def test_a_job_ends_only_its_terminal_and_has_no_tab(self):
        record = entry("beta", kind="job", state="finished", host="big")
        rc, fake, err, state = self.reap(record)
        self.assertEqual(rc, 0, err)
        self.assertEqual(state, "reaped")
        joined = [" ".join(c[0]) for c in fake.calls]
        self.assertFalse([j for j in joined if "agent get" in j or "tab close" in j], joined)
        self.assertIn("hc rm big/jbeta", joined)

    def test_an_agent_herdr_no_longer_knows_is_not_an_error(self):
        record = entry("probe", state="merged", host="big")
        rc, fake, err, state = self.reap(record, agent_gone=True)
        self.assertEqual(rc, 0, err)
        self.assertEqual(state, "reaped")

    def test_a_failed_tab_close_stops_the_reap_and_leaves_the_state(self):
        record = entry("probe", state="merged", host="big")
        rc, fake, err, state = self.reap(record, fail_close=True)
        self.assertEqual(rc, 1, err)
        self.assertIn("big", err)
        self.assertIn("tab close", err)
        self.assertIn("probe", err)
        self.assertEqual(state, "merged")

    def test_a_terminal_that_stays_live_stops_the_reap_and_leaves_the_state(self):
        record = entry("probe", state="merged", host="big")
        rc, fake, err, state = self.reap(record, live={"big/wprobe"}, fail_kill=True)
        self.assertEqual(rc, 1, err)
        self.assertIn("hc", err)
        self.assertEqual(state, "merged")


class ExtraParagraph(Scratch):
    def test_a_rule_after_an_extra_without_a_trailing_newline_starts_its_own_paragraph(self):
        """Director review #735: `text + rule` glued the rule to the extra file's last line."""
        extra = self.write("extra.md", "Read the README first.")
        self.state.mkdir(parents=True)
        record = entry("alpha", extra=str(extra))
        text = deploy.write_extra(record, "big").read_text()
        self.assertTrue(text.startswith("Read the README first.\n\nRun every cargo"), text[:120])
        self.assertIn("\n\n", text)


class Label(Scratch):
    """Director review round 3: `gh label list` prints 30 of the editor's 51, so `worker:fleet` read as missing."""

    def up(self, entries, **fake_over):
        path = self.lanes(entries)
        fake = FakeRunner(rows_all(), **fake_over)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = deploy.main(["up", str(path)], runner=fake)
        return rc, fake, out.getvalue(), err.getvalue(), json.loads(path.read_text())

    def gh_calls(self, fake, verb, noun):
        return [" ".join(c[0]) for c in fake.calls if c[0][:3] == ["gh", verb, noun]]

    def test_the_label_is_made_with_one_idempotent_call_and_never_listed(self):
        rc, fake, _out, err, _doc = self.up([entry("alpha")])
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.gh_calls(fake, "label", "list"), [], "a short label list hides the fleet label")
        creates = self.gh_calls(fake, "label", "create")
        self.assertEqual(len(creates), 1, creates)
        self.assertIn(f"gh label create worker:fleet -R {EDITOR} --color 0E8A16 "
                      "--description claimed by a fleet worker --force", creates[0])

    def test_a_second_lane_of_one_repository_does_not_make_the_label_again(self):
        rc, fake, _out, err, _doc = self.up([entry("alpha"), entry("beta")])
        self.assertEqual(rc, 0, err)
        creates = self.gh_calls(fake, "label", "create")
        self.assertEqual(len(creates), 1, creates)
        self.assertEqual(len(self.gh_calls(fake, "issue", "edit")), 2)

    def test_a_failed_label_stops_with_its_message_naming_the_repository(self):
        rc, fake, _out, err, _doc = self.up([entry("alpha")], fail_label=True)
        self.assertEqual(rc, 1, err)
        self.assertIn(EDITOR, err)
        self.assertIn("403", err)


class LaunchedIsSaved(Scratch):
    """Director review round 3: the launch succeeded, the label step failed, and the lanes file still said `queued`."""

    def test_a_failed_claim_leaves_the_entry_saved_as_launched_with_its_host(self):
        path = self.lanes([entry("alpha", issues=["735"])])
        fake = FakeRunner(rows_all(), fail_issue_edit=True)
        err = io.StringIO()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(err):
            rc = deploy.main(["up", str(path)], runner=fake)
        self.assertEqual(rc, 1, err.getvalue())
        self.assertIn("launched alpha on big, but labelling issue 735 failed", err.getvalue())
        self.assertIn("issue 735 not found", err.getvalue())
        saved = json.loads(path.read_text())["entries"][0]
        self.assertEqual((saved["state"], saved["host"]), ("launched", "big"))
        self.assertTrue(saved["launched_at"])
        roster = (deploy.STATE_DIR / "roster.txt").read_text()
        self.assertIn("big alpha", roster)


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


class CrossRepoIssue(Scratch):
    """Director review #735: another repository's issue read `## Issue #32:` and lost the repository it came from."""

    def gh_stub(self) -> Path:
        stub = self.dir / "stub-bin"
        stub.mkdir()
        script = stub / "gh"
        script.write_text(
            "#!/bin/bash\n"
            "# gh issue view <n> -R <repo> --json number,title,body\n"
            "printf '{\"number\": %s, \"title\": \"a title from %s\", \"body\": \"b\"}\\n' \"$3\" \"$5\"\n")
        script.chmod(0o755)
        return stub

    def test_a_cross_repo_issue_heading_names_its_repository(self):
        out = self.dir / "brief.md"
        env = dict(os.environ, PATH=f"{self.gh_stub()}:{os.environ['PATH']}")
        proc = subprocess.run([sys.executable, str(HERE / "brief.py"), "735", "dark-incorporated/bevy_siren#32",
                               "--cluster", "uxprobe", "--branch", "fleet/uxprobe",
                               "--worktree", str(self.dir / "wt"), "--host", "big", "--out", str(out)],
                              capture_output=True, text=True, env=env)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        text = out.read_text()
        self.assertIn("## Issue dark-incorporated/bevy_siren#32: a title from dark-incorporated/bevy_siren", text)
        self.assertIn("## Issue #735: a title from dark-incorporated/bevy_dark_factory", text)
        self.assertIn("issues #735, dark-incorporated/bevy_siren#32", text)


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


class OneHostList(unittest.TestCase):
    """Director review round 2: launch.sh kept a second copy of the hosts deploy.py already lists."""

    def test_launch_sh_keeps_no_list_of_the_fleet_s_hosts(self):
        text = (HERE / "launch.sh").read_text()
        self.assertNotIn("big|bmb|big_mac", text)
        self.assertNotIn("unknown host:", text)

    def test_the_cluster_name_check_is_kept(self):
        env = dict(os.environ, FLEET_DEPLOY="1")
        proc = subprocess.run(["bash", str(HERE / "launch.sh"), "big", "BadCase", "origin/main", "/dev/null"],
                              capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(proc.returncode, 2, proc.stdout + proc.stderr)
        self.assertIn("cluster must be lower-case letters only", proc.stderr)


class JobLaunch(unittest.TestCase):
    """Director review #735 items 5 and 6: the job's command is a file on the host, and the marker is written there."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix=f"joblaunch-{self._testMethodName}-{os.getpid()}-"))
        self.addCleanup(shutil.rmtree, self.dir, ignore_errors=True)
        self.bin = self.dir / "bin"
        self.bin.mkdir()
        self.rec = self.dir / "calls.txt"
        self.copied = self.dir / "copied"
        self.copied.mkdir()
        self.rec.touch()
        self.stub("ssh", """#!/bin/bash
{ printf 'ssh'; for a in "$@"; do printf ' %s' "$a"; done; printf '\n'; } >> "$REC"
if [ "${2:-}" = "printf %s \"$HOME\"" ]; then printf /home/stub; fi
if [ "${2:-}" = "bash" ]; then cat >> "$REC.stdin"; fi
exit 0
""")
        self.stub("scp", """#!/bin/bash
{ printf 'scp'; for a in "$@"; do printf ' %s' "$a"; done; printf '\n'; } >> "$REC"
cp "$2" "$COPIED/$(basename "$3")"
exit 0
""")
        self.stub("hc", """#!/bin/bash
{ printf 'hc'; for a in "$@"; do printf ' %s' "$a"; done; printf '\n'; } >> "$REC"
exit 0
""")

    def stub(self, name, text):
        path = self.bin / name
        path.write_text(text)
        path.chmod(0o755)

    def launch(self, host):
        cmd = self.dir / "cmd.sh"
        cmd.write_text("echo 'a quoted command' >> /tmp/fleet/job-uxprobe.log\n")
        env = dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}", FLEET_DEPLOY="1",
                   FLEET_REPO=EDITOR, FLEET_HOST_SLOTS="3", FLEET_LIGHT="0",
                   REC=str(self.rec), COPIED=str(self.copied))
        proc = subprocess.run(["bash", str(HERE / "launch.sh"), "--job", host, "uxprobe", "origin/main", str(cmd)],
                              capture_output=True, text=True, env=env, timeout=60)
        return proc, cmd.read_text()

    def test_the_marker_is_written_on_the_host_and_never_locally(self):
        proc, _text = self.launch("bmb")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        calls = self.rec.read_text()
        self.assertIn("ssh bmb printf '%s\\n' uxprobe > /tmp/fleet/brief-uxprobe.md", calls)
        # The marker is only ever an ssh command: no local write and no scp carried a brief- file.
        self.assertFalse([line for line in calls.splitlines()
                          if line.startswith("scp") and "brief-" in line], calls)

    def test_the_command_travels_as_a_file_and_runs_from_it(self):
        proc, text = self.launch("bmb")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual((self.copied / "job-uxprobe.sh").read_text(), text)
        hc = next(line for line in self.rec.read_text().splitlines() if line.startswith("hc run"))
        self.assertIn("bash /tmp/fleet/job-uxprobe.sh", hc)
        self.assertIn("CARGO_BUILD_JOBS=8", hc)

    def test_on_big_the_job_runs_under_the_lock_and_the_ram_cap(self):
        proc, _text = self.launch("big")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        hc = next(line for line in self.rec.read_text().splitlines() if line.startswith("hc run"))
        self.assertIn("flock -s /tmp/fleet/big-heavy.lock gpu-tenant capped --who ux-uxprobe@big --mem 12G -- "
                      "bash /tmp/fleet/job-uxprobe.sh", hc)


class WorkerModel(Scratch):
    """An entry names its own worker model; the default is `deploy.MODEL`, Sonnet 5.5."""

    DEEPSEEK = "ollama-cloud/deepseek-v4.1-flash:1017"

    def up(self, path):
        fake = FakeRunner(rows_all())
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = deploy.main(["up", str(path)], runner=fake)
        return rc, fake, err.getvalue()

    def test_an_entry_with_a_model_is_launched_with_it(self):
        rc, fake, err = self.up(self.lanes([entry("alpha", model=self.DEEPSEEK)]))
        self.assertEqual(rc, 0, err)
        self.assertEqual(fake.launches()[0][2]["FLEET_MODEL"], self.DEEPSEEK)

    def test_an_entry_with_no_model_or_a_null_one_is_launched_with_the_default_which_is_sonnet(self):
        self.assertEqual(deploy.MODEL, "anthropic/claude-sonnet-5-5")
        for over in ({}, {"model": None}):
            with self.subTest(over=over):
                rc, fake, err = self.up(self.lanes([entry("alpha", **over)]))
                self.assertEqual(rc, 0, err)
                self.assertEqual(fake.launches()[0][2]["FLEET_MODEL"], deploy.MODEL)

    def test_a_model_that_is_not_a_non_empty_string_exits_2_naming_the_entry_and_launches_nothing(self):
        for bad in ("", 3, ["ollama-cloud/x"], True, {}):
            with self.subTest(model=bad):
                path = self.lanes([entry("alpha"), entry("beta", model=bad)])
                rc, fake, err = self.up(path)
                self.assertEqual(rc, 2, err)
                self.assertIn("'beta'", err)
                self.assertIn(repr(bad), err)
                self.assertIn(str(path), err)
                self.assertEqual(fake.calls, [], "a refused file must not even probe a host")
                self.assertEqual(json.loads(path.read_text())["entries"][0]["state"], "queued")

    def test_two_entries_of_one_file_are_launched_with_their_own_models(self):
        path = self.lanes([entry("alpha", model=self.DEEPSEEK), entry("beta")])
        rc, fake, err = self.up(path)
        self.assertEqual(rc, 0, err)
        by_name = {argv[2]: env["FLEET_MODEL"] for argv, _stdin, env, _cwd in fake.launches()}
        self.assertEqual(by_name, {"alpha": self.DEEPSEEK, "beta": deploy.MODEL})


if __name__ == "__main__":
    unittest.main()
