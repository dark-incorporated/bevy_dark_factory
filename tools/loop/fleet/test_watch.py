#!/usr/bin/env python3
"""UX-01: `watch.sh` reports a fleet worker whose herdr agent no longer exists, and never marks a lane dead for a
network failure.

On 2026-12-01 big's herdr session restarted and three workers lost their agents with hours of uncommitted work; for
three hours and twenty minutes the watcher said nothing, because `agent get` answering `agent_not_found` left the
revision empty and the unchanged-poll counter reset every poll. These tests pin the three answers apart:

- `result.agent.revision` keeps its counter, and `STALL` still prints at `STALL_POLLS` unchanged revisions;
- `error.code == "agent_not_found"` counts, and `DEAD` prints at `GONE_POLLS` of them;
- no JSON object at all (ssh or herdr unreachable, a timeout, empty output) moves no counter and prints nothing.

No network, no host: a fake `herdr` and a fake `ssh` sit first on PATH, so the watcher's only two ways out of this
machine are answered here. A run the test must inspect mid-flight ends its answers with HANG, which holds the watcher
at that poll, so every counter is read at a poll boundary instead of in a race with the next one.

    python3 -m unittest tools/loop/fleet/test_watch.py
"""

import json
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
WATCH = HERE / "watch.sh"

# The two answers a herdr can make about an agent, and one that is not an answer at all.
GONE = json.dumps({"error": {"code": "agent_not_found", "message": "no such agent wuxkit"}})
GOOD = json.dumps({"result": {"agent": {"revision": "r7", "status": "running"}}})
TIMEOUT_LINE = "ssh: connect to host big port 22: Operation timed out"
# The fake herdr's two control answers: no output at all, and no output while it holds the watcher at that poll.
SILENT = "SILENT"
HANG = "HANG"

# A fake `herdr`: the nth call prints the nth answer of $FAKE_ANSWERS, the last answer repeating after it. SILENT
# prints nothing at all, which is what a call that never reached its host looks like from here; HANG touches
# $FAKE_HANG and waits for $FAKE_RELEASE, which holds the watcher at that poll. Bash, not python3: a poll starts this
# once, and an interpreter start is half of a short poll's cost.
FAKE_HERDR = r'''#!/bin/bash
printf '%s\n' "$*" >>"$FAKE_CALLS"
n=0; [ -f "$FAKE_CALLS.n" ] && read -r n <"$FAKE_CALLS.n"
n=$((n + 1)); printf '%s\n' "$n" >"$FAKE_CALLS.n"
i=0; line=""; last=""
while IFS= read -r candidate; do
  i=$((i + 1)); last=$candidate
  [ "$i" -lt "$n" ] || { line=$candidate; break; }
done <"$FAKE_ANSWERS"
[ -n "$line" ] || line=$last
case "$line" in
SILENT) ;;
HANG) : >"$FAKE_HANG"; while [ ! -f "$FAKE_RELEASE" ]; do /bin/sleep 0.01; done ;;
*) printf '%s' "$line" ;;
esac
'''

# A fake `ssh`: it answers the one call the watcher makes, `grep -hE '^(FLEET-ISSUE|FLEET-RESULT)' <path>`, out of the
# local file that stands for the host's.
FAKE_SSH = r'''#!/bin/bash
printf '%s\n' "$*" >>"$FAKE_SSH_CALLS"
cmd=${!#}
cmd=${cmd% 2>/dev/null}
path=${cmd##* }
grep -hE '^(FLEET-ISSUE|FLEET-RESULT)' "$path" 2>/dev/null
'''

# A fake `sleep`: the watcher's poll cadence is not what these tests measure, and on a loaded host a `sleep 0.1`
# takes three times that, which alone is more than this file may spend. Nothing else calls a sleep.
FAKE_SLEEP = """#!/bin/bash
exit 0
"""

DEADLINE_S = 10.0


