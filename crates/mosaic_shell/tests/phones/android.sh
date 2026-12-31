#!/bin/bash
# Builds the probe as an Android app, and the program in `android` that plays its user, and runs them on the device or emulator that adb sees.
#
#   crates/mosaic_shell/tests/phones/android.sh out [aarch64|x86_64]     # writes out/*.png and out/*.log
#
# Needs $ANDROID_HOME with build tools, a platform and an NDK, and a JDK. Ends with 75 when the device doesn't answer anymore, which emulators do at
# times. That says nothing about the program.
set -euo pipefail
out=$(mkdir -p "${1:-out}" && cd "${1:-out}" && pwd)
arch=${2:-x86_64}
cd "$(dirname "$0")/../../../.."
newest() { ls -d "$@" | sort -V | tail -1; }
tools=$(newest "$ANDROID_HOME"/build-tools/*)
platform=$(newest "$ANDROID_HOME"/platforms/android-*)/android.jar
ndk=$(newest "$ANDROID_HOME"/ndk/*)
for one in aarch64 x86_64; do
  name=$(echo "$one" | tr a-z A-Z)
  export "CARGO_TARGET_${name}_LINUX_ANDROID_LINKER=$(ls "$ndk"/toolchains/llvm/prebuilt/*/bin/"$one"-linux-android23-clang)"
done

rustup target add "$arch-linux-android"
work=$out/apk
abi=${arch/aarch64/arm64-v8a}
rm -rf "$work" && mkdir -p "$work/probe/lib/$abi" "$work/tests" "$work/crate"
# Examples are programs, and Android wants a library. This is also what a program of somebody else looks like.
cat > "$work/crate/Cargo.toml" <<TOML
[package]
name = "probe"
version = "0.0.0"
edition = "2024"
[lib]
crate-type = ["cdylib"]
path = "$PWD/crates/mosaic_shell/examples/probe.rs"
[features]
default = ["accessibility"]
accessibility = []
[dependencies]
mosaic_shell.path = "$PWD/crates/mosaic_shell"
accesskit = { version = "0.25", default-features = false }
[workspace]
[profile.dev]
opt-level = 1
TOML
cp Cargo.lock "$work/crate/"
cargo build --manifest-path "$work/crate/Cargo.toml" --target "$arch-linux-android" --target-dir "${CARGO_TARGET_DIR:-target}/phone"
cp "${CARGO_TARGET_DIR:-target}/phone/$arch-linux-android/debug/libprobe.so" "$work/probe/lib/$abi/"
# The version for which our packages say that they are made.
target=$(sed -n 's/^const NEWEST: u32 = \([0-9]*\);$/\1/p' crates/mosaic_bundle/src/android/mod.rs)
[ -n "$target" ] || { echo "crates/mosaic_bundle doesn't say which Android its packages are for"; exit 1; }
sed "s/TARGET/$target/" > "$work/probe/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.mosaic.probe" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="TARGET" />
  <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
  <application android:label="Probe" android:debuggable="true" android:hasCode="true" android:extractNativeLibs="true">
    <activity android:name="dev.mosaic.MosaicActivity" android:exported="true" android:launchMode="singleTask"
      android:theme="@android:style/Theme.DeviceDefault.NoActionBar"
      android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection|touchscreen|mcc|mnc">
      <meta-data android:name="dev.mosaic.library" android:value="probe" />
      <intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><data android:scheme="mosaic" /></intent-filter>
      <intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LAUNCHER" /></intent-filter>
    </activity>
    <provider android:name="dev.mosaic.Clipboard" android:authorities="org.mosaic.probe.clipboard" android:exported="false" android:grantUriPermissions="true" />
    <receiver android:name="dev.mosaic.Notes$Alarm" android:exported="false" />
  </application>
</manifest>
XML
# An old target, because the system then lets tests use more of what is meant for them.
cat > "$work/tests/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.mosaic.probe.test" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="24" />
  <application android:label="Tests" android:debuggable="true">
    <activity android:name=".Other" android:exported="true" android:theme="@android:style/Theme.DeviceDefault" />
    <provider android:name=".Things" android:authorities="org.mosaic.probe.test.things" android:exported="false" android:grantUriPermissions="true" />
  </application>
  <instrumentation android:name=".Tests" android:targetPackage="org.mosaic.probe.test" />
</manifest>
XML
key=$out/debug.keystore
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias debug -dname CN=Debug -keyalg RSA -validity 10000 2> /dev/null

