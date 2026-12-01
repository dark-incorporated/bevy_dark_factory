#!/bin/bash
# status.sh: every fleet worker's herdr status and FLEET-RESULT lines on each host in $FLEET_MACHINES.
for host in ${FLEET_MACHINES:-big bmb big_mac}; do
  H=(herdr --machine "$host")
  echo "== $host"
  if out=$("${H[@]}" agent list 2>&1); then
    printf '%s' "$out" | python3 -c '
import json, re, sys
d = json.load(sys.stdin)
for a in d["result"]["agents"]:
    n = a.get("name") or a.get("agent") or ""
    if re.fullmatch(r"w[a-z0-9]+", n):
        print("  %-8s %-10s %s" % (n, a.get("agent_status", "?"), a.get("pane_id", "")))'
  else
    echo "$host: unreachable ($(printf '%s' "$out" | head -1))"
  fi
done
for host in ${FLEET_MACHINES:-big bmb big_mac}; do
  echo "== results $host"
  ssh "$host" 'cat /tmp/fleet/result-*.md 2>/dev/null' 2>/dev/null | grep -hE '^(FLEET-ISSUE|FLEET-RESULT)'
done
true
