#!/bin/sh
# Builds a program for Linux and for a page, uses both in the same way, and compares what they show:
#
#     crates/mosaic_rt/tests/web.sh [browser]
#
# It needs clang and lld with WebAssembly, Node, a browser made from Chromium, and `rustup target add wasm32-unknown-unknown` with
# `rustup component add rust-src`. What it makes goes into `target/page`: the picture of each side is there too.
set -eu
cd "$(dirname "$0")/../../.."
browser=${1:-${BROWSER:-google-chrome}}
out=target/page
c=crates/mosaic_c/runtime
mkdir -p "$out"

python3 crates/mosaic_rt/tools/build.py "$out/native.a" --features runtime,headless,bundled-fonts
clang -O1 -ffp-contract=off -I$c/include $c/examples/todo.c $c/src/*.c "$out/native.a" -lm -lpthread -ldl -o "$out/todo"
MOSAIC_FONTS=assets/fonts MOSAIC_SIZE=800x600 MOSAIC_SCRIPT=crates/mosaic_rt/tests/scripts/web.txt MOSAIC_PICTURE="$out/todo.png" "$out/todo"

python3 crates/mosaic_rt/tools/build.py "$out/web.a" --target wasm32-unknown-unknown --optimize size --features runtime,bundled-fonts
clang --target=wasm32-unknown-unknown -Oz -flto -nostdlib -ffp-contract=off -ffunction-sections -fdata-sections \
  -Icrates/mosaic_rt/web/include -I$c/include $c/examples/todo.c $c/src/*.c "$out/web.a" \
  -Wl,@crates/mosaic_rt/web/link.txt -Wl,-s -o "$out/todo.wasm"
ls -l "$out/todo.wasm"

node crates/mosaic_rt/tests/web.mjs "$out/todo.wasm" "$out/todo.png" "$browser"
