# `self.hovered`, `self.pressed` and `self.focused` in native programs
Status: ready
Updated: 2026-12-30 01:19 UTC
Paths: this report, `crates/mosaic_c/src/views`, `crates/mosaic_c/runtime`, `crates/mosaic_c/device/scene.c`, `crates/mosaic_rt/src` (`host.rs`, `nodes.rs`, `scene_api.rs`, `core.rs`, `abi.rs`), `crates/mosaic_interp/src/runtime` (`frames.rs`, `nodes.rs`), `crates/mosaic_fuzz/corpus`

## Done
- The three values work in native programs, and nothing refuses them any more. The cells are fields of the instance. `mos_node_watch_state` asks for them at each new root view, and `mos_state_changed` tells what holds now, in one turn before the events that belong to it. `MOS_INTERFACE` is 44.
- A new root view begins with what the last one had, so that only a difference is told.
- The root view can come from a function that returns a `View`. Nobody tells the component about such a root, so the core looks for it after each layout (`seek` in `mos_kind`). Only components that ask for a state and have such a root pay for this.
- A component whose root view is gone hears that all three are `false`, in a turn after the next layout, as chapter 10 says. The interpreter kept the last values until now and does the same now.
- Devices: `scene.c` tells `pressed` and `focused`. A finger is never over a view, so `hovered` stays `false`. A text that changed twice before a frame could keep its old picture there, because looks are compared by the address of the text. That is corrected.

## Decided
- With `if !self.hovered { Box() }` as the root, the view comes and goes under the pointer, because without a root view `self.hovered` is `false`. The frame ends after a few looks, as for other views that change what is under the pointer. Before, the view went for ever.

- `turn`, `edit` and `input` of the scene are as they were. The scene tells each root view alone, so nested components hear of it in turns of their own, the inner one first.

## How it was tested
- Interpreter, web and native: four new programs in the corpus, `states_of_*` and `states_without_a_root`: nested components, an item of a `for` that goes away under the pointer and with the focus, a root from a function that is another one later, and a root that goes and comes. The page and the interpreter print the same. The native programs were compared with the interpreter by `blocks_of_a_file`, because the corpus builds them with a sanitizer that had no room here.
- `going.mos`, native and interpreter only: the next item hears of the pointer without a move, and a component goes in the turn that tells it.
- `self_hovered.mos`, whose build was refused, and `states.mos` run natively now. `self_hovered.mos` also runs on the web.
- `mosaic_c`: `programs` (library, examples, model), `golden`, `driver`, `whole` without what is ignored; the core with GCC at `-O0`, `-O2`, `-Oz` and with threads. `mosaic_rt`: `--lib`, `layout`, `programs`. `mosaic_js`: `views`. All of `mosaic_interp`. `cargo check --workspace --tests` has no errors.
- Devices: the pictures of `run.py` are as before. A program that writes down `pressed` was looked at on a simulated Cortex-M4F, also with a root that goes away. No test in the repository keeps that.

Not tested:
- Everything with AddressSanitizer and ThreadSanitizer, so also `later` and the checked builds of `core` in `mosaic_c`, and `corpus` with native programs.
- The core with clang. With GCC `-O3` and LTO, `json.c` has a warning about `mos_json_field`, which isn't from here.
- A real window, a real browser with a layout, and `self.focused` on a device.

## Questions
- When the pointer comes to two nested components at once, the interpreter and native programs tell each in a turn of its own, the inner one first. The web tells both in one turn, the outer one first. Only a `watch` or `print` can see that. Chapter 14 says "in a turn of their own", which fits the web better. Changing the others means changing `deliver` in the scene and `Host::state_changed`.
- After a view goes away under a pointer that rests, the scene knows at once what is there now. The test page of the web learns it with the next event of the pointer.

## For others
- `self.width` and `self.height` in a native component whose root view comes from a function are never told: `watch_root` isn't called there. `seek` could ask for them too. What a use adds to such a root was not looked at, except for `on click`, which works.
