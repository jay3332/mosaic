#!/bin/bash
# on-github.sh <worktree> <name> [jobs, with commas]: tests the committed state of a worktree on GitHub, waits for the end (10 to 40 minutes), and
# prints which tests fail there and not in the base (NEW), and the other way round (gone).
# Jobs: Checker,Interpreter and scene,Web,Native,Prover,Editor server,Tools,Command,Random programs,Terminal,Previews. "Programs, guide and skills" always runs.
S=${WORK:?a folder for logs, outside of the repository}; W=$1; N=$2; J=$3; H=$(cd "$(dirname "$0")" && pwd); R=repos/jay3332/mosaic/actions
[ -n "$(git -C "$W" status --porcelain --untracked-files=no)" ] && { echo "commit first: only what is committed is tested"; exit 1; }
$H/turn.sh
export WHOLE_JOBS="$J"; said=$($H/whole.sh "$W" "$N"); echo "$said"; sha=$(echo "$said" | grep -oE "$N-whole at [0-9a-f]{8}" | awk '{print $3}'); [ -n "$sha" ] || exit 1
for t in $(seq 1 30); do run=$(gh api "$R/runs?branch=local/$N-whole&per_page=5" --jq "[.workflow_runs[]|select(.head_sha[0:8]==\"$sha\")][0].id // empty" 2>/dev/null); [ -n "$run" ] && break; sleep 10; done
[ -n "$run" ] || { echo "GitHub has no run for $sha"; exit 1; }; echo "run $run"
for t in $(seq 1 200); do s=$(gh api "$R/runs/$run" --jq .status 2>/dev/null); [ "$s" = completed ] && break; sleep 30; done
echo "$s"; $H/whole-diff.sh ${BASE:?the run of Whole to compare with} $run; echo "Logs: $S/ci/$run/"
