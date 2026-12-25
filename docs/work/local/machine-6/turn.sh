#!/bin/bash
# turn.sh: waits until this machine may start a run on GitHub. The board, 25 December, 15:20: at most two runs for each machine, of any kind, and none
# while a run of the shared branch waits. Test on this computer what it can test, and push what only tries something with [skip ci].
# One at a time through this door, and the next one only when the run of the one before can be seen on GitHub.
exec 8>${WORK:?a folder for logs, outside of the repository}/turn-lock; flock 8
A=repos/jay3332/mosaic/actions/runs
while true; do
  waits=$(gh api "$A?status=queued&branch=claude/affectionate-sagan-mp30xe" --jq .total_count 2>/dev/null)
  ours=$(gh api "$A?per_page=100" --jq '[.workflow_runs[]|select(.status!="completed")|select(.head_branch|test("^local/('"${OURS:?the beginning of the names of our branches, as in lib4|pages}"')"))]|length' 2>/dev/null)
  [ "$waits" = 0 ] && [ "${ours:-9}" -lt 2 ] && break; sleep 60
done
sleep 100 >/dev/null 2>&1 &
