#!/usr/bin/env python3
"""#735: `launch.sh --job` hands each host's bash a line with exactly one `bash` in front of the job script.

The defect, found live on 2026-12-01 17:40 CST: a job placed on big wrote `FLEET-RESULT stillscap FINISHED rc=126`,
left its log empty and did nothing, because the line it ran was `bash flock -s /tmp/fleet/big-heavy.lock gpu-tenant
capped ...` — bash asked the flock binary to be a script and answered 126. Every other host was right, so no test on a
Mac would have caught it. These tests read the line launch.sh's own `job_command` prints, for a host that carries a
RAM cap (big) and for the hosts that do not (bmb, big_mac), and pin it exactly.

No network, no host: `--print-job-command` exits before launch.sh touches ssh, scp or hc, and never needs FLEET_DEPLOY.

    python3 -m unittest tools/loop/fleet/test_job_command.py
    python3 -m pytest tools/loop/fleet -q
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
LAUNCH = HERE / "launch.sh"

CLUSTERS = ("stillscap", "fleet", "jobfix")
# The hosts with a RAM cap, and the ones without one.
CAPPED = ("big",)
UNCAPPED = ("bmb", "big_mac")


def job_command(host, cluster):
    """The line launch.sh would hand the host's bash, read from launch.sh itself and nothing else."""
    out = subprocess.run(["bash", str(LAUNCH), "--print-job-command", host, cluster],
                         capture_output=True, text=True, check=True)
    return out.stdout.rstrip("\n")


class JobCommand(unittest.TestCase):
    def test_big_takes_the_lock_and_the_cap_around_one_bash(self):
        for cluster in CLUSTERS:
            line = job_command("big", cluster)
            self.assertEqual(
                line,
                f"flock -s /tmp/fleet/big-heavy.lock gpu-tenant capped --who ux-{cluster}@big "
                f"--mem 12G -- bash /tmp/fleet/job-{cluster}.sh")
            self.assertNotIn("bash flock", line)
            self.assertNotIn("${", line)
            # Exactly one `bash`: the one gpu-tenant capped runs the script with.
            self.assertEqual(line.split().count("bash"), 1)

    def test_other_hosts_run_the_script_with_one_bash(self):
        for host in UNCAPPED:
            for cluster in CLUSTERS:
                line = job_command(host, cluster)
                self.assertEqual(line, f"bash /tmp/fleet/job-{cluster}.sh")
                self.assertNotIn("flock", line)
                self.assertNotIn("${", line)
                self.assertEqual(line.split().count("bash"), 1)

    def test_the_line_is_a_command_the_host_can_run(self):
        """The line big gets is one bash (and flock, gpu-tenant) would accept: every word is a real argv element, and
        the script stands last, so `bash` is never asked to read the name of a binary as its script."""
        for host in CAPPED + UNCAPPED:
            line = job_command(host, "stillscap")
            words = line.split()
            self.assertEqual(words[-1], "/tmp/fleet/job-stillscap.sh")
            self.assertEqual(words[words.index("/tmp/fleet/job-stillscap.sh") - 1], "bash")


# A fake `hc` records the argv `hc run` was given: the last element is the `bash -lc` line launch.sh hands the host.
FAKE_HC = r'''#!/bin/bash
printf '%s\n' "$@" > "$FAKE_ARGS"
'''

# A fake `ssh`: launch.sh makes three calls over ssh -- $HOME, the remote setup script (stdin) and the job's marker
# write -- and this answers $HOME and succeeds at the rest, so nothing is sent anywhere.
FAKE_SSH = r'''#!/bin/bash
case "$*" in
*'printf %s "$HOME"'*) printf '%s' /tmp/fakehome ;;
esac
cat >/dev/null
exit 0
'''


def job_run_line(host, cluster):
    """The `bash -lc` line launch.sh actually hands `hc run` for a job: the call site, not `job_command` alone."""
    with tempfile.TemporaryDirectory() as tmp:
        bin_dir = Path(tmp) / "bin"
        bin_dir.mkdir()
        args = Path(tmp) / "args"
        for name, body in (("hc", FAKE_HC), ("ssh", FAKE_SSH), ("scp", "#!/bin/bash\nexit 0\n")):
            path = bin_dir / name
            path.write_text(body)
            path.chmod(0o755)
        cmd_file = Path(tmp) / "cmd.sh"
        cmd_file.write_text("#!/bin/bash\nprintf 'job ran\\n'\n")
        env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}", FLEET_DEPLOY="1",
                   FAKE_ARGS=str(args), FLEET_REPO="dark-incorporated/bevy_dark_factory")
        subprocess.run(["bash", str(LAUNCH), "--job", host, cluster, "origin/main", str(cmd_file)],
                       capture_output=True, text=True, env=env, check=True)
        argv = args.read_text().splitlines()
        return argv[-1]


class JobRunLine(unittest.TestCase):
    def test_the_job_branch_runs_the_built_line_once(self):
        """The call site is what broke: `job_command` was right and the line put a second `bash` in front of it, so a
        test of the helper alone would have passed on the defect. Here big's run line is read out of `hc run`."""
        line = job_run_line("big", "stillscap")
        self.assertIn("; flock -s /tmp/fleet/big-heavy.lock gpu-tenant capped --who ux-stillscap@big --mem 12G -- "
                      "bash /tmp/fleet/job-stillscap.sh; rc=$?", line)
        self.assertNotIn("bash flock", line)
        mac = job_run_line("bmb", "stillscap")
        self.assertIn("; bash /tmp/fleet/job-stillscap.sh; rc=$?", mac)
        self.assertNotIn("bash bash", mac)
        # The result line and the command's own exit code survive.
        self.assertIn('FLEET-RESULT stillscap FINISHED rc=$rc', line)


if __name__ == "__main__":
    unittest.main()
