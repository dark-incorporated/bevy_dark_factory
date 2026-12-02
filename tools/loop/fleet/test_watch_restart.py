#!/usr/bin/env python3
"""`watch.sh` is restarted after every line it prints, and a lane whose agent is gone still reaches DEAD.

On 2026-12-02 at 12:35:48 `systemd-oomd` killed big's herdr service; three lanes lost their agents, `herdr agent get`
answered `agent_not_found` for each for ninety minutes, and the watcher, running and restarted after every line it
printed, never printed `DEAD`. The cause: STALL and DEAD were printed but never recorded, and their counters stayed
at the threshold, so the first stalled lane in the roster printed STALL again at the top of every pass and exited
before the pass reached the lanes after it. The gone lanes' `.gone` counters never moved. A line the watcher has
printed must not be printed again by the next start before the lanes behind it have been polled.

No network, no host: a fake `herdr` and a fake `ssh` sit first on PATH. The fake herdr answers per lane the way the
real one does: a JSON agent on stdout for a live lane, and for a gone one `{"error":{"code":"agent_not_found",..}}` on
stdout with exit status 1. Real `sleep`, `POLL_S=1`, `GONE_POLLS=3`.

    python3 -m unittest tools/loop/fleet/test_watch_restart.py
"""

import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
WATCH = HERE / "watch.sh"

POLL_S = "1"
GONE_POLLS = "3"
STALL_POLLS = "2"
DEADLINE_S = 15.0
# One start of the watcher may not run longer than this; it prints at the latest after GONE_POLLS polls.
START_LIMIT_S = 12.0

# The fake herdr: `herdr --machine <host> agent get w<lane>`; $FAKE_LANES/<lane> says "gone", "stuck" (one revision
# for ever) or "live" (a revision that moves on every call).
FAKE_HERDR = r'''#!/bin/bash
lane=${!#}; lane=${lane#w}
mode=$(cat "$FAKE_LANES/$lane")
case "$mode" in
gone)
  printf '%s\n' '{"error":{"code":"agent_not_found","message":"agent target w'"$lane"' not found"},"id":"cli:agent:get"}'
  exit 1 ;;
stuck) printf '%s\n' '{"result":{"agent":{"revision":"r-frozen","status":"running"}}}' ;;
live)
  n=0; [ -f "$FAKE_LANES/$lane.n" ] && read -r n <"$FAKE_LANES/$lane.n"
  n=$((n + 1)); printf '%s\n' "$n" >"$FAKE_LANES/$lane.n"
  printf '{"result":{"agent":{"revision":"r-%s","status":"running"}}}\n' "$n" ;;
esac
'''

# The fake ssh answers the one call the watcher makes, the grep of a result file, out of the local file.
FAKE_SSH = r'''#!/bin/bash
cmd=${!#}
cmd=${cmd% 2>/dev/null}
path=${cmd##* }
grep -hE '^(FLEET-ISSUE|FLEET-RESULT)' "$path" 2>/dev/null
'''


class WatchRestartTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for name, body in (("herdr", FAKE_HERDR), ("ssh", FAKE_SSH)):
            path = self.bin / name
            path.write_text(body)
            path.chmod(0o755)
        self.mgr = self.root / "mgr"
        self.mgr.mkdir()
        self.results = self.root / "results"
        self.results.mkdir()
        self.lanes = self.root / "lanes"
        self.lanes.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def lane(self, name, mode, result=None):
        (self.lanes / name).write_text(mode)
        if result is not None:
            (self.results / ("result-%s.md" % name)).write_text(result)

    def roster(self, *names):
        (self.mgr / "roster.txt").write_text("".join("big %s\n" % name for name in names))

    def run_until(self, wanted):
        """Start the watcher again after every line it prints, as the manager does, until it prints every line of
        `wanted` or the deadline passes; returns every line printed, in order."""
        env = dict(os.environ)
        env.update({
            "PATH": "%s:%s" % (self.bin, env.get("PATH", "")),
            "MGR": str(self.mgr),
            "RESULTS": str(self.results),
            "REMOTE_RESULTS": str(self.results),
            "FAKE_LANES": str(self.lanes),
            "POLL_S": POLL_S,
            "GONE_POLLS": GONE_POLLS,
            "STALL_POLLS": STALL_POLLS,
        })
        printed = []
        limit = time.monotonic() + DEADLINE_S
        while not all(line in printed for line in wanted):
            left = limit - time.monotonic()
            self.assertGreater(left, 0, "no %s within %ss; printed %r" % (wanted, DEADLINE_S, printed))
            proc = subprocess.run(["bash", str(WATCH)], capture_output=True, text=True, env=env,
                                  timeout=min(left, START_LIMIT_S) + 1)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            printed.extend(proc.stdout.splitlines())
        return printed

    def test_a_gone_lane_behind_a_stalled_lane_and_an_event_is_reported_dead(self):
        # Lane one never moves, lane two reports an issue, lane three has no result file and no agent. The stalled
        # lane prints STALL and the issue is printed once; between those lines the watcher starts again.
        self.lane("stuckkit", "stuck", result="")
        self.lane("issuekit", "live", result="FLEET-ISSUE issuekit blocked on a question\n")
        self.lane("deadkit", "gone")
        self.roster("stuckkit", "issuekit", "deadkit")
        printed = self.run_until(["DEAD big deadkit"])
        self.assertIn("big issuekit FLEET-ISSUE issuekit blocked on a question", printed)
        self.assertEqual(printed.count("DEAD big deadkit"), 1)

    def test_two_gone_lanes_are_each_reported_dead(self):
        # The first DEAD must not stand in the way of the lane behind it, however often the watcher starts again.
        self.lane("deadone", "gone")
        self.lane("deadtwo", "gone")
        self.roster("deadone", "deadtwo")
        printed = self.run_until(["DEAD big deadone", "DEAD big deadtwo"])
        self.assertEqual(sorted(set(printed)), ["DEAD big deadone", "DEAD big deadtwo"])


if __name__ == "__main__":
    unittest.main()
