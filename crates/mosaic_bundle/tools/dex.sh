#!/bin/sh
# Makes classes.dex, the Java part of the shell for Android. A release of Mosaic brings it along, so that nobody needs Java or Android's
# SDK for an .apk:
#
#     ANDROID_HOME=sdk JAVA_HOME=jdk crates/mosaic_bundle/tools/dex.sh classes.dex
#
# Other versions of the tools write other bytes, so it only takes these. sdkmanager "build-tools;36.0.0" "platforms;android-36" gets the
# last two.
set -eu
java=21
tools=build-tools/36.0.0
platform=platforms/android-36

fail() {
    echo "$1" >&2
    exit 1
}

[ $# = 1 ] || fail "usage: $0 classes.dex"
[ -z "${JAVA_HOME:-}" ] || PATH=$JAVA_HOME/bin:$PATH
version=$(javac -version 2>&1) || fail "there is no javac"
case $version in
"javac $java" | "javac $java."*) ;;
*) fail "this needs JDK $java, not $version" ;;
esac
sdk=$(cd "${ANDROID_HOME:?has to be the folder of the SDK}" && pwd)

# The library takes the newest versions, so it gets a folder with nothing else.
only=$(mktemp -d)
trap 'rm -rf "$only"' EXIT
mkdir "$only/build-tools" "$only/platforms"
for part in $tools $platform; do
    [ -d "$sdk/$part" ] || fail "$sdk/$part is missing"
    ln -s "$sdk/$part" "$only/$part"
done
ANDROID_HOME=$only cargo run --quiet --manifest-path "$(dirname "$0")/../Cargo.toml" --example dex -- "$1"
