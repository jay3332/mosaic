#!/bin/bash
# Runs the probe in the iOS simulator, and the tests in `ios` that play its user. Needs a Mac with Xcode.
#
#   crates/mosaic_shell/tests/phones/ios.sh out [iPad]     # writes out/*.png and out/*.log; an iPhone without the second
#
# The pictures are for people to look at.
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
  <key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>mosaic</string></array></dict></array>
  <key>UISupportedInterfaceOrientations</key><array>
    <string>UIInterfaceOrientationPortrait</string><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string>
  </array>
  <key>UISupportedInterfaceOrientations~ipad</key><array>
    <string>UIInterfaceOrientationPortrait</string><string>UIInterfaceOrientationPortraitUpsideDown</string>
    <string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string>
  </array>
</dict></plist>
PLIST
codesign --force --sign - "$app"

# With the real libraries, and for a real phone.
python3 crates/mosaic_shell/tools/measure.py aarch64-apple-ios | tee "$out/hello.log"

phone=$(xcrun simctl list devices available -j | python3 -c '
import json, sys
print(next(d["udid"] for _, all in sorted(json.load(sys.stdin)["devices"].items(), reverse=True) if "iOS" in _ for d in all if sys.argv[1] in d["name"]))' "${2:-iPhone}")
xcrun simctl bootstatus "$phone" -b > /dev/null
trap 'xcrun simctl shutdown "$phone"' EXIT
xcrun simctl install "$phone" "$app"

# By itself, with what it has drawn.
SIMCTL_CHILD_PROBE_SECONDS=2 SIMCTL_CHILD_PROBE_SAVE=$out/drawn.png xcrun simctl launch --console-pty "$phone" org.mosaic.Probe | tee "$out/alone.log"
grep -q '^saved ' "$out/alone.log"

cp -R crates/mosaic_shell/tests/phones/ios "$out/tests"
TEST_RUNNER_OUT=$out xcodebuild test -project "$out/tests/Tests.xcodeproj" -scheme Tests -destination "id=$phone" -derivedDataPath "$out/xcode" \
  > "$out/xcodebuild.txt" 2>&1 || failed=1
grep -E "^Test |^the probe|error:|frames per second|^a (window|dialog|way home)[ :]|^\\*\\*|^(start|event|frame|notice|text|open|appearance) |^ +(Button|Application|Window|CheckBox|TextField|Switch|Other|Cell|StaticText|TabBar)" "$out/xcodebuild.txt" || tail -60 "$out/xcodebuild.txt"
# The user changes the settings meanwhile.
settings=$out/settings.log
rm -f "$settings"
expect() {
  for _ in $(seq 300); do
    if grep -q "$1" "$settings" 2> /dev/null; then echo "$1: ok"; return; fi
    sleep 0.2
  done
  echo "no line with $1 in:"
  cat "$settings"
  failed=1
}
SIMCTL_CHILD_PROBE_LOG=$settings xcrun simctl launch "$phone" org.mosaic.Probe
expect '^event 1 Focus(true)'
xcrun simctl ui "$phone" appearance dark
expect '^appearance .*dark: true'
xcrun simctl io "$phone" screenshot "$out/dark.png"
xcrun simctl ui "$phone" increase_contrast enabled
expect '^appearance .*high_contrast: true'
xcrun simctl ui "$phone" increase_contrast disabled
xcrun simctl ui "$phone" appearance light
xcrun simctl terminate "$phone" org.mosaic.Probe

[ -z "${failed:-}" ]