class WatchTest(unittest.TestCase):
    """One roster line, `big uxkit`, and whatever the two fakes answer it."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for name, body in (("herdr", FAKE_HERDR), ("ssh", FAKE_SSH), ("sleep", FAKE_SLEEP)):
            path = self.bin / name
            path.write_text(body)
            path.chmod(0o755)
        self.mgr = self.root / "mgr"
        self.mgr.mkdir()
        self.results = self.root / "results"
        self.results.mkdir()
        (self.mgr / "roster.txt").write_text("big uxkit\n")
        (self.results / "result-uxkit.md").write_text("")
        self.answers = self.root / "answers"
        self.calls = self.root / "calls"
        self.ssh_calls = self.root / "ssh-calls"
        self.hang = self.root / "hang"
        self.release = self.root / "release"
        self.revs = self.mgr / "revs"
        self.rev_file = self.revs / "big-uxkit"
        self.gone_file = self.revs / "big-uxkit.gone"
        self.proc = None

    def tearDown(self):
        if self.proc is not None and self.proc.poll() is None:
            self.release.touch()
            self.proc.terminate()
            self.proc.communicate(timeout=DEADLINE_S)
        self._tmp.cleanup()

    def env(self):
        env = dict(os.environ)
        env.update({
            "PATH": "%s:%s" % (self.bin, env.get("PATH", "")),
            "MGR": str(self.mgr),
            "RESULTS": str(self.results),
            "REMOTE_RESULTS": str(self.results),
            "POLL_S": "0.02",
            "FAKE_ANSWERS": str(self.answers),
            "FAKE_CALLS": str(self.calls),
            "FAKE_SSH_CALLS": str(self.ssh_calls),
            "FAKE_HANG": str(self.hang),
            "FAKE_RELEASE": str(self.release),
        })
        return env

    def count(self, path):
        try:
            return len(path.read_text(errors="replace").splitlines())
        except FileNotFoundError:
            return 0

    def start(self, answers):
        """Write the answers and start the watcher; every earlier poll must be over before a test looks."""
        self.answers.write_text("\n".join(answers) + "\n")
        self.proc = subprocess.Popen(["bash", str(WATCH)], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     text=True, env=self.env())

    def wait_for(self, predicate, why):
        """Poll `predicate` until it is true, bounded: a watcher that never gets there fails instead of hanging."""
        limit = time.monotonic() + DEADLINE_S
        while not predicate():
            self.assertIsNone(self.proc.poll(), "watch.sh exited before {}".format(why))
            self.assertLess(time.monotonic(), limit, "watch.sh never got to {}".format(why))
            time.sleep(0.01)

    def hold(self):
        """Wait until the watcher is held at a HANG answer: every poll before it has returned."""
        self.wait_for(self.hang.exists, "its HANG poll")

    def stop(self):
        """Release the held poll, stop the watcher, and return what it printed."""
        self.release.touch()
        self.proc.terminate()
        out, _ = self.proc.communicate(timeout=DEADLINE_S)
        self.proc = None
        return out

    def finish(self):
        """Let the watcher finish by itself, which these answers must make it do; returns (exit code, stdout)."""
        out, _ = self.proc.communicate(timeout=DEADLINE_S)
        code = self.proc.returncode
        self.proc = None
        return code, out

    def test_three_agent_not_found_polls_report_the_lane_dead(self):
        self.start([GONE])
        code, out = self.finish()
        self.assertEqual(out, "DEAD big uxkit\n")
        self.assertEqual(code, 0)
        # Three polls, not two and not four: GONE_POLLS is the threshold this asks about.
        self.assertEqual(self.count(self.calls), 3)

    def test_two_agent_not_found_answers_then_a_revision_are_not_dead(self):
        self.start([GONE, GONE, GOOD, HANG])
        self.hold()
        self.assertEqual((self.gone_file).read_text().strip(), "0")
        self.assertEqual(self.rev_file.read_text().split(), ["r7", "0"])
        self.assertEqual(self.stop(), "")

    def test_an_unreachable_host_moves_no_counter_and_prints_nothing(self):
        self.start([SILENT] * 5 + [TIMEOUT_LINE] * 4 + [HANG])
        self.hold()
        self.assertEqual(self.count(self.calls), 10)
        self.assertEqual(sorted(path.name for path in self.revs.iterdir()), [])
        self.assertEqual(self.stop(), "")

    def test_a_json_error_that_is_not_agent_not_found_is_not_death(self):
        # Another herdr error (a permission, a protocol change) is a host that could not be asked, not a lane to bury.
        other = json.dumps({"error": {"code": "unknown_machine", "message": "no such machine big"}})
        self.start([other] * 3 + [HANG])
        self.hold()
        self.assertEqual(self.count(self.calls), 4)
        self.assertEqual(sorted(path.name for path in self.revs.iterdir()), [])
        self.assertEqual(self.stop(), "")

    def test_an_agent_seen_again_starts_its_stall_count_over(self):
        # A herdr restart hands the new agent the revision the old one had, so a run recorded before the
        # agent_not_found answer must not carry into it: three unchanged polls, one gone answer, one good one.
        # Carried over, the count would read four; it reads zero.
        self.revs.mkdir()
        self.rev_file.write_text("r7 3\n")
        self.start([GONE, GOOD, HANG])
        self.hold()
        self.assertEqual(self.rev_file.read_text().split(), ["r7", "0"])
        self.assertEqual(self.gone_file.read_text().strip(), "0")
        self.assertEqual(self.stop(), "")

    def test_six_unchanged_revisions_report_the_lane_stalled(self):
        # Four unchanged polls already recorded, then two more of the same revision: the sixth prints STALL, the
        # threshold the real run uses. (Two polls rather than seven keeps the whole file inside its ten seconds.)
        self.revs.mkdir()
        self.rev_file.write_text("r7 4\n")
        self.start([GOOD])
        code, out = self.finish()
        self.assertEqual(out, "STALL big uxkit\n")
        self.assertEqual(code, 0)
        # Two polls reach the sixth unchanged one, and not a third.
        self.assertEqual(self.count(self.calls), 2)

    def test_a_fleet_result_suppresses_every_line(self):
        # Both kinds of line, ISSUE first: the suppression reads the whole block, not only its first line.
        (self.results / "result-uxkit.md").write_text("FLEET-ISSUE 1 DONE abc\nFLEET-RESULT uxkit FINISHED abc\n")
        (self.mgr / "seen.txt").write_text("big uxkit FLEET-ISSUE 1 DONE abc\n"
                                           "big uxkit FLEET-RESULT uxkit FINISHED abc\n")
        self.start([HANG])
        self.wait_for(lambda: self.count(self.ssh_calls) >= 2, "two polls of a reported worker")
        self.assertEqual(self.count(self.calls), 0)
        self.assertEqual(sorted(path.name for path in self.revs.iterdir()) if self.revs.exists() else [], [])
        self.assertEqual(self.stop(), "")

    def test_a_result_only_line_is_seen_in_a_multi_line_block(self):
        # The other side of the same question: an unseen FLEET-RESULT below a seen FLEET-ISSUE is still news.
        (self.results / "result-uxkit.md").write_text("FLEET-ISSUE 1 DONE abc\nFLEET-RESULT uxkit FINISHED abc\n")
        (self.mgr / "seen.txt").write_text("big uxkit FLEET-ISSUE 1 DONE abc\n")
        self.start([HANG])
        code, out = self.finish()
        self.assertEqual(out, "big uxkit FLEET-RESULT uxkit FINISHED abc\n")
        self.assertEqual(code, 0)

    def test_an_unseen_result_line_is_printed(self):
        (self.results / "result-uxkit.md").write_text("FLEET-RESULT uxkit FINISHED abc\n")
        self.start([HANG])
        code, out = self.finish()
        self.assertEqual(out, "big uxkit FLEET-RESULT uxkit FINISHED abc\n")
        self.assertEqual(code, 0)


if __name__ == "__main__":
    unittest.main()
