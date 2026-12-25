#!/bin/bash
# The size of a window that nobody said a size for, in GNOME's mutter and KDE's KWin without a display.
# Usage: sizes.sh <the example `probe` of mosaic_shell> <a copy of kwin_wayland>. The copy is without capabilities, which containers refuse.
# Run it as `dbus-run-session -- bash sizes.sh … 2>/dev/null`: mutter does not start without a session bus.
probe=$1 kwin=$2
export XDG_RUNTIME_DIR=$(mktemp -d) GSETTINGS_BACKEND=memory QT_LOGGING_RULES="*=false"
export HOME=$XDG_RUNTIME_DIR
look() { sleep 5; WAYLAND_DISPLAY=$1 DISPLAY= PROBE_SIZE=usual timeout 5 "$probe" 2>&1 | grep -m2 "^open\|Resized\|^error"; kill $2; wait $2 2>/dev/null; }
for size in 1024x768 1920x1080; do
  echo "mutter $size"
  mutter --headless --wayland --no-x11 --virtual-monitor $size --wayland-display=wl-m >"$HOME/mutter.log" 2>&1 & look wl-m $!
  echo "kwin $size"
  "$kwin" --virtual --no-lockscreen --no-global-shortcuts --socket wl-k --width ${size%x*} --height ${size#*x} >"$HOME/kwin.log" 2>&1 & look wl-k $!
done
