#!/bin/bash
# Two windows of `mosaic run` for real, used by tools and with a mouse, on a display of its own.
# Usage: windows.sh <mosaic> <an empty folder for pictures>. Needs Xvfb, openbox, xdotool and ImageMagick.
set -u
mosaic=$(realpath "$1"); out=$(realpath "$2"); here=$(dirname "$(realpath "$0")")
unset WAYLAND_DISPLAY; export DISPLAY=:87 MOSAIC_DATA=$out/data
cp -r "$here/two" "$out/two"; cd "$out/two" || exit 1
Xvfb :87 -screen 0 1100x620x24 -nolisten tcp >/dev/null 2>&1 & display=$!
sleep 1.5; openbox >/dev/null 2>&1 & manager=$!
sleep 1.5; "$mosaic" run . >"$out/run.txt" 2>&1 & program=$!
trap 'kill $program $manager $display 2>/dev/null' EXIT

id_of() { xdotool search --name "$1" 2>/dev/null | tail -1; }
wait_for() { for _ in $(seq 60); do [ -n "$(id_of "$1")" ] && return; sleep 0.5; done; echo "no window $1"; exit 1; }
shot() { sleep 1; import -window root "$out/$1.png"; echo "-- $1: $(xdotool search --onlyvisible --name 'Tasks|Quick' | while read -r w; do xdotool getwindowname "$w" getwindowgeometry "$w" | tr -s '\n ' ' '; done)"; }
tool() { echo "== $*"; timeout 30 "$mosaic" "$@"; }

wait_for '^Tasks'; wait_for 'Quick note'; sleep 2
xdotool windowmove "$(id_of '^Tasks')" 10 40 windowmove "$(id_of 'Quick note')" 620 60
number=$(grep -oE 'mosaic tree [0-9]+' "$out/run.txt" | grep -oE '[0-9]+' | head -1)
[ -n "$number" ] || number=$(timeout 30 "$mosaic" apps | grep -i desk | grep -oE '[0-9]+' | head -1)
echo "the program has the number $number"
shot start
tool tree "$number"
tool try "$number" 'type text_field "Note" "From a tool"; click button "Add"; resize 420x300'; shot added
sed -i 's/Finish one/Finish it/' src/main.mos; sleep 4; shot changed
tool try "$number" 'click button "Finish it"'; shot finished
tool try "$number" 'click button "Done"'; shot closed
tool tree "$number"
xdotool mousemove 521 50 sleep 0.3 click 1; sleep 3  # the button of the title bar
kill -0 $program 2>/dev/null && echo "it still runs" || { wait $program; echo "exit code $?"; }
cat "$out/run.txt"
