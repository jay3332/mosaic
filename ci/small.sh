#!/bin/sh
# Runs a command on a small computer that has other work to do: one at a time, after everything else, and as the first that
# the system ends if memory runs out.
#
#     ci/small.sh mosaic check examples/dashboard.mos
#
# It waits while less than 500 MB are free, and ends the command after five minutes. NEED and LIMIT give it other numbers:
#
#     NEED=1000 LIMIT=1200 ci/small.sh cargo check -j 1 -p mosaic_solver
free() { awk '/^MemAvailable/ { print int($2 / 1024) }' /proc/meminfo; }
if [ "$1" != --now ]; then
  exec flock "${TMPDIR:-/tmp}/mosaic-small-$(id -u).lock" "$0" --now "$@"
fi
shift
waited=0
while [ "$(free)" -lt "${NEED:-500}" ]; do
  if [ $waited -ge 600 ]; then
    echo "small.sh: only $(free) MB of memory are free, for ten minutes already. Nothing was started." >&2
    exit 75
  fi
  sleep 5
  waited=$((waited + 5))
done
exec choom -n 1000 -- nice -n 19 ionice -c 3 timeout -k 10 "${LIMIT:-300}" "$@"
