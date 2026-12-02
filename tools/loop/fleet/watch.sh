#!/bin/bash
# watch.sh: blocks until a fleet worker reports, then prints one report line and exits 0.
# Reads $MGR/roster.txt, one "<host|local> <cluster>" per line (agent w<cluster>, result $RESULTS/result-<cluster>.md).
# Every POLL_S seconds it reads each worker's FLEET-ISSUE and FLEET-RESULT lines; the first one not yet in $MGR/seen.txt
# is printed as "<host> <cluster> <line>", appended to seen.txt, and the script exits.
# A worker with no FLEET-RESULT whose `herdr agent get` answers result.agent.revision unchanged for STALL_POLLS polls
# prints "STALL <host> <cluster>" and exits. One whose `agent get` answers error.code "agent_not_found" for GONE_POLLS
# polls (3 polls of POLL_S seconds) prints "DEAD <host> <cluster>" and exits: the herdr session restarted, the agent is
# gone, and whatever it never committed is still in its worktree. An answer with no JSON object in it at all (ssh or
# herdr unreachable, a timeout, empty output) says nothing about the agent: no counter moves and nothing prints, so a
# network outage never marks a lane dead. herdr's agent_status reads idle mid-turn, so the revision counter (it moves
# with omp's spinner) is the liveness signal.
MGR=${MGR:-/tmp/fleet-mgr}
RESULTS=${RESULTS:-/tmp/fleet}                 # a worker's result file: $RESULTS/result-<cluster>.md
REMOTE_RESULTS=${REMOTE_RESULTS:-$RESULTS}     # the same path as the host sees it
ROSTER=${ROSTER:-$MGR/roster.txt} SEEN=${SEEN:-$MGR/seen.txt} REVS=${REVS:-$MGR/revs}
POLL_S=${POLL_S:-30}                           # seconds between polls
STALL_POLLS=${STALL_POLLS:-6}                  # polls of POLL_S seconds an unchanged revision may sit before STALL
GONE_POLLS=${GONE_POLLS:-3}                    # polls of POLL_S seconds an agent_not_found answer may sit before DEAD

# verdict <answer>: what one `herdr agent get` answer says about the agent, on stdout.
#   "rev <revision>"  result.agent.revision -- the agent is there and this is its revision;
#   "gone"            error.code "agent_not_found" -- the agent no longer exists;
#   "unreachable"     anything else, or nothing at all -- the host could not be asked, which says nothing about it.
verdict() {
  case "$1" in
  *'{'*) ;;
  *)
    echo unreachable
    return
    ;;
  esac
  printf '%s' "$1" | python3 -c '
import json, sys


def get(node, *keys):
    for key in keys:
        if not isinstance(node, dict):
            return None
        node = node.get(key)
    return node


try:
    payload = json.loads(sys.stdin.read())
except ValueError:
    print("unreachable")
else:
    revision = get(payload, "result", "agent", "revision")
    if revision is not None and revision != "":
        print("rev %s" % revision)
    elif get(payload, "error", "code") == "agent_not_found":
        print("gone")
    else:
        print("unreachable")
'
}

touch "$SEEN"
# One file per worker holding "<revision> <unchanged polls>", and one beside it with the agent_not_found polls;
# macOS bash 3.2 has no associative arrays.
mkdir -p "$REVS"
while :; do
  while read -r host cluster; do
    [ -n "$cluster" ] || continue
    if [ "$host" = local ]; then
      lines=$(grep -hE '^(FLEET-ISSUE|FLEET-RESULT)' "$RESULTS/result-$cluster.md" 2>/dev/null)
      H=(herdr)
    else
      lines=$(ssh -n "$host" "grep -hE '^(FLEET-ISSUE|FLEET-RESULT)' $REMOTE_RESULTS/result-$cluster.md 2>/dev/null" 2>/dev/null)
      H=(herdr --machine "$host")
    fi
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      entry="$host $cluster $line"
      if ! grep -qxF "$entry" "$SEEN"; then
        printf '%s\n' "$entry" | tee -a "$SEEN"
        exit 0
      fi
    done <<<"$lines"
    # A bash pattern rather than a grep: the loop polls every worker every POLL_S seconds, and a process start per
    # poll per worker is the loop's own cost, not a check.
    case "$lines" in
    FLEET-RESULT* | *$'\n'FLEET-RESULT*) continue ;;
    esac
    key="$REVS/$host-$cluster"
    v=$(verdict "$("${H[@]}" agent get "w$cluster" </dev/null 2>/dev/null)")
    case "$v" in
    gone)
      # A herdr restart can hand the new agent the revision the old one had, so the run recorded before this poll is
      # ended here: the revision file is cleared, and case (a)'s own rule -- a revision that differs resets the count
      # -- starts over when the agent is seen again. The rev arm below is otherwise exactly as it was.
      printf -- '- 0\n' >"$key"
      gone=0; [ -f "$key.gone" ] && read -r gone <"$key.gone"
      gone=$(( ${gone:-0} + 1 ))
      printf '%s\n' "$gone" >"$key.gone"
      if [ "$gone" -ge "$GONE_POLLS" ]; then
        # Printed, so counted again from zero: a DEAD or STALL is not recorded in $SEEN, and a counter left at the
        # threshold made the next start print the same line at the top of its pass and exit before it reached the
        # lanes behind this one, whose own counters then never moved (2026-12-02: three lanes unreported for 90 min).
        printf '0\n' >"$key.gone"
        echo "DEAD $host $cluster"
        exit 0
      fi
      ;;
    rev*)
      rev=${v#rev }
      printf '0\n' >"$key.gone"
      prev="" count=0; [ -f "$key" ] && read -r prev count <"$key"
      if [ -n "$rev" ] && [ "$rev" = "$prev" ]; then count=$(( ${count:-0} + 1 )); else count=0; fi
      printf '%s %s\n' "$rev" "$count" >"$key"
      if [ "$count" -ge "$STALL_POLLS" ]; then
        printf '%s 0\n' "$rev" >"$key"
        echo "STALL $host $cluster"
        exit 0
      fi
      ;;
    esac
  done <"$ROSTER"
  sleep "$POLL_S"
done
