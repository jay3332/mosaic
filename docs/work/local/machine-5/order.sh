#!/bin/bash
# Gives builds and tests a priority by worktree, on Linux: order.sh <folder>=<0 to 19> ...
# `nice` and `renice` alone do nothing between worktrees when /proc/sys/kernel/sched_autogroup_enabled is 1: then each terminal session gets
# the same share, however many programs it has. The session itself has a priority, in /proc/<id>/autogroup.
while :; do
  for id in $(pgrep -x 'cargo|rustc|clippy-driver') $(pgrep -f '/debug/deps/'); do
    at=$(readlink "/proc/$id/cwd" 2>/dev/null) || continue
    for rule in "$@"; do
      case $at in
        "${rule%=*}" | "${rule%=*}"/*)
          now=$(cat "/proc/$id/autogroup" 2>/dev/null)
          [ "${now##* }" = "${rule##*=}" ] || echo "${rule##*=}" > "/proc/$id/autogroup" 2>/dev/null
          break;;
      esac
    done
  done
  sleep 8
done