# package NAME FOLDER: a program for the device from the Java in this folder. The manifest is in $work/NAME, with everything that is to be in it.
package() {
  local name=$1 sources=$2 to=$work/$1
  mkdir -p "$to/classes"
  javac -source 8 -target 8 -nowarn -Xlint:none -bootclasspath "$platform:$tools/core-lambda-stubs.jar" -d "$to/classes" $(find "$sources" -name '*.java')
  "$tools/d8" --min-api 23 --lib "$platform" --output "$to" $(find "$to/classes" -name '*.class')
  "$tools/aapt2" link -I "$platform" --manifest "$to/AndroidManifest.xml" -o "$to/unsigned.apk"
  (cd "$to" && zip -qr unsigned.apk classes.dex $(ls -d lib 2> /dev/null))
  "$tools/zipalign" -f -p 4 "$to/unsigned.apk" "$to/aligned.apk"
  "$tools/apksigner" sign --ks "$key" --ks-pass pass:android --out "$work/$name.apk" "$to/aligned.apk" 2> /dev/null
}
package probe crates/mosaic_shell/android/java
package tests crates/mosaic_shell/tests/phones/android

# The smallest program, as small as it gets.
python3 crates/mosaic_shell/tools/measure.py aarch64-linux-android x86_64-linux-android | tee "$out/hello.log"
mkdir -p "$work/hello/lib/$abi"
cp "${CARGO_TARGET_DIR:-target}/small/$arch-linux-android/release/libhello.so" "$work/hello/lib/$abi/"
sed 's/org.mosaic.probe/org.mosaic.hello/;s/"probe"/"hello"/;s/"Probe"/"Hello"/;s/android:debuggable="true"//' "$work/probe/AndroidManifest.xml" > "$work/hello/AndroidManifest.xml"
package hello crates/mosaic_shell/android/java
echo "Android $arch, all of the package: $(stat -c %s "$work/hello.apk") bytes, the Java in it $(stat -c %s "$work/hello/classes.dex")" | tee -a "$out/hello.log"

export PATH=$ANDROID_HOME/platform-tools:$PATH
adb() { timeout 120 adb "$@"; }
adb install -r "$work/probe.apk"
adb install -r "$work/tests.apk"
adb logcat -G 16M || true
adb shell rm -rf /data/local/tmp/mosaic
adb shell mkdir -p /data/local/tmp/mosaic
finish() {
  local status=$?
  if ! adb shell true; then
    echo "the device doesn't answer anymore"
    exit 75
  fi
  adb logcat -d > "$out/system.txt" || true
  adb logcat -d -v raw -s Tests:I > "$out/tests.log" || true
  adb pull /data/local/tmp/mosaic/. "$out" > /dev/null || true
  grep -E "AndroidRuntime|DEBUG|mosaic  *:" "$out/system.txt" | tail -60 > "$out/crashes.log" || true
  # `emulator.sh` turns off the dialogs that would say so on the screen.
  if grep -E "ANR in org\.mosaic\.|AndroidRuntime: Process: org\.mosaic\.|>>> org\.mosaic\.[a-z.]+ <<<" "$out/system.txt"; then
    echo "one of our programs has crashed, or didn't answer"
    [ $status != 0 ] || status=1
  fi
  exit $status
}
trap finish EXIT
hidden=
[ "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" -lt 28 ] || hidden=--no-hidden-api-checks

# What Android itself says about the start, until the first frame is drawn, and about the memory.
adb install -r "$work/hello.apk"
hello=org.mosaic.hello
for _ in 1 2 3 4 5 6 7 8 9; do
  adb shell am force-stop $hello
  sleep 1
  adb shell am start -W -n $hello/dev.mosaic.MosaicActivity | tr -d '\r' | sed -n 's/^TotalTime: //p'
done | sort -n | tr '\n' ' ' | sed 's/^/start to first frame in ms: /' | tee -a "$out/hello.log"
echo >> "$out/hello.log"
used() { adb shell cat "/proc/$(adb shell pidof $hello | tr -d '\r')/stat" | sed 's/.*) //' | awk '{print ($12 + $13) * 10}'; }
sleep 5
before=$(used)
sleep 10
echo "10 seconds of waiting: $(($(used) - before)) ms of work" | tee -a "$out/hello.log"
adb shell dumpsys meminfo $hello | grep -E "^ *(Native Heap|Dalvik Heap|Graphics|GL|EGL|Gfx|Code|TOTAL)" | tee -a "$out/hello.log"
adb shell am force-stop $hello

echo "the display: $(adb shell dumpsys display | grep -oE '(fps|refreshRate|vsyncRate)[ =][0-9.]+' | sort | uniq -c | tr -s ' \n' ' ')"
timeout 600 adb shell am instrument -w $hidden org.mosaic.probe.test/.Tests | tee "$out/results.log"
grep -q "^all tests passed" "$out/results.log"
