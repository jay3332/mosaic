#!/bin/bash
# Builds the probe as an Android app, runs it on the device or emulator that adb sees, touches it, types, and takes screenshots.
#
#   crates/mosaic_shell/tests/phones/android.sh out [aarch64|x86_64]     # writes out/*.png and out/*.log
#
# Needs $ANDROID_HOME with build tools, a platform and an NDK, and a JDK.
set -euo pipefail
out=$(mkdir -p "${1:-out}" && cd "${1:-out}" && pwd)
arch=${2:-x86_64}
cd "$(dirname "$0")/../../../.."
newest() { ls -d "$@" | sort -V | tail -1; }
tools=$(newest "$ANDROID_HOME"/build-tools/*)
platform=$(newest "$ANDROID_HOME"/platforms/android-*)/android.jar
ndk=$(newest "$ANDROID_HOME"/ndk/*)
clang=$(ls "$ndk"/toolchains/llvm/prebuilt/*/bin/"$arch"-linux-android23-clang)

rustup target add "$arch-linux-android"
name=$(echo "$arch" | tr a-z A-Z)
export "CARGO_TARGET_${name}_LINUX_ANDROID_LINKER=$clang"
work=$out/apk
abi=${arch/aarch64/arm64-v8a}
rm -rf "$work" && mkdir -p "$work/classes" "$work/lib/$abi" "$work/crate"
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
TOML
cp Cargo.lock "$work/crate/"
cargo build --manifest-path "$work/crate/Cargo.toml" --target "$arch-linux-android" --target-dir "${CARGO_TARGET_DIR:-target}/phone"
cp "${CARGO_TARGET_DIR:-target}/phone/$arch-linux-android/debug/libprobe.so" "$work/lib/$abi/"
cat > "$work/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.mosaic.probe" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="35" />
  <application android:label="Probe" android:debuggable="true" android:hasCode="true" android:extractNativeLibs="true">
    <activity android:name="dev.mosaic.MosaicActivity" android:exported="true" android:launchMode="singleTask"
      android:theme="@android:style/Theme.DeviceDefault.NoActionBar"
      android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection|touchscreen|mcc|mnc">
      <meta-data android:name="dev.mosaic.library" android:value="probe" />
      <intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LAUNCHER" /></intent-filter>
    </activity>
  </application>
</manifest>
XML
java=crates/mosaic_shell/android/java
javac -source 8 -target 8 -nowarn -bootclasspath "$platform" -d "$work/classes" $(find "$java" -name '*.java')
"$tools/d8" --min-api 23 --lib "$platform" --output "$work" $(find "$work/classes" -name '*.class')
"$tools/aapt2" link -I "$platform" --manifest "$work/AndroidManifest.xml" -o "$work/probe.unsigned.apk"
(cd "$work" && zip -q probe.unsigned.apk classes.dex "lib/$abi/libprobe.so")
"$tools/zipalign" -f -p 4 "$work/probe.unsigned.apk" "$work/probe.aligned.apk"
key=$out/debug.keystore
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias debug -dname CN=Debug -keyalg RSA -validity 10000 2> /dev/null
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --out "$work/probe.apk" "$work/probe.aligned.apk"

adb install -r "$work/probe.apk"
adb logcat -c
shot() { adb exec-out screencap -p > "$out/$1.png"; }
log() { adb logcat -d -v raw -s Probe:I > "$out/probe.log"; adb logcat -d > "$out/system.log"; }
trap log EXIT
adb shell am start -W -n org.mosaic.probe/dev.mosaic.MosaicActivity
sleep 4
shot 1-start
adb shell input tap 300 600
adb shell input swipe 200 900 700 1300 400
adb shell input text hello
sleep 1
shot 2-touched
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1
sleep 3
shot 3-turned
adb shell settings put system user_rotation 0
adb shell cmd uimode night yes
sleep 2
adb shell input keyevent KEYCODE_HOME
sleep 1
adb shell am start -W -n org.mosaic.probe/dev.mosaic.MosaicActivity
sleep 2
shot 4-back-again
log
grep -q 'frame 1 ' "$out/probe.log" || { echo "no frame"; grep -E "AndroidRuntime|DEBUG|mosaic" "$out/system.log" | tail -60; exit 1; }
adb shell pidof org.mosaic.probe > /dev/null || { echo "the program has ended"; grep -E "AndroidRuntime|DEBUG" "$out/system.log" | tail -60; exit 1; }
echo "$(grep -c frame "$out/probe.log") lines about frames"
