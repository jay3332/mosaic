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
one before & one after & wait
python3 "$ROOT/crates/mosaic_base/tests/sizes.py" "$W"
