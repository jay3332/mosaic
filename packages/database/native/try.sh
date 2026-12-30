#!/bin/sh
# Builds this program with `mosaic`, or the command in $MOSAIC, and runs it as each version of itself.
set -e
here=$(cd "$(dirname "$0")" && pwd)
sh "$here/../sqlite/get.sh"
made=$(mktemp -d)
trap 'rm -rf "$made"' EXIT
"${MOSAIC:-mosaic}" build "$here" --out "$made/out"
# On Windows there can be libraries beside it.
program=$(find "$made/out" -type f -name '*.exe' | head -n 1)
[ -n "$program" ] || program=$(find "$made/out" -type f -perm -u+x | head -n 1)
cd "$made"
for version in "" slip next old nowhere; do "$program" $version; done
