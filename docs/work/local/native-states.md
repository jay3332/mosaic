# `self.hovered`, `self.pressed` and `self.focused` in native programs
Status: working
Updated: 2026-12-30 01:01 UTC
Paths: this report, `crates/mosaic_c/src/views`, `crates/mosaic_c/runtime`, `crates/mosaic_c/device/scene.c`, `crates/mosaic_rt/src` (`host.rs`, `nodes.rs`, `scene_api.rs`, `core.rs`, `abi.rs`), `crates/mosaic_interp/src/runtime` (`frames.rs`, `nodes.rs`), `crates/mosaic_fuzz/corpus`

## Done
- The three values work in native programs, and nothing refuses them any more. The cells are fields of the instance. `mos_node_watch_state` asks for them at each new root view, and `mos_state_changed` tells what holds now, in one turn before the events that belong to it. `MOS_INTERFACE` is 44.
- A new root view begins with what the last one had, so that only a difference is told.
- The root view can come from a function that returns a `View`. Nobody tells the component about such a root, so the core looks for it after each layout (`seek` in `mos_kind`). Only components that ask for a state and have such a root pay for this.
- A component whose root view is gone hears that all three are `false`, in a turn after the next layout, as chapter 10 says. The interpreter kept the last values until now and does the same now.
- Devices: `scene.c` tells `pressed` and `focused`. A finger is never over a view, so `hovered` stays `false`.

## Decided
- With `if !self.hovered { Box() }` as the root, the view comes and goes under the pointer, because without a root view `self.hovered` is `false`. The frame ends after a few looks, as for other views that change what is under the pointer. Before, the view went for ever.

## How it was tested

## Questions

## For others
