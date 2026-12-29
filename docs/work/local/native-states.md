# `self.hovered`, `self.pressed` and `self.focused` in native programs
Status: working
Updated: 2026-12-29 23:54 UTC
Paths: this report, `crates/mosaic_c/src/views`, `crates/mosaic_c/runtime`, `crates/mosaic_c/device/scene.c`, `crates/mosaic_rt/src` (`host.rs`, `nodes.rs`, `scene_api.rs`, `core.rs`, `abi.rs`), `crates/mosaic_fuzz/corpus`

## Done
- The cells are fields of the instance. `mos_node_watch_state` asks for them at each new root view, and `mos_state_changed` tells what holds now. `MOS_INTERFACE` is 44.
- Not built or tested as a whole yet.

## How it was tested

## Questions

## For others
