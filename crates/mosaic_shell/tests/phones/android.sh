#!/bin/bash
# Builds the probe as an Android app, and the program in `android` that plays its user, and runs them on the device or emulator that adb sees.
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
TOML
cp Cargo.lock "$work/crate/"
cargo build --manifest-path "$work/crate/Cargo.toml" --target "$arch-linux-android" --target-dir "${CARGO_TARGET_DIR:-target}/phone"
cp "${CARGO_TARGET_DIR:-target}/phone/$arch-linux-android/debug/libprobe.so" "$work/probe/lib/$abi/"
cat > "$work/probe/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.mosaic.probe" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="35" />
  <application android:label="Probe" android:debuggable="true" android:hasCode="true" android:extractNativeLibs="true">
    <activity android:name="dev.mosaic.MosaicActivity" android:exported="true" android:launchMode="singleTask"
      android:theme="@android:style/Theme.DeviceDefault.NoActionBar"
      android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|navigation|uiMode|fontScale|locale|layoutDirection|touchscreen|mcc|mnc">
      <meta-data android:name="dev.mosaic.library" android:value="probe" />
      <intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><data android:scheme="mosaic" /></intent-filter>
      <intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LAUNCHER" /></intent-filter>
    </activity>
  </application>
</manifest>
XML
# An old target, because the system then lets tests use more of what is meant for them.
cat > "$work/tests/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.mosaic.probe.test" android:versionCode="1" android:versionName="1.0">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="24" />
  <application android:label="Tests" android:debuggable="true" />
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

export PATH=$ANDROID_HOME/platform-tools:$PATH
adb install -r "$work/probe.apk"
adb install -r "$work/tests.apk"
adb logcat -G 16M || true
adb shell rm -rf /data/local/tmp/mosaic
adb shell mkdir -p /data/local/tmp/mosaic
finish() {
  adb logcat -d > "$out/system.txt" || true
  adb logcat -d -v raw -s Tests:I > "$out/tests.log" || true
  adb pull /data/local/tmp/mosaic/. "$out" > /dev/null || true
  grep -E "AndroidRuntime|DEBUG|mosaic  *:" "$out/system.txt" | tail -60 > "$out/crashes.log" || true
}
trap finish EXIT
hidden=
[ "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" -lt 28 ] || hidden=--no-hidden-api-checks
timeout 900 adb shell am instrument -w $hidden org.mosaic.probe.test/.Tests | tee "$out/results.log"
grep -q "^all tests passed" "$out/results.log"
