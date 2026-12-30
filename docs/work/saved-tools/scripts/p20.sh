# Compiles everything of a state, also with the parts of the runtime that only some builds have. Folder: $1
cd ${1:-~/mosaic-work/repairs28}; export CARGO_BUILD_JOBS=4 L=~/mosaic-work/scratch/lent
cargo fmt --all --check | head -5; cargo check --workspace --tests > $L/check-menus.txt 2>&1; echo "check: exit $?"; /usr/bin/grep -a "^error" -A12 $L/check-menus.txt | head -40
rt() { echo "runtime: $*"; cargo check -p mosaic_rt --lib --no-default-features "$@" 2>&1 | /usr/bin/grep -a "^error" -A9 | head -20; }
rt --features images,shaping,embed,picture-emoji,desktop,accessibility,x11,wayland
rt --features locale
rt --features runtime,bundled-fonts --target wasm32-unknown-unknown
rt --features images,shaping,embed,picture-emoji
rt --features runtime,terminal
rt --features images,shaping,embed,picture-emoji --target aarch64-linux-android --target-dir $CARGO_TARGET_DIR/android
rt --features images,shaping,picture-emoji,desktop,accessibility --target aarch64-linux-android --target-dir $CARGO_TARGET_DIR/android
