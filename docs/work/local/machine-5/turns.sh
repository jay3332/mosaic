#!/bin/bash
# Large crates take turns when many worktrees compile at the same time, so that memory lasts.
# In the settings of Cargo for the machine, not in the repository:
#   [build]
#   rustc-wrapper = "/path/to/turns.sh"
# Nothing is compiled again because of it. Change this file only by moving a new one in its place: Bash reads a script while it runs.
# SLOTS is an empty folder. PLACES is how many of our crates are compiled at once: about one for 1.5 GB of memory.
case " $* " in *" --crate-name mosaic_"*) ;; *) exec "$@";; esac
slots=${SLOTS:-/tmp/compiler-turns}
mkdir -p "$slots" || exec "$@"
for ((n = 0; n < 1200; n++)); do
  for ((place = 1; place <= ${PLACES:-7}; place++)); do
    exec 9>"$slots/$place" || exec "$@"
    flock -n 9 && exec "$@"
  done
  sleep 1
done
exec "$@"
