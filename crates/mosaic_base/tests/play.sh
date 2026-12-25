#!/bin/bash
# The tests of the playground with everything it can do, the scene without scenes in space, and clippy behind the lines where it stops.
cd "$(dirname "$0")/../../.."
export CARGO_TARGET_DIR=$PWD/target/play CARGO_INCREMENTAL=0
short() { grep -v "^ *Compiling\|^ *Checking\|^ *Downloaded\|^ *Downloading\|^test .* ok$\|^ *$" | tail -$1; }
echo "== the playground"
cargo test -p mosaic_play --features web,show --no-fail-fast 2>&1 | tee "$CARGO_TARGET_DIR.log" | short 120
grep "things_in_space" "$CARGO_TARGET_DIR.log"
echo "== the scene without things in space"
cargo test -p mosaic_scene --no-default-features --features picture-emoji,shaping --no-fail-fast 2>&1 | short 40
echo "== clippy of the scene without things in space"
cargo clippy -p mosaic_scene --no-default-features --features picture-emoji,shaping --all-targets --no-deps -- -D warnings 2>&1 | short 60
echo "== clippy of the playground"
cargo clippy -p mosaic_play --features web,show --all-targets --no-deps -- -D warnings 2>&1 | short 60
echo "== clippy behind the lines where it stops"
cargo clippy -p mosaic_check -p mosaic_prove -p mosaic_c --features mosaic_prove/check --all-targets --no-deps --keep-going -- -D warnings -A clippy::useless_conversion -A clippy::needless_borrow -A clippy::self_named_constructors -A clippy::type_complexity -A clippy::large_enum_variant -A clippy::only_used_in_recursion -A clippy::useless_vec 2>&1 | short 150
