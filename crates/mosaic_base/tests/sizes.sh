#!/bin/bash
# Builds two programs in two states of the repository, and compares their files and symbols.
set -u
cd "$(dirname "$0")/../../.."
ROOT=$PWD
W=$ROOT/target/sizes
BEFORE=ab4539ea99ee9f2a5d8e1ea0b1b5dae19a252ba0
rm -rf "$W"; mkdir -p "$W/bin"
git fetch -q --depth 1 origin $BEFORE && git worktree add -q --detach "$W/before" FETCH_HEAD || exit 1
git worktree add -q --detach "$W/after" HEAD || exit 1
rustup component add rust-src > /dev/null 2>&1
# Links as it is asked to, and once more with the names of the symbols.
cat > "$W/bin/clang" <<'X'
#!/bin/bash
/usr/bin/clang "$@" || exit $?
keep=; out=; prev=; args=()
for a in "$@"; do [ "$prev" = -o ] && out=$a; prev=$a; if [ "$a" = -s ]; then keep=1; else args+=("$a"); fi; done
if [ -n "$keep" ]; then
  for i in "${!args[@]}"; do [ "${args[$i]}" = "$out" ] && args[$i]=$KEEP; done
  /usr/bin/clang "${args[@]}" > /dev/null 2>&1
fi
exit 0
X
chmod +x "$W/bin/clang"
ln -s "$(command -v llvm-ar || command -v ar)" "$W/bin/llvm-ar"
one() {
  cd "$W/$1"
  export CARGO_TARGET_DIR=$W/target-$1 MOSAIC_CACHE=$W/cache-$1 CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
  cargo build -q -p mosaic_cli 2>&1 | tail -3
  for level in size balanced; do for target in terminal linux; do for example in hello dashboard; do
    name=$example-$target-$level
    KEEP=$W/$1-$name MOSAIC_CC=$W/bin/clang "$CARGO_TARGET_DIR/debug/mosaic" build examples/$example.mos --target $target --optimize $level --offline -o "$W/out-$1/$name" > "$W/log-$1-$name" 2>&1 || { echo "$1 $name failed"; tail -5 "$W/log-$1-$name"; }
  done; done; done
}
sudo apt-get install -y valgrind > /dev/null 2>&1
one before & one after & wait
# How many instructions a program without a window takes for its first frame. This is the same in every run.
speed() {
  cd "$W/$1"
  export CARGO_TARGET_DIR=$W/target-$1 MOSAIC_CACHE=$W/cache-$1 CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
  python3 crates/mosaic_rt/tools/build.py "$W/hidden-$1.a" --optimize balanced --features shaping,images,picture-emoji,headless,bundled-fonts > "$W/log-$1-hidden" 2>&1 || { echo "$1: no library without a window"; tail -5 "$W/log-$1-hidden"; }
  for example in hello dashboard piano_roll; do
    MOSAIC_LIBRARY=$W/hidden-$1.a "$CARGO_TARGET_DIR/debug/mosaic" build examples/$example.mos --target linux --optimize balanced --offline -o "$W/speed-$1/$example" > "$W/log-$1-speed-$example" 2>&1 || { echo "$1 $example failed"; tail -5 "$W/log-$1-speed-$example"; }
  done
}
speed before & speed after & wait
for example in hello dashboard piano_roll; do for side in before after before after; do
  program=$(find "$W/speed-$side/$example" -type f -executable -name "$example*" ! -name '*.AppImage' ! -name '*.desktop' 2> /dev/null | head -1)
  picture=$W/$side-$example.png
  export MOSAIC_PICTURE=$picture MOSAIC_SIZE=900x600
  counted=$(valgrind --tool=callgrind --callgrind-out-file=/dev/null "$program" 2>&1 | grep -o 'Collected : [0-9]*')
  memory=$(/usr/bin/time -f %M "$program" 2>&1 | tail -1)
  echo "speed $example $side: ${counted#Collected : } instructions, $memory kB, $(stat -c %s "$program") bytes, picture $(sha256sum < "$picture" | cut -c1-12)"
done; done
unset MOSAIC_PICTURE MOSAIC_SIZE
python3 "$ROOT/crates/mosaic_base/tests/sizes.py" "$W"
