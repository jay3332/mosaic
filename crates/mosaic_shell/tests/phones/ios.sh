#!/bin/bash
# Runs the probe in the iOS simulator and takes screenshots. Needs a Mac with Xcode.
#
#   crates/mosaic_shell/tests/phones/ios.sh out     # writes out/*.png and out/*.log
#
# Fails when the program doesn't start, draws nothing, or ends with an error. The pictures are for people to look at.
set -euo pipefail
out=$(mkdir -p "${1:-out}" && cd "${1:-out}" && pwd)
cd "$(dirname "$0")/../../../.."
target=$(uname -m | sed 's/arm64/aarch64-apple-ios-sim/;s/x86_64/x86_64-apple-ios/')
rustup target add "$target"
cargo build -p mosaic_shell --example probe --target "$target"

app=$out/Probe.app
rm -rf "$app" && mkdir "$app"
cp "${CARGO_TARGET_DIR:-target}/$target/debug/examples/probe" "$app/probe"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>org.mosaic.Probe</string>
  <key>CFBundleExecutable</key><string>probe</string>
  <key>CFBundleName</key><string>Probe</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>MinimumOSVersion</key><string>14.0</string>
  <key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
  <key>UILaunchScreen</key><dict/>
  <key>CADisableMinimumFrameDurationOnPhone</key><true/>
  <key>UIApplicationSupportsIndirectInputEvents</key><true/>
  <key>UIApplicationSceneManifest</key><dict><key>UIApplicationSupportsMultipleScenes</key><false/></dict>
  <key>UISupportedInterfaceOrientations</key><array>
    <string>UIInterfaceOrientationPortrait</string><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string>
  </array>
</dict></plist>
PLIST
codesign --force --sign - "$app"

phone=$(xcrun simctl list devices available -j | python3 -c '
import json, sys
print(next(d["udid"] for _, all in sorted(json.load(sys.stdin)["devices"].items(), reverse=True) if "iOS" in _ for d in all if "iPhone" in d["name"]))')
xcrun simctl bootstatus "$phone" -b > /dev/null
trap 'xcrun simctl shutdown "$phone"' EXIT
xcrun simctl install "$phone" "$app"

# run NAME SECONDS VARIABLE=… …: lets the probe run that long, with a screenshot in the middle.
run() {
  local name=$1 seconds=$2
  shift 2
  env "${@/#/SIMCTL_CHILD_}" "SIMCTL_CHILD_PROBE_SECONDS=$seconds" "SIMCTL_CHILD_PROBE_SAVE=$out/$name-drawn.png" \
    xcrun simctl launch --console-pty "$phone" org.mosaic.Probe > "$out/$name.log" 2>&1 &
  local running=$!
  sleep $((seconds / 2 + 2))
  xcrun simctl io "$phone" screenshot "$out/$name-screen.png"
  wait $running || true
  grep -q '^frame 1 ' "$out/$name.log" || { echo "$name: no frame"; cat "$out/$name.log"; return 1; }
  grep -q '^saved ' "$out/$name.log" || { echo "$name: ended early"; cat "$out/$name.log"; return 1; }
  echo "$name: $(grep -c '^frame ' "$out/$name.log") frames"
}
run plain 6 PROBE_LOG_FRAMES=1
run animated 8 PROBE_LOG_FRAMES=1 PROBE_ANIMATE=1
run typing 10 PROBE_LOG_FRAMES=1 PROBE_TEXT=1
