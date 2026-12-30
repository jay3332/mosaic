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
cp -R crates/mosaic_shell/tests/phones/ios "$out/tests"
play() {
  TEST_RUNNER_OUT=$out xcodebuild "$1" -project "$out/tests/Tests.xcodeproj" -scheme Tests -destination "id=$phone" -derivedDataPath "$out/xcode" \
    >> "$out/xcodebuild.txt" 2>&1
}
rm -f "$out/xcodebuild.txt"
play build-for-testing || { tail -60 "$out/xcodebuild.txt"; exit 1; }

xcrun simctl bootstatus "$phone" -b > /dev/null
trap 'xcrun simctl shutdown "$phone"' EXIT
xcrun simctl install "$phone" "$app"

# For a while: only this.
{
  developer=$(xcode-select -p)
  find "$developer/Platforms/iPhoneSimulator.platform/Developer/Library" -name "XCTAutomationSupport" -o -name "XCUIAutomation" -o -name "XCTestCore" | while read -r file; do
    [ -f "$file" ] || continue
    echo "##### $file"
    strings -a "$file" | grep -iE "keyboard ?focus|HasKeyboard" | sort -u | head -60
    xcrun otool -arch arm64 -tvV "$file" | awk '/^[-+_a-zA-Z].*:$/ { if (hit) print body; body = ""; hit = 0; n = 0 } { if (n++ < 90) body = body "\n" $0 } /[kK]eyboardFocus/ { hit = 1 }' | head -700
  done
  root=$(xcrun simctl list runtimes -j | python3 -c 'import json, sys; print([r["runtimeRoot"] for r in json.load(sys.stdin)["runtimes"] if "iOS" in r["name"]][-1])')
  find "$root/System/Library" \( -path "*AccessibilityBundles/UIKit*" -o -name "UIAccessibility" -o -name "AXRuntime" -o -name "XCTAutomation*" \) -type f | while read -r file; do
    echo "##### $file"
    strings -a "$file" | grep -iE "keyboardFocus|firstResponder|IsEditing|FocusedElement" | sort -u | head -80
  done
} > "$out/inside.log" 2>&1 || true
TEST_RUNNER_OUT=$out xcodebuild test-without-building -only-testing:Tests/Tests/testDiagnose -project "$out/tests/Tests.xcodeproj" -scheme Tests -destination "id=$phone" -derivedDataPath "$out/xcode" > "$out/diagnosis.log" 2>&1 || true
tail -40 "$out/diagnosis.log"
exit 0

# By itself, with what it has drawn.
SIMCTL_CHILD_PROBE_SECONDS=2 SIMCTL_CHILD_PROBE_SAVE=$out/drawn.png xcrun simctl launch --console-pty "$phone" org.mosaic.Probe | tee "$out/alone.log"
# On a busy machine the last lines don't always arrive when the program ends just after them, but the file does.
grep -q '^saved ' "$out/alone.log" || [ -s "$out/drawn.png" ]

# How much the program works meanwhile, and at what if it doesn't rest. A simulated program is one of the Mac.
watch() {
  local pid work old=0 before=0
  while sleep 10; do
    read -r pid work < <(ps -Axo pid=,cputime=,args= | awk '/[P]robe\.app\// { split($2, t, ":"); print $1, int((t[1] * 60 + t[2]) * 1000); exit }') || continue
    echo "$(date +%T) program $pid has worked for $work ms"
    if [ "$pid" = "$old" ] && [ $((work - before)) -gt 3000 ] && [ ! -e "$out/busy-$pid.txt" ]; then
      sample "$pid" 1 -mayDie -file "$out/busy-$pid.txt" > /dev/null 2>&1 || true
      grep -A 50 "^Call graph" "$out/busy-$pid.txt" > "$out/busy-$pid.log" || true
    fi
    old=$pid before=$work
  done
}
watch > "$out/work.log" 2>&1 &
watcher=$!

# A phone that starts for the first time is busy with itself for a while. Meanwhile XCTest gives up on programs that are only slow to start.
# On the machines of GitHub it is never calm in this time (0 to 24 % idle after three minutes, in six jobs), so there it is only a pause.
calm=0
for i in $(seq 30); do
  idle=$(top -l 2 -n 0 -s 5 | awk '/^CPU usage/ { idle = int($7) } END { print idle }')
  if [ "$idle" -ge 50 ]; then calm=$((calm + 1)); else calm=0; fi
  [ $calm -lt 2 ] || break
done
echo "after $((i * 6)) seconds, $idle % of the processors are idle"

play test-without-building || failed=1
kill $watcher
if [ -n "${failed:-}" ]; then
  xcrun simctl spawn "$phone" log show --last 20m --style compact --predicate 'process == "probe" AND (messageType == error OR messageType == fault) AND subsystem != "com.apple.CoreHaptics"' \
    > "$out/system.log" 2>&1 || true
fi
grep -E "^Test |^the probe|error:|not received|frames per second|^a (window|dialog|way home|clipboard)[ :]|^\\*\\*|^(start|event|frame|notice|text|open|appearance) |^ +(Button|Application|Window|CheckBox|TextField|Switch|Other|Cell|StaticText|TabBar)" "$out/xcodebuild.txt" || tail -60 "$out/xcodebuild.txt"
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
# 21 points instead of 17.
xcrun simctl ui "$phone" content_size extra-extra-large
expect '^appearance .*text_scale: 1.235'
xcrun simctl ui "$phone" content_size large
expect '^appearance .*text_scale: 1.0,'
xcrun simctl ui "$phone" appearance light
xcrun simctl terminate "$phone" org.mosaic.Probe

[ -z "${failed:-}" ]
