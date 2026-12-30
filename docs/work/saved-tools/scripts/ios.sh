s() { echo "== $*"; "$@" 2>&1 | /usr/bin/grep -a "^error\|^warning: unus\|Finished" -A12 | head -50; }
s cargo check -p mosaic_shell --all-features --lib --example probe --target aarch64-apple-ios --target-dir $CARGO_TARGET_DIR/ios
s cargo check -p mosaic_shell --tests --examples --target aarch64-apple-darwin --target-dir $CARGO_TARGET_DIR/mac
s cargo check -p mosaic_rt --lib --no-default-features --features images,shaping,picture-emoji,desktop,accessibility --target aarch64-apple-ios --target-dir $CARGO_TARGET_DIR/ios
s cargo check -p mosaic_rt --lib --features desktop --target aarch64-apple-darwin --target-dir $CARGO_TARGET_DIR/mac
s cargo build -p mosaic_cli
$CARGO_TARGET_DIR/debug/mosaic fmt --check std/ui/overlays.mos; $CARGO_TARGET_DIR/debug/mosaic test std/ui/overlays.mos 2>&1 | tail -5
