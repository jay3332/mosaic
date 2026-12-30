#!/bin/bash
# Installs and starts an Android emulator without a window, and waits until it can be used.
#
#   crates/mosaic_shell/tests/phones/emulator.sh 35 emulator.log    # the version of the API, and where the emulator writes
#
# Needs $ANDROID_HOME with the command line tools, a JDK, and a processor whose virtual machines may be used (/dev/kvm).
set -euo pipefail
api=$1 log=$2
export PATH=$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH
# `avdmanager` looks at $XDG_CONFIG_HOME, and the emulator doesn't.
export ANDROID_AVD_HOME=$HOME/.android/avd
mkdir -p "$ANDROID_AVD_HOME"
# The old one with only what Android itself has, the new ones with Google's keyboard.
kind=google_apis
[ "$api" -ge 28 ] || kind=default
image="system-images;android-$api;$kind;x86_64"
yes 2> /dev/null | sdkmanager --licenses > /dev/null || true
for _ in 1 2 3; do
  sdkmanager emulator platform-tools "$image" > /dev/null && break
done
echo no | avdmanager create avd --name "phone$api" --package "$image" --device pixel_5 --force
{ echo "hw.keyboard=yes"; echo "hw.ramSize=3072"; echo "disk.dataPartition.size=4G"; } >> "$ANDROID_AVD_HOME/phone$api.avd/config.ini"
# As good phones have it, where programs can be told of it.
[ "$api" -lt 30 ] || echo "hw.lcd.vsync=120" >> "$ANDROID_AVD_HOME/phone$api.avd/config.ini"
nohup emulator -avd "phone$api" -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect > "$log" 2>&1 &
emulator=$!
end=$((SECONDS + 420))
until [ "$(adb shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ]; do
  if ! kill -0 $emulator 2> /dev/null || [ $SECONDS -gt $end ]; then
    echo "the emulator doesn't start"
    tail -100 "$log"
    exit 1
  fi
  # The launcher may be slow while the phone starts. Otherwise a dialog that says so keeps the focus from programs, and one that is there stays.
  adb shell settings put global hide_error_dialogs 1 > /dev/null 2>&1 || true
  sleep 2
done
# It says so a little before programs can be installed.
until adb shell pm path android > /dev/null 2>&1; do sleep 1; done
adb shell input keyevent KEYCODE_MENU
adb shell settings put global hide_error_dialogs 1
echo "Android $(adb shell getprop ro.build.version.release | tr -d '\r') after $SECONDS seconds"
grep -i vsync "$log" || true
