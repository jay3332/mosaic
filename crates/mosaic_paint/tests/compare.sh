#!/bin/sh
# Compares the scenes in tests/scenes with what Chromium paints. Needs Node with Playwright.
# Usage: tests/compare.sh [DIR], where DIR receives all pictures.
set -eu
cd "$(dirname "$0")/.."
dir=${1:-$(mktemp -d)}
mkdir -p "$dir"
cargo run -q --release --features png --example compare -- export "$dir"
node tests/browser.cjs "$dir"
cargo run -q --release --features png --example compare -- report "$dir"
echo "pictures are in $dir"
